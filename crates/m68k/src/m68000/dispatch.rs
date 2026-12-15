//! One dispatch per instruction (added to rc-m68k 0.4.2, which matched a decoded `Op` and then each operand's mode).
//!
//! `opcodes::DECODE` gives every opcode word a row (its pattern) and a class (where its operand is: a data register, an
//! address register, an immediate, `(An)`, `(An)+`, `-(An)`, `(d16,An)` or another memory mode; for a branch its kind).
//! Each row and class has a handler of its own, built from the same instruction code with the operation and the class
//! known when it is compiled, so that it does only what that form does. The handlers sit in a table of functions, one
//! per bus type.

use core::marker::PhantomData;

use crate::bus::Bus;
use crate::m68000::Timing;
use crate::m68000::cpu::Cpu;
use crate::m68000::opcodes::{DECODE, row_class, row_op};

/// How an instruction ended: done, with internal clocks still to pass to `Bus::sync`, or with an exception.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(crate) enum End {
    Done,
    Unsynced,
    Fault,
}

type Handler<T, B> = fn(&mut Cpu<T>, &mut B, u16) -> End;

/// The handler of row `ROW` built for class `C`.
fn handler<T: Timing, B: Bus, const ROW: usize, const C: u8>(
    cpu: &mut Cpu<T>,
    bus: &mut B,
    opcode: u16,
) -> End {
    cpu.begin();
    match cpu.execute(bus, opcode, const { row_op(ROW) }, C) {
        // Known when the handler is compiled: whether the instruction ended with an interval.
        Ok(()) if cpu.synced() => End::Done,
        Ok(()) => End::Unsynced,
        Err(_) => End::Fault,
    }
}

/// The eight classes of one row.
macro_rules! row {
    ($row:expr) => {
        [
            handler::<T, B, { $row }, { row_class($row, 0) }>,
            handler::<T, B, { $row }, { row_class($row, 1) }>,
            handler::<T, B, { $row }, { row_class($row, 2) }>,
            handler::<T, B, { $row }, { row_class($row, 3) }>,
            handler::<T, B, { $row }, { row_class($row, 4) }>,
            handler::<T, B, { $row }, { row_class($row, 5) }>,
            handler::<T, B, { $row }, { row_class($row, 6) }>,
            handler::<T, B, { $row }, { row_class($row, 7) }>,
        ]
    };
}

/// Rows `16 * hi` to `16 * hi + 15` for each `hi`.
macro_rules! rows {
    ($($hi:literal)*) => {
        [$(
            row!(16 * $hi), row!(16 * $hi + 1), row!(16 * $hi + 2), row!(16 * $hi + 3),
            row!(16 * $hi + 4), row!(16 * $hi + 5), row!(16 * $hi + 6), row!(16 * $hi + 7),
            row!(16 * $hi + 8), row!(16 * $hi + 9), row!(16 * $hi + 10), row!(16 * $hi + 11),
            row!(16 * $hi + 12), row!(16 * $hi + 13), row!(16 * $hi + 14), row!(16 * $hi + 15),
        )*]
    };
}

/// The handlers for one bus type: 256 rows (the patterns', MOVE's to memory and illegal ones) of 8 classes, so that any
/// `DECODE` entry masked to 11 bits is an index.
struct Handlers<T, B>(PhantomData<fn() -> (T, B)>);

impl<T: Timing, B: Bus> Handlers<T, B> {
    const TABLE: [[Handler<T, B>; 8]; 256] = rows!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15);
}

/// Executes `opcode`. Its internal clocks after its last bus cycle stay in `Cpu::unsynced` (a trace follows them).
#[inline(always)]
pub(crate) fn execute<T: Timing, B: Bus>(cpu: &mut Cpu<T>, bus: &mut B, opcode: u16) -> End {
    let entry = DECODE[opcode as usize];
    let table = &Handlers::<T, B>::TABLE;
    table.as_flattened()[(entry & 0x7FF) as usize](cpu, bus, opcode)
}
