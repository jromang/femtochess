//! The RX8130CE clock (I2C 0x32, kept by a backup supply while the board is off), through M5Stack's
//! factory firmware's driver, `rx8130_tools` (`components/m5stack_tools`, MIT), started as its
//! `app_main()` starts it: on the bus tools' device, the backup supply's switch and charging on
//! (`initBat()`), the interrupt flags cleared. The clock keeps UTC.
//!
//! At boot ([`Clock::start`]) the time is read before anything is written: when the clock did not
//! lose it (the lost-time flag, VLF, clear; not stopped) and it is a date from 2026 on, it becomes
//! the system's (`settimeofday`), which the application reads for the games' dates (#160). The
//! lost-time flag is kept until the clock is set ([`Clock::set`], for the network's time, #50, or
//! the phone's page), so that every boot until then says so.

use std::ffi::c_int;
use std::ptr;

use esp_idf_svc::sys::{EspError, esp, settimeofday, time_t, timeval};

type Error = Box<dyn std::error::Error>;
use femtochess_platform::DateTime;

use crate::i2c::locked;

/// The lost-time flag (`RX8130_BIT_FLAG_VLF`) and the clock's stop bit (`RX8130_BIT_CTRL_STOP`).
const VLF: u8 = 1 << 1;
const STOP: u8 = 1 << 6;
/// The first second of 2026: a clock before it was never set.
const KNOWN_FROM: u64 = 1_767_225_600;

mod ffi {
    use std::ffi::c_int;

    use esp_idf_svc::sys::esp_err_t;

    // `components/m5stack_tools/shim.cpp`.
    unsafe extern "C" {
        pub fn fc_rtc_begin() -> esp_err_t;
        pub fn fc_rtc_registers(flags: *mut u8, control0: *mut u8, control1: *mut u8) -> esp_err_t;
        pub fn fc_rtc_get_time(
            year: *mut c_int,
            month: *mut c_int,
            day: *mut c_int,
            hour: *mut c_int,
            minute: *mut c_int,
            second: *mut c_int,
        ) -> esp_err_t;
        pub fn fc_rtc_init_backup(control1: *mut u8) -> esp_err_t;
        pub fn fc_rtc_clear_interrupt_flags() -> esp_err_t;
        pub fn fc_rtc_set_time(
            year: c_int,
            month: c_int,
            day: c_int,
            hour: c_int,
            minute: c_int,
            second: c_int,
            weekday: c_int,
        ) -> esp_err_t;
    }
}

/// What the clock said at boot.
#[derive(Clone, Copy, Debug)]
pub struct Reading {
    /// The time in its registers, if they hold a date.
    pub time: Option<DateTime>,
    /// The flags (0x1D) and control registers 0 and 1 (0x1E, 0x1F), as read.
    pub flags: u8,
    pub control0: u8,
    pub control1: u8,
    /// Control register 1 after `initBat()`.
    pub control1_after: u8,
    /// The system's time was set from it.
    pub applied: bool,
}

impl Reading {
    /// The clock lost its time (its supply fell too low while the board was off).
    pub fn lost(&self) -> bool {
        self.flags & VLF != 0
    }

    pub fn stopped(&self) -> bool {
        self.control0 & STOP != 0
    }
}

/// The clock, started.
#[derive(Debug)]
pub struct Clock(());

/// Sets the system's time to `seconds` since 1970 (UTC).
fn set_system_time(seconds: u64) -> std::io::Result<()> {
    let time = timeval {
        tv_sec: time_t::try_from(seconds).unwrap_or(time_t::MAX),
        tv_usec: 0,
    };
    // SAFETY: `time` is read during the call; no time zone is given.
    if unsafe { settimeofday(&time, ptr::null()) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

impl Clock {
    /// Starts the clock (the scans must have found it), reads it, and sets the system's time from
    /// it when it holds one; then its backup supply and its interrupt flags as the factory
    /// firmware sets them.
    pub fn start() -> Result<(Clock, Reading), EspError> {
        // SAFETY: the shim's functions, under the tools' lock, writing only the locals given.
        let (flags, control0, control1, fields) = locked(|| unsafe {
            esp!(ffi::fc_rtc_begin())?;
            let (mut flags, mut control0, mut control1) = (0, 0, 0);
            esp!(ffi::fc_rtc_registers(
                &mut flags,
                &mut control0,
                &mut control1
            ))?;
            let mut f: [c_int; 6] = [0; 6];
            let [year, month, day, hour, minute, second] = &mut f;
            esp!(ffi::fc_rtc_get_time(year, month, day, hour, minute, second))?;
            Ok::<_, EspError>((flags, control0, control1, f))
        })?;
        let [year, month, day, hour, minute, second] = fields;
        let small = |v: c_int| u8::try_from(v).unwrap_or(u8::MAX);
        let time = DateTime {
            year,
            month: small(month),
            day: small(day),
            hour: small(hour),
            minute: small(minute),
            second: small(second),
        };
        let time = time.to_unix().map(|_| time);
        let mut reading = Reading {
            time,
            flags,
            control0,
            control1,
            control1_after: control1,
            applied: false,
        };
        let seconds = time.and_then(|t| t.to_unix());
        if !reading.lost()
            && !reading.stopped()
            && let Some(seconds) = seconds.filter(|&s| s >= KNOWN_FROM)
        {
            match set_system_time(seconds) {
                Ok(()) => reading.applied = true,
                Err(e) => log::warn!("the system's time not set: {e}"),
            }
        }
        // SAFETY: the shim's functions, under the tools' lock, writing only the local given.
        let after = locked(|| unsafe {
            let mut control1 = 0;
            esp!(ffi::fc_rtc_init_backup(&mut control1))?;
            esp!(ffi::fc_rtc_clear_interrupt_flags())?;
            Ok::<_, EspError>(control1)
        });
        match after {
            Ok(control1) => reading.control1_after = control1,
            Err(e) => log::warn!("the clock's backup and flags: {e}"),
        }
        Ok((Clock(()), reading))
    }

    /// Sets the clock and the system's time to `seconds` since 1970 (UTC), and clears the
    /// clock's lost-time flag: for the network's time (#50) or the phone's page.
    #[allow(
        dead_code,
        reason = "for the network's time (#50) and the phone's page"
    )]
    pub fn set(&self, seconds: u64) -> Result<(), Error> {
        let time = DateTime::from_unix(seconds);
        let weekday = time.weekday().ok_or("no weekday for this date")?;
        // SAFETY: the shim's function, under the tools' lock; it checks its arguments.
        locked(|| unsafe {
            esp!(ffi::fc_rtc_set_time(
                time.year,
                time.month.into(),
                time.day.into(),
                time.hour.into(),
                time.minute.into(),
                time.second.into(),
                weekday.into(),
            ))
        })?;
        Ok(set_system_time(seconds)?)
    }
}
