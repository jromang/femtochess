//! The numbers that Polyglot's opening books give a position (a Zobrist key) and a move. The books
//! themselves are read by `femtochess-engines`; the opening tree and the puzzles store the same
//! numbers in files of their own.

// Outside data: an index is one that was checked, and a number keeps its value.
#![cfg_attr(
    not(test),
    warn(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
        clippy::indexing_slicing,
        clippy::string_slice
    )
)]

use shakmaty::zobrist::Zobrist64;
use shakmaty::{Chess, EnPassantMode, Move, Position, Role, Square};

/// How the engine chooses among the entries that meet the minimum share.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Selection {
    #[default]
    Weighted,
    Highest,
}

/// An inclusive percentage of the total legal weight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "u8")]
pub struct Share(u8);

/// A proven book move. When all legal weights are zero, there is no percentage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookShare {
    Unweighted,
    Percent(Share),
}

/// One legal reply, combining all entries for the same move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BookMove {
    pub best: Move,
    pub share: BookShare,
}

/// The first draw and the untried replies, all from the same read of the book.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookReplies {
    selected: BookMove,
    remaining: std::collections::VecDeque<BookMove>,
    total: usize,
}

impl BookReplies {
    pub fn new(selected: BookMove, remaining: std::collections::VecDeque<BookMove>) -> Self {
        Self {
            selected,
            total: 1 + remaining.len(),
            remaining,
        }
    }

    pub fn selected(&self) -> BookMove {
        self.selected
    }

    pub fn number(&self) -> usize {
        self.total - self.remaining.len()
    }

    pub fn total(&self) -> usize {
        self.total
    }

    pub fn next_reply(&self) -> Option<BookMove> {
        self.remaining.front().copied()
    }

    pub fn advance(&mut self) -> Option<BookMove> {
        self.selected = self.remaining.pop_front()?;
        Some(self.selected)
    }
}

impl Share {
    pub fn percent(self) -> u8 {
        self.0
    }
}

#[derive(Debug)]
pub struct InvalidShare;

impl std::fmt::Display for InvalidShare {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("a share cannot exceed 100%")
    }
}

impl std::error::Error for InvalidShare {}

impl TryFrom<u8> for Share {
    type Error = InvalidShare;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        if value <= 100 {
            Ok(Self(value))
        } else {
            Err(InvalidShare)
        }
    }
}

/// A limit of six includes White's and Black's sixth move.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BookPlay {
    pub selection: Selection,
    pub minimum: Share,
    pub moves: Option<std::num::NonZeroU8>,
}

impl BookPlay {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// The Polyglot key of a position.
pub fn key(position: &Chess) -> u64 {
    // Polyglot hashes the en passant file when a pawn could take, legal or not.
    position
        .zobrist_hash::<Zobrist64>(EnPassantMode::PseudoLegal)
        .0
}

/// The Polyglot encoding of a move: to square, from square, promotion; castling is the king
/// taking its own rook.
pub fn encode(m: Move) -> u16 {
    let from = m.from().map_or(0, u16::from);
    let to = u16::from(m.to());
    let promotion = match m.promotion() {
        Some(Role::Knight) => 1,
        Some(Role::Bishop) => 2,
        Some(Role::Rook) => 3,
        Some(Role::Queen) => 4,
        _ => 0,
    };
    to | (from << 6) | (promotion << 12)
}

/// The legal move a book entry stands for in `position`, if any.
pub fn decode(raw: u16, position: &Chess) -> Option<Move> {
    let to = Square::new(u32::from(raw & 63));
    let from = Square::new(u32::from((raw >> 6) & 63));
    let promotion = match (raw >> 12) & 7 {
        1 => Some(Role::Knight),
        2 => Some(Role::Bishop),
        3 => Some(Role::Rook),
        4 => Some(Role::Queen),
        _ => None,
    };
    // A castling move's destination in shakmaty is also its rook's square.
    position
        .legal_moves()
        .into_iter()
        .find(|m| m.from() == Some(from) && m.to() == to && m.promotion() == promotion)
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::uci::UciMove;

    fn play(moves: &[&str]) -> Chess {
        let mut pos = Chess::default();
        for uci in moves {
            let m = uci
                .parse::<UciMove>()
                .expect("uci")
                .to_move(&pos)
                .expect("legal");
            pos.play_unchecked(m);
        }
        pos
    }

    #[test]
    fn keys_match_the_format_test_positions() {
        // From the Polyglot book format description.
        let cases: [(&[&str], u64); 9] = [
            (&[], 0x463b96181691fc9c),
            (&["e2e4"], 0x823c9b50fd114196),
            (&["e2e4", "d7d5"], 0x0756b94461c50fb0),
            (&["e2e4", "d7d5", "e4e5"], 0x662fafb965db29d4),
            (&["e2e4", "d7d5", "e4e5", "f7f5"], 0x22a48b5a8e47ff78),
            (
                &["e2e4", "d7d5", "e4e5", "f7f5", "e1e2"],
                0x652a607ca3f242c1,
            ),
            (
                &["e2e4", "d7d5", "e4e5", "f7f5", "e1e2", "e8f7"],
                0x00fdd303c946bdd9,
            ),
            (
                &["a2a4", "b7b5", "h2h4", "b5b4", "c2c4"],
                0x3c8123ea7b067637,
            ),
            (
                &["a2a4", "b7b5", "h2h4", "b5b4", "c2c4", "b4c3", "a1a3"],
                0x5c3f9b829b279560,
            ),
        ];
        for (moves, expected) in cases {
            assert_eq!(key(&play(moves)), expected, "after {moves:?}");
        }
    }

    /// Any of the four roles, a capture or not, and castling, the king taking its own rook.
    #[test]
    fn a_move_is_read_back() {
        for fen in [
            "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1",
            "3r4/2P5/8/8/8/8/k7/4K3 w - - 0 1",
        ] {
            let position = femtochess_test_support::position(fen);
            for m in position.legal_moves() {
                assert_eq!(decode(encode(m), &position), Some(m));
            }
        }
        assert_eq!(decode(0, &Chess::default()), None);
    }
}
