//! The RX8130CE clock (I2C 0x32, kept by a backup supply while the board is off), through M5Stack's
//! factory firmware's driver, `rx8130_tools` (`components/m5stack_tools`, MIT), started as its
//! `app_main()` starts it: on the bus tools' device, the backup supply's switch and charging on
//! (`initBat()`), the interrupt flags cleared. The clock keeps UTC.
//!
//! At boot ([`Clock::start`]) the time is read before anything is written: when the clock did not
//! lose it (the lost-time flag, VLF, clear; not stopped) and it is a date from 2026 on, it becomes
//! the system's (`settimeofday`), which the application reads for the games' dates (#160). The
//! lost-time flag is kept until the clock is set ([`Clock::set`], from the network's time, SNTP,
//! `net.rs`, or by hand), so that every boot until then says so.
//!
//! The application reads the time through [`BoardClock`], its wall clock: the system's time once
//! it is known, and whether the player set it by hand, kept in the NVS across boots (the clock
//! does not say).

use std::ffi::c_int;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use esp_idf_svc::sys::EspError;
use femtochess_platform::{DateTime, KNOWN_FROM, Store, TimeSource, WallClock};

use crate::Error;
use crate::ffi::rtc::{self, set_system_time};
use crate::nvs::NvsStore;

/// The lost-time flag (`RX8130_BIT_FLAG_VLF`) and the clock's stop bit (`RX8130_BIT_CTRL_STOP`).
const VLF: u8 = 1 << 1;
const STOP: u8 = 1 << 6;
/// The NVS's key, present while the time is the one the player set by hand.
const HAND: &str = "clock.hand";

/// What the clock said at boot.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reading {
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
    pub(crate) fn lost(&self) -> bool {
        self.flags & VLF != 0
    }

    pub(crate) fn stopped(&self) -> bool {
        self.control0 & STOP != 0
    }
}

/// The clock, started.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Clock(());

impl Clock {
    /// Starts the clock (the scans must have found it), reads it, and sets the system's time from
    /// it when it holds one; then its backup supply and its interrupt flags as the factory
    /// firmware sets them.
    pub(crate) fn start() -> Result<(Clock, Reading), EspError> {
        let read = rtc::begin()?;
        let small = |v: c_int| u8::try_from(v).unwrap_or(u8::MAX);
        let time = DateTime {
            year: read.time.year,
            month: small(read.time.month),
            day: small(read.time.day),
            hour: small(read.time.hour),
            minute: small(read.time.minute),
            second: small(read.time.second),
        };
        let time = time.to_unix().map(|_| time);
        let mut reading = Reading {
            time,
            flags: read.flags,
            control0: read.control0,
            control1: read.control1,
            control1_after: read.control1,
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
        match rtc::set_up() {
            Ok(control1) => reading.control1_after = control1,
            Err(e) => log::warn!("the clock's backup and flags: {e}"),
        }
        Ok((Clock(()), reading))
    }

    /// Sets the clock and the system's time to `seconds` since 1970 (UTC), and clears the
    /// clock's lost-time flag: from the network's time (SNTP) or the phone's page.
    pub(crate) fn set(&self, seconds: u64) -> Result<(), Error> {
        let time = DateTime::from_unix(seconds);
        let weekday = time.weekday().ok_or("no weekday for this date")?;
        let fields = rtc::Time {
            year: time.year,
            month: time.month.into(),
            day: time.day.into(),
            hour: time.hour.into(),
            minute: time.minute.into(),
            second: time.second.into(),
        };
        rtc::set_time(fields, weekday.into())?;
        Ok(set_system_time(seconds)?)
    }
}

/// The application's wall clock: the system's time, which the RTC gave at boot when it kept it,
/// and which the network's time (SNTP) or the player sets since, the RTC with it. Its copies share
/// whether the time was set by hand.
#[derive(Clone)]
pub(crate) struct BoardClock(Arc<Shared>);

struct Shared {
    /// The RTC, when it started: else only the system's time is set.
    rtc: Option<Clock>,
    /// The time is the one the player set, and the NVS where that is kept.
    hand: Mutex<(bool, Option<NvsStore>)>,
}

impl BoardClock {
    /// The wall clock over the RTC, if it started, and the NVS, if it opened (without it, a time
    /// set by hand is said to be the network's after a restart).
    pub(crate) fn new(rtc: Option<Clock>, store: Option<NvsStore>) -> BoardClock {
        let hand = store.as_ref().and_then(|s| s.get(HAND)).is_some();
        BoardClock(Arc::new(Shared {
            rtc,
            hand: Mutex::new((hand, store)),
        }))
    }

    /// The network's time (SNTP): the RTC and the system's time set to it, no longer by hand.
    pub(crate) fn set_from_network(&self, seconds: u64) -> Result<(), Error> {
        self.write(seconds)?;
        self.by_hand(false)
    }

    /// Sets the RTC and the system's time, or the system's alone without the RTC.
    fn write(&self, seconds: u64) -> Result<(), Error> {
        match &self.0.rtc {
            Some(rtc) => rtc.set(seconds),
            None => Ok(set_system_time(seconds)?),
        }
    }

    /// Keeps whether the time was set by hand, in the NVS too.
    fn by_hand(&self, hand: bool) -> Result<(), Error> {
        let mut kept = self.0.hand.lock().map_err(|_| "the clock's lock")?;
        if kept.0 == hand {
            return Ok(());
        }
        kept.0 = hand;
        match (hand, kept.1.as_mut()) {
            (true, Some(store)) => store.set(HAND, b"1")?,
            (false, Some(store)) => store.remove(HAND)?,
            (_, None) => {}
        }
        Ok(())
    }
}

impl WallClock for BoardClock {
    fn now(&self) -> Option<u64> {
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
        (seconds >= KNOWN_FROM).then_some(seconds)
    }

    fn source(&self) -> Option<TimeSource> {
        self.now()?;
        let hand = self.0.hand.lock().is_ok_and(|kept| kept.0);
        Some(if hand {
            TimeSource::Hand
        } else {
            TimeSource::Network
        })
    }

    fn set(&mut self, seconds: u64) -> std::io::Result<()> {
        let other = |e: Error| std::io::Error::other(e.to_string());
        self.write(seconds).map_err(other)?;
        self.by_hand(true).map_err(other)
    }
}
