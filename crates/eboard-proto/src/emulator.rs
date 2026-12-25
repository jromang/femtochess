//! The board side of the protocol: a board that answers commands like a real one.
//!
//! Used by the desktop simulator (an e-board in a window) and by tests.

use crate::codec::{Command, Message};
use crate::field::{Field, PieceCode};

/// An emulated electronic chessboard.
#[derive(Clone, Debug)]
pub struct BoardEmulator {
    squares: [PieceCode; Field::COUNT],
    updates: bool,
    outgoing: Vec<u8>,
    trademark: String,
    serial: String,
    version: (u8, u8),
    /// Its cable: unplugged, it hears nothing and says nothing.
    plugged: bool,
}

impl Default for BoardEmulator {
    fn default() -> BoardEmulator {
        BoardEmulator {
            squares: [PieceCode::Empty; Field::COUNT],
            updates: false,
            outgoing: Vec::new(),
            trademark: "FemtoChess emulated board".to_string(),
            serial: "00000".to_string(),
            version: (1, 0),
            plugged: true,
        }
    }
}

impl BoardEmulator {
    /// An empty board.
    pub fn new() -> BoardEmulator {
        BoardEmulator::default()
    }

    /// The pieces on the board, in the board's numbering.
    pub fn squares(&self) -> &[PieceCode; Field::COUNT] {
        &self.squares
    }

    /// The piece on a field.
    pub fn get(&self, field: Field) -> PieceCode {
        self.squares[field.index()]
    }

    /// Puts a piece on a field, or empties it; reports the change if the host asked for updates.
    pub fn set(&mut self, field: Field, piece: PieceCode) {
        if self.squares[field.index()] == piece {
            return;
        }
        self.squares[field.index()] = piece;
        if self.updates {
            self.send(&Message::FieldUpdate { field, piece });
        }
    }

    /// Replaces every field at once, reporting each change as a real board would.
    pub fn set_all(&mut self, squares: &[PieceCode; Field::COUNT]) {
        for field in Field::all() {
            self.set(field, squares[field.index()]);
        }
    }

    /// Whether its cable is plugged in.
    pub fn plugged(&self) -> bool {
        self.plugged
    }

    /// Plugs its cable in or pulls it out. Unplugged, it loses what it was sending and the
    /// updates the host asked for, as a board switched off; its pieces stay where they are.
    pub fn plug(&mut self, plugged: bool) {
        self.plugged = plugged;
        if !plugged {
            self.updates = false;
            self.outgoing.clear();
        }
    }

    /// Handles command bytes from the host.
    pub fn receive(&mut self, bytes: &[u8]) {
        if !self.plugged {
            return;
        }
        for &byte in bytes {
            match Command::from_byte(byte) {
                Command::Reset => self.updates = false,
                Command::SendBoard => self.send(&Message::BoardDump(self.squares)),
                Command::SendUpdate | Command::SendUpdateBoard | Command::SendUpdateNice => {
                    self.updates = true;
                }
                Command::SendTrademark => self.send(&Message::Trademark(self.trademark.clone())),
                Command::ReturnSerialNr => self.send(&Message::SerialNr(self.serial.clone())),
                Command::SendVersion => {
                    let (major, minor) = self.version;
                    self.send(&Message::Version { major, minor });
                }
                _ => {}
            }
        }
    }

    /// Takes the bytes the board has sent since the last call.
    pub fn take_output(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.outgoing)
    }

    fn send(&mut self, message: &Message) {
        if self.plugged {
            self.outgoing.extend(message.encode());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::Decoder;

    #[test]
    fn answers_like_a_board() {
        let mut board = BoardEmulator::new();
        let e2 = Field::from_file_rank(4, 1).expect("e2");
        board.set(e2, PieceCode::WhitePawn);
        assert!(
            board.take_output().is_empty(),
            "no updates before the host asks"
        );

        board.receive(&[Command::SendBoard.byte(), Command::SendUpdateBoard.byte()]);
        board.set(e2, PieceCode::Empty);
        let messages = Decoder::new().feed(&board.take_output());
        assert!(
            matches!(messages[0], Message::BoardDump(squares) if squares[e2.index()] == PieceCode::WhitePawn)
        );
        assert_eq!(
            messages[1],
            Message::FieldUpdate {
                field: e2,
                piece: PieceCode::Empty
            }
        );

        board.receive(&[Command::Reset.byte()]);
        board.set(e2, PieceCode::WhitePawn);
        assert!(board.take_output().is_empty(), "reset stops updates");
    }

    #[test]
    fn unplugged_it_is_silent_and_forgets_the_updates() {
        let mut board = BoardEmulator::new();
        let e2 = Field::from_file_rank(4, 1).expect("e2");
        board.receive(&[Command::SendUpdateBoard.byte()]);
        board.plug(false);
        board.set(e2, PieceCode::WhitePawn);
        board.receive(&[Command::SendBoard.byte()]);
        assert!(board.take_output().is_empty());

        board.plug(true);
        board.set(e2, PieceCode::Empty);
        assert!(board.take_output().is_empty(), "updates asked for again");
        board.receive(&[Command::SendBoard.byte()]);
        let messages = Decoder::new().feed(&board.take_output());
        assert!(matches!(messages[0], Message::BoardDump(_)));
    }
}
