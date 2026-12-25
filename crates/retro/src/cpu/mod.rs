//! The CPU cores of the vintage machines, but the 68000 family (the `rc-m68k` crate's). Each is
//! tested on its own. Most follow MAME's cores (BSD-3-Clause); `crates/retro/UPSTREAM.md` says
//! which, how closely, and what is known of the others (`arm`, `sparclite`, `z8`).

mod accelerator;
pub(crate) mod arm;
#[cfg(feature = "arm-jit-check")]
pub use arm::check_blocks as check_arm_blocks;
pub mod avr8;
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
#[cfg(feature = "bench-waits")]
pub(crate) mod linked;
pub mod m65;
pub mod mcs48;
pub(crate) mod sparclite;
#[cfg(feature = "sparc-jit-check")]
pub use sparclite::check_arithmetic as check_sparc_arithmetic;
pub mod t11;
#[cfg(test)]
mod tests;
pub(crate) mod z8;
pub mod z80;

use accelerator::Accelerator;

/// Why a run stopped early.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Halt {
    Stopped,
    /// The CPU met an instruction it cannot run.
    Crashed,
}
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

