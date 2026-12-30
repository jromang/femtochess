//! The processors of the vintage machines, with what drives them: their buses, the loops that run
//! them, and the translators of their code for the board. The 68000 family's own cores are the
//! `m68k` crate's.
//!
//! # The cores
//!
//! Each is tested on its own. Most follow MAME's cores (BSD-3-Clause); `crates/retro/UPSTREAM.md`
//! says which, how closely, and what is known of the others (`arm`, `sparclite`, `z8`).
//!
//! Each has its folder: `mod.rs` holds the registers, the lines and the interrupts, with the trait
//! of the board around the chip; `exec.rs` the instructions, one `match` over the opcodes;
//! `peripherals.rs` the timers and ports on the chip; `tests.rs` and `tests/` its tests. Where the
//! instructions need more than one file, what they share has its own (`alu.rs`, `memory.rs`…).
//! `idioms.rs` runs whole some loops of the machines' programs; `jit.rs` runs translated code
//! ([`accelerator`]).
//!
//! An instruction allocates nothing and calls nothing through a pointer but the H8/300's board.
//!
//! # What runs them
//!
//! - [`bus65`], [`bus8`], [`bus68k`]: a bus for each family of processors, whose memory map is data
//!   and whose I/O is behind a call. A core is thus built once, here, and not for each machine.
//! - [`run`]: the loops that step a core from one deadline to the next.
//! - `jit*`, `rv32`, `jit68k`: the translators, and how the board publishes what they emit. They
//!   stay with the cores, whose registers they read, and in one crate with the publication: nothing
//!   outside can make an `rv32::Image`, which the board's `unsafe` relies on.

/// The `Debug` of what holds memories or a board: its name, and the fields that say where it is.
macro_rules! debug_of {
    ([$($head:tt)*] $name:literal $(, $field:ident)*) => {
        $($head)* {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct($name)
                    $(.field(stringify!($field), &self.$field))*
                    .finish_non_exhaustive()
            }
        }
    };
}

mod accelerator;
pub mod arm;
pub mod avr8;
pub mod bus65;
pub mod bus68k;
pub mod bus8;
/// The translated code of the cores against their interpreters, instruction by instruction:
/// `tools/vintage/rv32/bench.rs` runs them on RV32, and the tests on the PC.
#[cfg(any(
    feature = "arm-jit-check",
    feature = "avr-jit-check",
    feature = "h8-jit-check",
    feature = "sparc-jit-check"
))]
pub mod checks {
    #[cfg(feature = "arm-jit-check")]
    pub use crate::arm::check_blocks as arm;
    #[cfg(feature = "avr-jit-check")]
    pub use crate::avr8::check_opcodes as avr8;
    #[cfg(feature = "h8-jit-check")]
    pub use crate::h8::check_opcodes as h8;
    #[cfg(feature = "h8-jit-check")]
    pub use crate::h8s::check_opcodes as h8s;
    #[cfg(feature = "sparc-jit-check")]
    pub use crate::sparclite::check_arithmetic as sparclite;
}
pub mod cosmac;
pub mod f8;
pub mod h8;
mod h8_flags;
#[cfg(feature = "h8-jit")]
mod h8_jit;
pub mod h8s;
pub mod hd6301;
pub mod hmcs40;
pub mod hmcs400;
pub mod i8080;
pub mod i86;
#[cfg(not(all(
    feature = "arm-jit",
    feature = "avr-jit",
    feature = "h8-jit",
    feature = "sparc-jit"
)))]
mod interpreted;
#[cfg(feature = "m68k-jit")]
pub mod jit68k;
#[cfg(feature = "bench-waits")]
pub mod linked;
pub mod m65;
pub mod mcs48;
pub mod run;
#[cfg(any(
    feature = "m68k-jit",
    feature = "i386-jit",
    feature = "h8-jit",
    feature = "avr-jit",
    feature = "arm-jit",
    feature = "sparc-jit"
))]
pub mod rv32;
pub mod sparclite;
pub mod t11;
#[cfg(test)]
mod tests;
#[cfg(feature = "bench-waits")]
pub mod waits;
pub mod z8;
pub mod z80;

use accelerator::Accelerator;

/// A core, to what drives it: one instruction at a time on `B`, the board or the bus of its kind.
/// No dynamic dispatch: the core is built for each board into the loop that steps it.
///
/// The rest has the same names in all, and stays theirs, since the arguments differ: `reset`, `pc`,
/// `cycles` where the core counts them, `set_irq` and `hold_irq` for an interrupt line's level and
/// for a request that lasts until it is taken, `set_nmi`.
pub trait Cpu<B: ?Sized> {
    /// Runs one instruction, or takes an interrupt, or lets time go by while the program waits for
    /// one. The cycles it took, in the unit the core's module gives; [`Halt::Crashed`] at an
    /// instruction the core does not have, for those that stop there.
    fn step(&mut self, board: &mut B) -> Result<u32, Halt>;
}

/// Why a run stopped early.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Halt {
    #[error("stopped")]
    Stopped,
    /// The CPU met an instruction it cannot run.
    #[error("its processor met an instruction that it cannot run")]
    Crashed,
    /// The machine does not take what its hands ask: a promotion that it has no key for, a level
    /// that it never shows.
    #[error("it does not take what it is asked")]
    Refused,
}
