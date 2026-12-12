//! The host side: how to start a session and the board state kept from the board's messages.

use crate::codec::{Command, Message};
use crate::field::{Field, PieceCode};

/// Commands a host sends after opening the link: back to idle, one full dump, then updates.
pub const START_SEQUENCE: [Command; 3] =
    [Command::Reset, Command::SendBoard, Command::SendUpdateBoard];

/// The bytes of [`START_SEQUENCE`].
pub fn start_bytes() -> Vec<u8> {
    START_SEQUENCE.iter().map(|c| c.byte()).collect()
}

/// The pieces on the board as last reported. Unknown until the first dump.
#[derive(Clone, Debug, Default)]
pub struct BoardState {
    squares: Option<[PieceCode; Field::COUNT]>,
}

impl BoardState {
    pub fn new() -> BoardState {
        BoardState::default()
    }

    /// Applies a message; returns whether the pieces changed.
    pub fn apply(&mut self, message: &Message) -> bool {
        match (message, self.squares.as_mut()) {
            (Message::BoardDump(dump), current) => {
                let changed = current.is_none_or(|squares| squares != dump);
                self.squares = Some(*dump);
                changed
            }
            (Message::FieldUpdate { field, piece }, Some(squares)) => {
                let old = std::mem::replace(&mut squares[field.index()], *piece);
                old != *piece
            }
            _ => false,
        }
    }

    /// The pieces, once a dump has been received.
    pub fn squares(&self) -> Option<&[PieceCode; Field::COUNT]> {
        self.squares.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_need_a_dump_first() {
        let mut state = BoardState::new();
        let field = Field::new(10).expect("field");
        assert!(!state.apply(&Message::FieldUpdate {
            field,
            piece: PieceCode::BlackPawn
        }));
        assert!(state.squares().is_none());

        assert!(state.apply(&Message::BoardDump([PieceCode::Empty; 64])));
        assert!(state.apply(&Message::FieldUpdate {
            field,
            piece: PieceCode::BlackPawn
        }));
        assert!(!state.apply(&Message::FieldUpdate {
            field,
            piece: PieceCode::BlackPawn
        }));
        assert_eq!(state.squares().map(|s| s[10]), Some(PieceCode::BlackPawn));
    }
}
