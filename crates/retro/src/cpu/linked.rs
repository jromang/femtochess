//! The board bench's counts of what the 68040's and the SPARClite's translated code runs. One
//! engine's thread: native entries, those that came back early, and the interpreter's steps
//! between them. The loops run whole are not counted.

use std::cell::Cell;

thread_local! {
    static COUNTS: Cell<[u64; 3]> = const { Cell::new([0; 3]) };
}

pub(crate) fn counts() -> [u64; 3] {
    COUNTS.get()
}

pub(crate) fn reset() {
    COUNTS.set([0; 3]);
}

pub(crate) fn entry(early: bool) {
    let mut counts = COUNTS.get();
    counts[0] += 1;
    counts[1] += u64::from(early);
    COUNTS.set(counts);
}

pub(crate) fn step() {
    let mut counts = COUNTS.get();
    counts[2] += 1;
    COUNTS.set(counts);
}
