//! What the last key pressed for "move now" did, for `examples/keys.rs`.

use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// The machine showed a move.
    Taken,
    /// It showed none in good time.
    Lost,
}

thread_local! {
    static LAST: Cell<Option<(Press, f64)>> = const { Cell::new(None) };
    static THOUGHT: Cell<f64> = const { Cell::new(0.0) };
}

pub(super) fn note(press: Press, seconds: f64) {
    LAST.set(Some((press, seconds)));
}

pub(super) fn thought(seconds: f64) {
    THOUGHT.set(seconds);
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
