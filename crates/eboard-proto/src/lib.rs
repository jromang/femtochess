//! The serial protocol spoken by USB electronic chessboards.
//!
//! The host sends one-byte commands; the board answers with framed messages
//! `[0x80 | id, size_msb, size_lsb, data…]`, where the size counts the three header bytes
//! and is split into two 7-bit halves.
//!
//! - [`codec`]: commands, messages, encoding and a streaming [`codec::Decoder`].
//! - [`host`]: what a host sends to start a session, and the board state it keeps.
//! - [`emulator`]: the board side, for simulators and tests.

pub mod codec;
pub mod emulator;
mod field;
pub mod host;
pub mod pegasus;

pub use codec::{Command, Decoder, Message};
pub use emulator::BoardEmulator;
pub use field::{Field, PieceCode};
pub use host::BoardState;
