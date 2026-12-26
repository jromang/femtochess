//! What the last key pressed for "move now" did, for `examples/keys.rs`.

use std::cell::Cell;

pub use super::Press;
use super::{Speed, probe};

thread_local! {
    static LAST: Cell<Option<(Press, f64)>> = const { Cell::new(None) };
    static THOUGHT: Cell<f64> = const { Cell::new(0.0) };
}

pub(super) struct Survey;

impl probe::Probe for Survey {
    fn begin(_: probe::Phase, _: Speed) -> Self {
        Self
    }

    fn thought(seconds: f64) {
        THOUGHT.set(seconds);
    }

    fn hurried(press: Press, seconds: f64) {
        LAST.set(Some((press, seconds)));
    }
}

/// What the key did, and how long after the search's start (seconds of the machine's time);
/// once.
pub fn last() -> Option<(Press, f64)> {
    LAST.take()
}

/// How long the last move took to be shown (seconds of the machine's time).
pub fn seconds() -> f64 {
    THOUGHT.get()
}
