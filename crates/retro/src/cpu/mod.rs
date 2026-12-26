//! The CPU cores of the vintage machines, but the 68000 family (the `m68k` crate's). Each is
//! tested on its own. Most follow MAME's cores (BSD-3-Clause); `crates/retro/UPSTREAM.md` says
//! which, how closely, and what is known of the others (`arm`, `sparclite`, `z8`).
//!
//! Each has its folder: `mod.rs` holds the registers, the lines and the interrupts, with the trait
//! of the board around the chip; `exec.rs` the instructions, one `match` over the opcodes;
//! `peripherals.rs` the timers and ports on the chip; `tests.rs` and `tests/` its tests. Where the
//! instructions need more than one file, what they share has its own (`alu.rs`, `memory.rs`…).
//! `idioms.rs` runs whole some loops of the machines' programs; `jit.rs` runs translated code
//! ([`accelerator`]).
//!
//! An instruction allocates nothing and calls nothing through a pointer but the H8/300's board.

mod accelerator;
pub(crate) mod arm;
#[cfg(feature = "arm-jit-check")]
pub use arm::check_blocks as check_arm_blocks;
pub(crate) mod avr8;
pub(crate) mod cosmac;
pub(crate) mod f8;
pub(crate) mod h8;
mod h8_flags;
#[cfg(feature = "h8-jit")]
mod h8_jit;
pub(crate) mod h8s;
pub(crate) mod hd6301;
pub(crate) mod hmcs40;
pub(crate) mod hmcs400;
pub(crate) mod i8080;
pub(crate) mod i86;
#[cfg(not(all(
    feature = "arm-jit",
    feature = "avr-jit",
    feature = "h8-jit",
    feature = "sparc-jit"
)))]
mod interpreted;
#[cfg(feature = "bench-waits")]
pub(crate) mod linked;
pub(crate) mod m65;
pub(crate) mod mcs48;
pub(crate) mod sparclite;
#[cfg(feature = "sparc-jit-check")]
pub use sparclite::check_arithmetic as check_sparc_arithmetic;
pub(crate) mod t11;
#[cfg(test)]
mod tests;
#[cfg(feature = "bench-waits")]
pub(crate) mod waits;
pub(crate) mod z8;
pub(crate) mod z80;

use accelerator::Accelerator;

/// A core, to what drives it: one instruction at a time on `B`, the board or the bus of its kind.
/// No dynamic dispatch: the core is built for each board into the loop that steps it.
///
/// The rest has the same names in all, and stays theirs, since the arguments differ: `reset`, `pc`,
/// `cycles` where the core counts them, `set_irq` and `hold_irq` for an interrupt line's level and
/// for a request that lasts until it is taken, `set_nmi`.
pub(crate) trait Cpu<B: ?Sized> {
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
