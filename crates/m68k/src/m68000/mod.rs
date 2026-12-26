//! Motorola MC68000 CPU core.
//!
//! Sources: *M68000 8-/16-/32-Bit Microprocessors User's Manual*, ninth edition (Motorola, 1993; M68000UM/AD),
//! cited as "UM" with a section number, and the *M68000 Family Programmer's Reference Manual* (M68000PM/AD),
//! cited as "PRM". Instruction behaviour and cycle counts are checked against SingleStepTests/680x0
//! (`tests/m68000_singlestep.rs`; `cargo xtask data` fetches them).

mod cpu;
#[cfg(feature = "disassemble")]
pub(crate) mod disassemble;
mod dispatch;
mod ea;
mod exception;
pub mod opcodes;
mod ops;
mod timing;

pub use cpu::{Cpu, RunState};
pub use exception::{ExceptionRecord, FaultInfo};
pub use timing::{BusCycles, Timing};
