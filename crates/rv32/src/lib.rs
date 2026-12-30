//! An assembler of RV32 instructions for the JITs of `femtochess-retro-cpu`, which translate the
//! programs of vintage chess computers for the ESP32-P4 while they run.
//!
//! What it promises: every word of a [`Binary`] is an instruction that an emitter asked for by its
//! name, with operands that were checked. A register, a constant and a distance each have a type
//! whose values are those that an instruction can hold ([`Reg`], [`Imm`], [`BranchOffset`] and the
//! others), and [`Inst`] has no other fields. A value out of range is an [`Error`], found when the
//! code is finished; nothing is cut to fit. No other crate can make a [`Word`] or a [`Binary`] out
//! of numbers.
//!
//! What it does not promise is that the code is right: that a load comes after the check that its
//! address needs ([`SideExits::mem_guard`]) is up to the emitter, and `femtochess-rv32-sim` runs
//! the code of the tests in memories that it cannot leave.
//!
//! The way of a translation: an [`Emitter`] writes its instructions into a [`Code`]; its passes
//! go over them as [`Word`]s, an instruction in four bytes; [`Code::finish_compact`] optimizes and
//! compresses it into a [`Binary`]. Once the platform has run that for a while,
//! [`Layout::second`] translates again what runs the most.
// A constant or a distance that does not fit must be an error, not another one.
#![cfg_attr(
    not(test),
    warn(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss
    )
)]

mod code;
mod compact;
mod emitter;
mod exits;
mod hot;
mod imm;
mod inst;
mod optimize;
mod reg;
mod values;

pub use code::{Binary, Code, Header, Hole};
pub use emitter::Emitter;
pub use exits::{Extent, Guard, Page, SideExits};
pub use hot::{Hot, Layout};
pub use imm::{Amount, BranchOffset, Constant, Imm, JumpOffset, Upper};
pub use inst::{Alu, AluImm, Fence, Inst, Load, Shift, Store, Test, Unary, Vector, Word};
pub use reg::{Bank, Reg};
pub use values::Stats;

/// Why some code cannot be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("{0} is no constant of 12 bits")]
    Immediate(i32),
    #[error("a shift by {0}")]
    Amount(u32),
    #[error("{0:#x} has bits below those of an upper constant")]
    Upper(u32),
    #[error("a branch does not go {0} bytes far")]
    Branch(i32),
    #[error("a jump does not go {0} bytes far")]
    Jump(i32),
    #[error("instruction {0} was left out")]
    Unresolved(usize),
    #[error("instruction {0} goes nowhere, or is not there")]
    Destination(usize),
    #[error("entry {0} of the table is nowhere")]
    Entry(usize),
    #[error("paired offsets require an even number of entries and a single translation")]
    PairedTable,
    #[error("nothing to translate again")]
    NothingSelected,
    #[error("too long: {0}")]
    TooLong(usize),
    #[error("no memory left")]
    Memory,
}

impl From<std::collections::TryReserveError> for Error {
    fn from(_: std::collections::TryReserveError) -> Self {
        Self::Memory
    }
}
