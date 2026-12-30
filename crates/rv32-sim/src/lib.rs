//! Runs RV32 machine code on the PC, for the tests of the vintage machines' JITs: the code that
//! `femtochess-retro-cpu` emits for the ESP32-P4 is executed here one instruction at a time, and the
//! first thing it does wrong stops it with a [`Trap`] that names the place and the instruction.
//!
//! Only tests depend on this crate. It knows RV32IMC with Zba, Zbb and Zbs, and the two transfers
//! of the P4's vector unit that the 68040 backend emits ([`Inst::VectorLoad`]). It has no
//! privileged mode, interrupts, floating point or atomics: an instruction from outside this set is
//! a fault, since nothing on the board would have been asked to run it.
//!
//! **Addresses.** Emitted code receives pointers. On the PC they would be 64 bits wide, and
//! following them would take `unsafe`. The code gets 32-bit addresses that exist only here: each
//! memory it may touch is a [`Segment`], a slice with the address at which the code sees it, and
//! every access is resolved to one of them, with its bounds, or refused. The segments lie far
//! apart, so that an access that leaves one reaches no other.
//!
//! **What is refused** beyond the instruction set's own rules: an access that is not aligned (the
//! P4 performs it, but the emitters promise not to need it), a jump outside the code, a call that
//! returns with a preserved register or the stack pointer changed, and a call that runs longer
//! than it was allowed.

mod decode;
mod hart;
mod memory;

pub use decode::{Alu, Compare, Inst, Unary, Width, decode, expand};
pub use hart::{Cause, Code, Hart, MapError, Section, Trap, call};
pub use memory::{Access, Backing, Fault, Memory, Refusal, Segment};
