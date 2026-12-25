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
