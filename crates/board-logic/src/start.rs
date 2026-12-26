//! What a start does after others that crashed: it reads the card, leaves its content out, or puts
//! the previous firmware back.
//!
//! A crash that the card's content causes comes back at each start, whatever the firmware: the
//! card is left out before the firmware is blamed.

use femtochess_platform::Content;

/// The starts that crash in a row before one leaves the card's content out.
pub const CARD_LEFT_OUT_AFTER: u32 = 2;
/// The starts that crash in a row, one of them without the card's content, before the previous
/// firmware is put back.
pub const RESCUE_AFTER: u32 = CARD_LEFT_OUT_AFTER + 1;

/// How the start before this one ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LastReset {
    Crash(Crash),
    /// The board's own restart: an install, the player's Restart.
    Restart,
    /// The power switched on, a button, anything else.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crash {
    /// A panic, a fault of the processor.
    Error,
    /// A watchdog's reset.
    Frozen,
}

/// The firmware kept on the card at the last install.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Previous {
    /// Another version than the one that runs, which can be put back.
    Another,
    /// The version that runs.
    Same,
    Missing,
}

/// What a start does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// The application starts, with or without the card's content.
    Application(Content),
    /// The previous firmware is put back.
    Rescue,
}

/// The starts that crashed in a row up to this one, `before` of them known at the last start.
pub fn failed_starts(before: u32, last: LastReset) -> u32 {
    match last {
        LastReset::Crash(_) => before.saturating_add(1),
        LastReset::Restart | LastReset::Other => 0,
    }
}

/// Whether a start may put the previous firmware back, before the card tells if there is one.
pub fn may_rescue(failed: u32) -> bool {
    failed >= RESCUE_AFTER
}

/// What a start does after `failed` starts that crashed in a row.
pub fn start(failed: u32, previous: Previous) -> Start {
    if may_rescue(failed) && previous == Previous::Another {
        Start::Rescue
    } else if failed >= CARD_LEFT_OUT_AFTER {
        Start::Application(Content::LeftOut)
    } else {
        Start::Application(Content::Read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CRASH: LastReset = LastReset::Crash(Crash::Error);

    /// What each start does while every one that `crashes` crashes, from the first.
    fn starts(previous: Previous, crashes: impl Fn(Start) -> bool) -> Vec<Start> {
        let (mut failed, mut last) = (0, LastReset::Other);
        let mut starts = Vec::new();
        for _ in 0..5 {
            failed = failed_starts(failed, last);
            let start = start(failed, previous);
            starts.push(start);
            last = if crashes(start) {
                CRASH
            } else {
                LastReset::Restart
            };
        }
        starts
    }

    const READ: Start = Start::Application(Content::Read);
    const LEFT_OUT: Start = Start::Application(Content::LeftOut);

    #[test]
    fn a_card_that_crashes_the_application_is_left_out_and_the_firmware_stays() {
        for previous in [Previous::Another, Previous::Same, Previous::Missing] {
            assert_eq!(
                starts(previous, |start| start == READ),
                [READ, READ, LEFT_OUT, READ, READ],
                "{previous:?}: once it ran, the card is read again"
            );
        }
    }

    #[test]
    fn a_firmware_that_crashes_without_the_card_too_is_replaced() {
        assert_eq!(
            starts(Previous::Another, |start| start != Start::Rescue),
            [READ, READ, LEFT_OUT, Start::Rescue, READ]
        );
    }

    #[test]
    fn without_another_firmware_the_card_stays_out() {
        for previous in [Previous::Same, Previous::Missing] {
            assert_eq!(
                starts(previous, |_| true),
                [READ, READ, LEFT_OUT, LEFT_OUT, LEFT_OUT]
            );
        }
        assert_eq!(start(u32::MAX, Previous::Missing), LEFT_OUT);
    }

    #[test]
    fn only_crashes_in_a_row_count() {
        assert_eq!(failed_starts(1, LastReset::Crash(Crash::Frozen)), 2);
        assert_eq!(failed_starts(2, LastReset::Restart), 0);
        assert_eq!(failed_starts(2, LastReset::Other), 0);
        assert_eq!(failed_starts(u32::MAX, CRASH), u32::MAX);
    }
}
