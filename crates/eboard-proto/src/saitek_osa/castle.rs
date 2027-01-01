//! Renaissance OSA 1.5. The BOSAL `$` command passes a MOSAL message to
//! the board. Block 1B, fields 8–16 drive the lamps without changing the
//! game. The sensors take over when the king is lifted.

use super::{Attempt, Command, Firmware, Guidance, Osa, PieceCode, Pieces, Transfer, is_castle};

impl Osa {
    pub(super) fn queue_castle(&mut self, mv: &str, before: &Pieces) -> bool {
        // A rook or queen can also play e8-g8. Only the king castles.
        let (notation, black) = match mv {
            "e8g8" if before[4] == PieceCode::BlackKing => ("O-O", Some(true)),
            "e8c8" if before[4] == PieceCode::BlackKing => ("O-O-O", Some(true)),
            "e1g1" if before[60] == PieceCode::WhiteKing => ("O-O", Some(false)),
            "e1c1" if before[60] == PieceCode::WhiteKing => ("O-O-O", Some(false)),
            // Explicit OSA notation omits the colour.
            _ if is_castle(mv) => (
                mv,
                self.last_move
                    .as_ref()
                    .map(|m| m.piece.is_ascii_uppercase()),
            ),
            _ => return false,
        };
        if self.firmware != Firmware::Renaissance {
            self.queue_move(notation, false, Attempt::First);
            return true;
        }
        // MOVE would put both pieces in their final squares in the
        // Renaissance's diagram. Lifting the king then lights the rook.
        self.cancel_guidance();
        if let Some(black) = black {
            let line = self.orientation.announcement(black, notation);
            self.queue.push_back(Command::Guide(Guidance::Castle(line)));
        }
        true
    }

    pub(super) fn cancel_castle_display(&mut self) {
        // Sensor reports can precede or replace the display prompt.
        if matches!(self.awaiting(), Some(Command::Guide(Guidance::Castle(_)))) {
            self.transfer = Transfer::Idle;
        }
        if matches!(
            self.queue.front(),
            Some(Command::Guide(Guidance::Castle(_)))
        ) {
            self.queue.pop_front();
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) enum Orientation {
    #[default]
    Normal,
    Reversed,
}

impl Orientation {
    fn announcement(self, black: bool, notation: &str) -> String {
        let reversed = matches!(self, Self::Reversed);
        let physical = |file: u8| if reversed { 7 - file } else { file };
        let from = physical(4);
        let to = physical(if notation == "O-O" { 6 } else { 2 });
        // Each square spans two adjacent columns and two rows of lamps.
        // Row 8 needs a ninth bit, carried in both column selectors.
        let (top, rows) = if black == reversed {
            (0, 3)
        } else {
            (0x10, 0x80)
        };
        let left = 0x60 | top | from;
        let right = 0xA0 | top | (from + 1);
        // Preserve the side to move and the ANALYSIS indicators. The ROM
        // XORs the last three fields into the first three on its own timer.
        let side = if black { 0x40 } else { 0x20 };
        let toggle_left = from ^ to;
        let toggle_right = (from + 1) ^ (to + 1);
        format!(
            "$0E001B0008{left:02X}{rows:02X}{right:02X}{side:02X}0420{toggle_left:02X}00{toggle_right:02X}\r"
        )
    }
}
