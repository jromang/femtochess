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
    // Both phases round to guest cycles separately. On interruption the
    // contact still opens, without running any of the pause.
    let held = machine.run(seconds * 2.0 / 3.0, stop);
    contact(machine, false);
    held?;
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

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[derive(Default)]
    struct Clock {
        time: f64,
        fault: Option<Halt>,
    }

    impl Clocked for Clock {
        fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
            self.time += seconds / 2.0;
            if stop() {
                return Err(Halt::Stopped);
            }
            if let Some(error) = self.fault {
                return Err(error);
            }
            self.time += seconds / 2.0;
            Ok(())
        }

        fn seconds(&self) -> f64 {
            self.time
        }
    }

    #[test]
    fn a_contact_opens_once_even_if_the_clock_stops() {
        for (cancel, fault, result, up, end) in [
            (None, None, Ok(()), 2.0, 3.0),
            (Some(1), None, Err(Halt::Stopped), 1.0, 1.0),
            (Some(2), None, Err(Halt::Stopped), 2.0, 2.5),
            (None, Some(Halt::Crashed), Err(Halt::Crashed), 1.0, 1.0),
        ] {
            let mut clock = Clock { time: 0.0, fault };
            let calls = Cell::new(0);
            let stop = || {
                calls.set(calls.get() + 1);
                Some(calls.get()) == cancel
            };
            let mut trace = Vec::new();
            let actual = press(&mut clock, 3.0, &stop, |m, down| {
                trace.push((down, m.seconds()));
            });
            assert_eq!(actual, result);
            assert_eq!(trace, [(true, 0.0), (false, up)]);
            assert_eq!(clock.seconds(), end);
        }
    }
}
