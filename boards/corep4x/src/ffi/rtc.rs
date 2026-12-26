//! The RX8130CE clock, through `components/m5stack_tools/shim.cpp`, and the system's time.

use std::ffi::c_int;
use std::ptr;

use esp_idf_svc::sys::{EspError, esp, esp_err_t, settimeofday, time_t, timeval};

use super::i2c::locked;

unsafe extern "C" {
    fn fc_rtc_begin() -> esp_err_t;
    fn fc_rtc_registers(flags: *mut u8, control0: *mut u8, control1: *mut u8) -> esp_err_t;
    fn fc_rtc_get_time(
        year: *mut c_int,
        month: *mut c_int,
        day: *mut c_int,
        hour: *mut c_int,
        minute: *mut c_int,
        second: *mut c_int,
    ) -> esp_err_t;
    fn fc_rtc_init_backup(control1: *mut u8) -> esp_err_t;
    fn fc_rtc_clear_interrupt_flags() -> esp_err_t;
    fn fc_rtc_set_time(
        year: c_int,
        month: c_int,
        day: c_int,
        hour: c_int,
        minute: c_int,
        second: c_int,
        weekday: c_int,
    ) -> esp_err_t;
}

/// The clock's registers, as read before anything is written.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Registers {
    pub flags: u8,
    pub control0: u8,
    pub control1: u8,
    pub time: Time,
}

/// A date and a time, as the clock counts them: the month from 1.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Time {
    pub year: c_int,
    pub month: c_int,
    pub day: c_int,
    pub hour: c_int,
    pub minute: c_int,
    pub second: c_int,
}

/// Starts the clock's driver (the bus's scans must have found the chip) and reads it.
pub(crate) fn begin() -> Result<Registers, EspError> {
    let mut read = Registers::default();
    let time = &mut read.time;
    // SAFETY: the shim's functions, under the tools' lock, writing only the locals given.
    locked(|| unsafe {
        esp!(fc_rtc_begin())?;
        esp!(fc_rtc_registers(
            &raw mut read.flags,
            &raw mut read.control0,
            &raw mut read.control1
        ))?;
        esp!(fc_rtc_get_time(
            &raw mut time.year,
            &raw mut time.month,
            &raw mut time.day,
            &raw mut time.hour,
            &raw mut time.minute,
            &raw mut time.second
        ))
    })?;
    Ok(read)
}

/// The backup supply switched on, the interrupt flags cleared but for the lost-time flag: control
/// register 1, then.
pub(crate) fn set_up() -> Result<u8, EspError> {
    // SAFETY: the shim's functions, under the tools' lock, writing only the local given; they
    // check that the driver was begun.
    locked(|| unsafe {
        let mut control1 = 0;
        esp!(fc_rtc_init_backup(&raw mut control1))?;
        esp!(fc_rtc_clear_interrupt_flags())?;
        Ok(control1)
    })
}

/// Sets the clock, `weekday` from 0 on Sundays, and clears its flags.
pub(crate) fn set_time(time: Time, weekday: c_int) -> Result<(), EspError> {
    // SAFETY: the shim's function, under the tools' lock; it checks its arguments.
    locked(|| unsafe {
        esp!(fc_rtc_set_time(
            time.year,
            time.month,
            time.day,
            time.hour,
            time.minute,
            time.second,
            weekday,
        ))
    })
}

/// Sets the system's time to `seconds` since 1970 (UTC).
pub(crate) fn set_system_time(seconds: u64) -> std::io::Result<()> {
    let time = timeval {
        tv_sec: time_t::try_from(seconds).unwrap_or(time_t::MAX),
        tv_usec: 0,
    };
    // SAFETY: `time` is read during the call; no time zone is given.
    if unsafe { settimeofday(&raw const time, ptr::null()) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}
