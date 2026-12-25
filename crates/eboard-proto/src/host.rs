//! The host side: how to start a session and the board state kept from the board's messages.

use std::time::Duration;

use crate::codec::{Command, Decoder, Message};
use crate::field::{Field, PieceCode};
use crate::protocol::{Debounce, Protocol, Reading};

/// Commands a host sends after opening the link: back to idle, one full dump, then updates.
pub const START_SEQUENCE: [Command; 3] =
    [Command::Reset, Command::SendBoard, Command::SendUpdateBoard];

/// The bytes of [`START_SEQUENCE`].
pub fn start_bytes() -> Vec<u8> {
    START_SEQUENCE.iter().map(|c| c.byte()).collect()
}

/// A snapshot of the e-board once its pieces have not changed for this long, so that sliding a
/// piece or the two halves of a capture do not show up as separate positions.
pub const DEBOUNCE: Duration = Duration::from_millis(200);

/// The USB e-board's protocol, host side: it asks for the trademark and a dump, then follows the
/// field updates. The e-board has no lights.
#[derive(Debug, Default)]
pub struct EBoardHost {
    decoder: Decoder,
    state: BoardState,
    outgoing: Vec<Vec<u8>>,
    recognised: bool,
}

impl EBoardHost {
    pub fn new() -> EBoardHost {
        EBoardHost::default()
    }
}

impl Protocol for EBoardHost {
    fn name(&self) -> &'static str {
        "e-board"
    }

    /// The trademark, then back to idle, a dump and the updates, in one write.
    fn start(&mut self, _now: Duration) {
        self.decoder = Decoder::new();
        self.state = BoardState::new();
        let mut start = vec![Command::SendTrademark.byte()];
        start.extend(start_bytes());
        self.outgoing.push(start);
    }

    /// The trademark asked for: any well-formed message is an answer.
    fn probe(&mut self, _now: Duration) {
        self.outgoing.push(vec![Command::SendTrademark.byte()]);
    }

    fn recognised(&self) -> bool {
        self.recognised
    }

    fn receive(&mut self, data: &[u8], _now: Duration) -> Vec<Reading> {
        let mut readings = Vec::new();
        for message in self.decoder.feed(data) {
            self.recognised = true;
            if let Message::Trademark(trademark) = &message {
                readings.push(Reading::Identified(trademark.clone()));
            }
            if self.state.apply(&message)
                && let Some(squares) = self.state.squares()
            {
                readings.push(Reading::Pieces(*squares));
            }
        }
        readings
    }

    fn lights(&mut self, _fields: &[Field], _now: Duration) {}

    fn outgoing(&mut self, _now: Duration) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.outgoing)
    }

    fn debounce(&self) -> Debounce {
        Debounce::Settle(DEBOUNCE)
    }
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
