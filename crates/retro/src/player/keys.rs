//! A momentary contact. Each machine supplies its own wiring and clock.

use std::ops::{BitAndAssign, BitOrAssign, Not};

use crate::follow::{Clocked, Halt};

pub(crate) fn press<M: Clocked>(
    machine: &mut M,
    seconds: f64,
    stop: &dyn Fn() -> bool,
    mut contact: impl FnMut(&mut M, bool),
) -> Result<(), Halt> {
    contact(machine, true);
    machine.run(seconds * 2.0 / 3.0, stop)?;
    contact(machine, false);
    machine.run(seconds / 3.0, stop)
}

/// Other contacts can stay held while one key is pressed.
pub(crate) fn key<M: Clocked, B: Copy + BitOrAssign + BitAndAssign + Not<Output = B>>(
    machine: &mut M,
    bits: B,
    register: impl Fn(&mut M) -> &mut B,
    seconds: f64,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    press(machine, seconds, stop, |m, down| {
        if down {
            *register(m) |= bits;
        } else {
            *register(m) &= !bits;
        }
    })
}
