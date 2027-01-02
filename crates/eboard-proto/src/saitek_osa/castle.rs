//! Renaissance OSA 1.5. The BOSAL `$` command passes a MOSAL message to
//! the board. Block 1B, fields 8–16 drive the lamps without changing the
//! game. Reading the same block leaves the sensor events for the ROM.

use std::time::Duration;

use super::{Attempt, Command, Firmware, Guidance, Osa, PieceCode, Pieces, Transfer, is_castle};

const LAMP_WRITE: &str = "$0E001B0008";
// At 1200 baud a complete read takes about a second. A delayed prompt
// could otherwise trigger a lamp write long after the king has landed.
const READ_LIMIT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct King {
    black: bool,
    file: u8,
}

#[derive(Debug)]
pub(super) struct Watch {
    king: King,
    due: Duration,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Stage {
    Waiting,
    Confirm,
    Verify,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Status {
    Missing,
    Idle,
    Held,
    Stale,
    Other,
    Invalid,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Action {
    Announce(King, String),
    Read {
        king: King,
        stage: Stage,
        status: Status,
    },
    Destination(King, String),
    Restore,
}

impl Action {
    pub(super) fn bytes(&self) -> &[u8] {
        match self {
            Self::Announce(_, line) | Self::Destination(_, line) => line.as_bytes(),
            Self::Read { .. } => b"$050010001B\r",
            Self::Restore => Command::Analysis.bytes(),
        }
    }

    fn needs_restore(&self) -> bool {
        matches!(
            self,
            Self::Destination(..)
                | Self::Read {
                    stage: Stage::Verify,
                    ..
                }
        )
    }
}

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
            let king = King {
                black,
                file: if notation == "O-O" { 6 } else { 2 },
            };
            self.display(Action::Announce(
                king,
                self.orientation.lamps(king, Display::Both),
            ));
        }
        true
    }

    fn display(&mut self, action: Action) {
        self.queue
            .push_back(Command::Guide(Guidance::Castle(action)));
    }

    fn read_castle(&mut self, king: King, stage: Stage) {
        self.display(Action::Read {
            king,
            stage,
            status: Status::Missing,
        });
    }

    pub(super) fn poll_castle(&mut self, now: Duration) {
        if self.queue.is_empty()
            && self.decoder.line.is_empty()
            && let Some(watch) = self.castle_watch.take_if(|w| now >= w.due)
        {
            self.read_castle(watch.king, Stage::Waiting);
        }
    }

    pub(super) fn castle_status(&mut self, line: &str) -> bool {
        let Transfer::Awaiting {
            command:
                Command::Guide(Guidance::Castle(Action::Read {
                    king,
                    stage,
                    status,
                })),
            ..
        } = &mut self.transfer
        else {
            return false;
        };
        *status = if *status == Status::Missing {
            self.orientation.status(*king, stage, line)
        } else {
            Status::Invalid
        };
        true
    }

    pub(super) fn castle_ready(&mut self, action: Action, sent: Duration, now: Duration) {
        if !self.queue.is_empty() || self.draw_pending {
            return;
        }
        match action {
            Action::Read {
                stage: Stage::Verify,
                status,
                ..
            } => {
                // The king can land between a read and a lamp write. Ask
                // the ROM to redisplay the current step, even mid-rook.
                if matches!(status, Status::Stale | Status::Invalid | Status::Missing) {
                    self.display(Action::Restore);
                }
            }
            Action::Read { .. } if now.saturating_sub(sent) >= READ_LIMIT => (),
            Action::Announce(king, _)
            | Action::Read {
                king,
                status: Status::Idle,
                ..
            } => {
                self.castle_watch = Some(Watch {
                    king,
                    due: now + Duration::from_millis(160),
                });
            }
            // A quick lift and drop should leave the ROM's rook lamps alone.
            Action::Read {
                king,
                stage: Stage::Waiting,
                status: Status::Held,
            } => {
                self.read_castle(king, Stage::Confirm);
            }
            Action::Read {
                king,
                stage: Stage::Confirm,
                status: Status::Held,
            } => {
                self.display(Action::Destination(
                    king,
                    self.orientation.lamps(king, Display::Destination),
                ));
            }
            Action::Destination(king, _) => self.read_castle(king, Stage::Verify),
            Action::Read { .. } | Action::Restore => (),
        }
    }

    pub(super) fn recover_castle_display(&mut self) {
        if let Some(Command::Guide(Guidance::Castle(action))) = self.awaiting()
            && action.needs_restore()
            && self.queue.is_empty()
        {
            self.display(Action::Restore);
        }
    }

    pub(super) fn cancel_castle_display(&mut self) {
        self.castle_watch = None;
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

enum Display {
    Both,
    Destination,
}

impl Orientation {
    fn status(self, king: King, stage: &Stage, line: &str) -> Status {
        let Some(body) = line.trim().strip_prefix("$1A011B0001") else {
            return Status::Invalid;
        };
        if body.len() != 42 || !body.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Status::Invalid;
        }
        // Fields 1–7 include the side, piece and logical square, even
        // when PLAY has rotated the physical board.
        let (Some(state), Some(lamps)) = (body.get(..14), body.get(14..32)) else {
            return Status::Invalid;
        };
        match (king.black, state) {
            (false, "0880000640FF00") | (true, "0880808647FF00") => Status::Held,
            _ if *stage == Stage::Verify
                && self
                    .lamps(king, Display::Destination)
                    .strip_prefix(LAMP_WRITE)
                    .is_some_and(|fields| fields.trim_end() == lamps) =>
            {
                Status::Stale
            }
            (false, "08000000FFFF00") | (true, "08008000FFFF00") => Status::Idle,
            _ => Status::Other,
        }
    }

    fn lamps(self, King { black, file }: King, display: Display) -> String {
        let reversed = matches!(self, Self::Reversed);
        let physical = |file: u8| if reversed { 7 - file } else { file };
        let to = physical(file);
        let from = match display {
            Display::Both => physical(4),
            Display::Destination => to,
        };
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
            "{LAMP_WRITE}{left:02X}{rows:02X}{right:02X}{side:02X}0420{toggle_left:02X}00{toggle_right:02X}\r"
        )
    }
}
