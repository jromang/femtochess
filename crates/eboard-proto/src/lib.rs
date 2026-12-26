//! The protocols of electronic chessboards, without I/O.
//!
//! The USB e-board's serial protocol: the host sends one-byte commands; the board answers with
//! framed messages `[0x80 | id, size_msb, size_lsb, data…]`, where the size counts the three
//! header bytes and is split into two 7-bit halves.
//!
//! - [`codec`]: commands, messages, encoding and a streaming [`codec::Decoder`].
//! - [`host`]: what a host sends to start a session, and the board state it keeps.
//! - [`emulator`]: the board side, for simulators and tests.
//! - [`pegasus`]: the Pegasus board's Bluetooth protocol, board side (phone apps use our board).
//!
//! Other makers' boards, host side, ported from PicoChess:
//!
//! - [`certabo`]: Certabo's RFID boards (and occupancy-only boards speaking their protocol).
//! - [`chesslink`]: Millennium's ChessLink module.
//! - [`chessnut`]: Chessnut's boards.
//!
//! Every host side is a [`protocol::Protocol`]: bytes or reports in, the same readings out (whole
//! positions in the board's own numbering), and the lights' messages out.

// Outside data: a number keeps its value, and a text is not cut inside a character.
#![cfg_attr(
    not(test),
    warn(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
        clippy::string_slice
    )
)]

pub mod certabo;
pub mod chesslink;
pub mod chessnut;
pub mod codec;
pub mod emulator;
mod field;
pub mod host;
pub mod pegasus;
pub mod protocol;
pub mod saitek_osa;

pub use codec::{Command, Decoder, Message};
pub use emulator::BoardEmulator;
pub use field::{Field, PieceCode};
pub use host::{BoardState, EBoardHost};
pub use protocol::{Debounce, Protocol, Reading};

/// What the protocols' tests share.
#[cfg(test)]
pub(crate) mod testing {
    use crate::field::{Field, PieceCode};

    /// The field of a square's name, for a board in its normal orientation.
    pub(crate) fn field(name: &str) -> Field {
        let b = name.as_bytes();
        Field::from_file_rank(b[0] - b'a', b[1] - b'1').expect("a square")
    }

    /// The fields as a FEN placement, the board's eighth rank first.
    pub(crate) fn placement(fields: &[PieceCode; Field::COUNT]) -> String {
        fields
            .chunks(8)
            .map(|rank| {
                let mut row = String::new();
                let mut empty = 0;
                for p in rank {
                    match p.fen_char() {
                        Some(c) => {
                            if empty > 0 {
                                row.push_str(&empty.to_string());
                                empty = 0;
                            }
                            row.push(c);
                        }
                        None => empty += 1,
                    }
                }
                if empty > 0 {
                    row.push_str(&empty.to_string());
                }
                row
            })
            .collect::<Vec<_>>()
            .join("/")
    }
}
