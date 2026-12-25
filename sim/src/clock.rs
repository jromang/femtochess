//! The PC's clock as the device's wall clock: the PC's own time (its network's, for the screens),
//! or, set by hand, an offset over it: the PC's clock itself is never changed. `--clock unset`
//! starts without a time, as a board whose clock lost it.

use std::time::{SystemTime, UNIX_EPOCH};

use femtochess_platform::{KNOWN_FROM, TimeSource, WallClock};

#[derive(Debug)]
pub(crate) struct PcClock {
    /// What is added to the PC's time; none while the time is not set.
    offset: Option<i64>,
    /// The time was set by hand.
    hand: bool,
}

impl PcClock {
    /// The PC's time, or none until it is set by hand (`set` false).
    pub(crate) fn new(set: bool) -> PcClock {
        PcClock {
            offset: set.then_some(0),
            hand: false,
        }
    }
}

/// The PC's time, in seconds since 1970.
fn pc_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX / 2))
}

impl WallClock for PcClock {
    fn now(&self) -> Option<u64> {
        let seconds = pc_now().checked_add(self.offset?)?;
        u64::try_from(seconds).ok().filter(|&s| s >= KNOWN_FROM)
    }

    fn source(&self) -> Option<TimeSource> {
        self.now()?;
        Some(if self.hand {
            TimeSource::Hand
        } else {
            TimeSource::Network
        })
    }

    fn set(&mut self, seconds: u64) -> std::io::Result<()> {
        let seconds = i64::try_from(seconds).map_err(std::io::Error::other)?;
        self.offset = Some(seconds - pc_now());
        self.hand = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_by_hand_over_the_pcs_time() {
        let mut clock = PcClock::new(true);
        assert!(clock.now().is_some_and(|s| s >= KNOWN_FROM));
        assert_eq!(clock.source(), Some(TimeSource::Network));

        let mut unset = PcClock::new(false);
        assert_eq!((unset.now(), unset.source()), (None, None));
        let at = 1_797_427_920; // 2026-12-16 13:32 UTC
        unset.set(at).expect("set");
        assert!(unset.now().is_some_and(|s| s.abs_diff(at) <= 2));
        assert_eq!(unset.source(), Some(TimeSource::Hand));
        clock.set(at).expect("set");
        assert_eq!(clock.source(), Some(TimeSource::Hand));
    }
}
