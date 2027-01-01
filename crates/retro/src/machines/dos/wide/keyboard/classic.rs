//! DOS games with a separate side choice or a command to play the first move.
use super::super::signed_piece;
use super::{
    Chess, Color, HZ, Halt, Model, Piece, Position, Square, Wide, numbered_piece, philidor, reach,
};

#[derive(Clone, Copy)]
pub(in super::super::super) enum Game {
    Bluebush,
    Cyrus,
    KnightStalker,
    Advantage,
    Patzer,
    Spoc,
    Mirage,
    Gandalf,
    Diep,
    Virtua,
}

pub(in super::super::super) fn driver(model: Model) -> Result<Game, Halt> {
    profile(model).ok_or(Halt::Refused)
}

pub(in super::super::super) fn profile(model: Model) -> Option<Game> {
    Some(match model {
        Model::Bluebush => Game::Bluebush,
        Model::Cyrus => Game::Cyrus,
        Model::KnightStalker => Game::KnightStalker,
        Model::Advantage => Game::Advantage,
        Model::Patzer => Game::Patzer,
        Model::Spoc => Game::Spoc,
        Model::Mirage => Game::Mirage,
        Model::Gandalf => Game::Gandalf,
        Model::Diep => Game::Diep,
        Model::Virtua => Game::Virtua,
        _ => return None,
    })
}

const SPOC_QUESTION: u32 = 0xd6b5;

// Mirage inspects keys from its timer handler with BIOS AH=01, then
// empties the BIOS ring directly. Retire each key after that inspection.
fn mirage_keys(pc: &mut Wide, keys: &[u8], stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    for &byte in keys {
        pc.text(&[byte]);
        reach(pc, 0x5294, stop)?;
        pc.cancel_key(0, byte);
    }
    Ok(())
}

impl Game {
    pub(super) fn poll(self) -> u32 {
        match self {
            Self::Bluebush => 0x33bf,
            Self::Cyrus => 0xf05,
            Self::KnightStalker => 0x27309,
            Self::Advantage => 0x265a2,
            Self::Patzer => 0x3b371,
            Self::Spoc => 0xdaf5,
            Self::Mirage => 0x162f,
            Self::Gandalf => 0x2394e,
            Self::Diep => 0x90a4,
            // Adjudicate the committed position before the result dialogue.
            Self::Virtua => 0x3a54b,
        }
    }

    pub(super) fn start(self, pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match self {
            Self::Virtua => reach(pc, 0x34187, stop)?,
            Self::Bluebush => {
                pc.text(b"\r");
                reach(pc, self.poll(), stop)?;
                reach(pc, self.poll(), stop)?;
            }
            Self::Spoc => {
                reach(pc, SPOC_QUESTION, stop)?;
                // Level one, no printer, colour display, new game.
                for (scan, key) in [(2, b'1'), (0x31, b'n'), (0x15, b'y'), (0x31, b'n')] {
                    pc.key(scan, key, stop)?;
                    reach(pc, SPOC_QUESTION, stop)?;
                }
            }
            Self::KnightStalker => {
                // The opening panel consumes the first click.
                pc.run(2 * HZ, None, stop)?;
                pc.pointer(196, 220, true);
                pc.run(HZ / 10, None, stop)?;
                pc.pointer(196, 220, false);
                pc.run(2 * HZ / 5, None, stop)?;
            }
            Self::Advantage => {
                // Skip the timed splash. The optional key and the mandatory
                // acknowledgement after loading the book share the DOS read.
                pc.key(0x39, 32, stop)?;
                if !pc.run(20 * HZ, Some(0x27350), stop)? {
                    return Err(Halt::Refused);
                }
                pc.run(HZ / 5, None, stop)?;
                if !pc.run(40 * HZ, Some(0x27350), stop)? {
                    return Err(Halt::Refused);
                }
                pc.key(0x39, 32, stop)?;
                reach(pc, self.poll(), stop)?;
                // F1 > time per move > two seconds.
                pc.key(0x3b, 0, stop)?;
                pc.run(HZ, None, stop)?;
                super::super::slow_keys(pc, "11", Model::Advantage, stop)?;
                pc.run(HZ, None, stop)?;
            }
            Self::Cyrus => {
                pc.run(2 * HZ, None, stop)?;
            }
            Self::Mirage => {
                reach(pc, 0x1132, stop)?;
                pc.text(b"\r");
                if !pc.run(30 * HZ, Some(0x13e5), stop)? {
                    return Err(Halt::Refused);
                }
            }
            Self::Diep => {
                reach(pc, self.poll(), stop)?;
                pc.text(b"\r");
                super::prompt(pc, self.poll(), 0xfc4, stop)?;
                // Options > Permanent Brain. With pondering enabled the
                // search polls the mouse too infrequently to see clicks.
                pc.key(1, 27, stop)?;
                for _ in 0..4 {
                    pc.key(0x4d, 0, stop)?;
                }
                pc.text(b"\r");
                pc.key(0x50, 0, stop)?;
                pc.text(b"\r");
                super::prompt(pc, self.poll(), 0xfc4, stop)?;
            }
            Self::Gandalf => {
                reach(pc, self.poll(), stop)?;
                super::prompt(pc, self.poll(), 0xfce0, stop)?;
            }
            Self::Patzer => {
                if !pc.run(30 * HZ, Some(self.poll()), stop)? {
                    return Err(Halt::Refused);
                }
                pc.text(b"Z\r2\r");
                pc.run(HZ, None, stop)?;
            }
        }
        Ok(())
    }

    fn bluebush_side(self, pc: &mut Wide, side: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        pc.text(&[side]);
        reach(pc, self.poll(), stop)?;
        pc.text(b"1");
        Ok(())
    }

    pub(in super::super::super) fn white(
        self,
        pc: &mut Wide,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        match self {
            Self::Bluebush => self.bluebush_side(pc, b'B', stop)?,
            Self::Cyrus => pc.text(b"m"),
            Self::KnightStalker => pc.key(0x39, 32, stop)?,
            Self::Advantage => pc.key(0x3c, 0, stop)?,
            Self::Patzer => pc.text(b"G\r"),
            Self::Spoc => pc.key(0x31, b'n', stop)?,
            Self::Mirage => mirage_keys(pc, b"n0", stop)?,
            Self::Gandalf => pc.key(0x32, 0, stop)?,
            Self::Diep => pc.text(b"m"),
            Self::Virtua => pc.virtua_alt(0x11, stop)?,
        }
        Ok(())
    }

    pub(in super::super::super) fn play(
        self,
        pc: &mut Wide,
        position: &Chess,
        from: Square,
        to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let keys = format!("{from}{to}");
        match self {
            Self::Bluebush | Self::Spoc => {
                let side = position.turn();
                if side == Color::White && position.fullmoves().get() == 1 {
                    match self {
                        Self::Bluebush => {
                            self.bluebush_side(pc, b'W', stop)?;
                            reach(pc, self.poll(), stop)?;
                        }
                        _ => {
                            pc.key(0x15, b'y', stop)?;
                            pc.run(HZ, None, stop)?;
                        }
                    }
                }
                for sq in [from, to] {
                    self.select(pc, side, sq, stop)?;
                    if sq == from {
                        self.step(pc, stop)?;
                    }
                }
            }
            Self::KnightStalker | Self::Virtua => pc.text(keys.as_bytes()),
            Self::Patzer => pc.text(format!("{keys}\r").as_bytes()),
            Self::Mirage => {
                if position.turn().is_white() && position.fullmoves().get() == 1 {
                    mirage_keys(pc, b"y0", stop)?;
                    reach(pc, self.poll(), stop)?;
                }
                mirage_keys(pc, format!("{from}-{to}\r").as_bytes(), stop)?;
            }
            Self::Gandalf | Self::Diep => {
                let (left, bottom, pitch) = if matches!(self, Self::Gandalf) {
                    (45, 395, 50)
                } else {
                    (48, 404, 45)
                };
                for _ in 0..3 {
                    for sq in [from, to] {
                        let x = left + pitch * u16::from(u8::from(sq.file()));
                        let y = bottom - pitch * u16::from(u8::from(sq.rank()));
                        pc.pointer(x, y, false);
                        pc.run(HZ / 8, None, stop)?;
                        super::super::input::timed_click(pc, x, y, HZ / 4, stop)?;
                    }
                    pc.run(HZ, None, stop)?;
                    if !matches!(self, Self::Gandalf)
                        || self.piece(pc, from, !position.turn()) != position.board().piece_at(from)
                    {
                        break;
                    }
                }
            }
            Self::Advantage => {
                super::super::slow_keys(pc, &keys, Model::Advantage, stop)?;
                if position.is_check() {
                    pc.run(8 * HZ, None, stop)?;
                    if self.piece(pc, from, !position.turn()) == position.board().piece_at(from) {
                        pc.key(0x1c, 13, stop)?;
                        pc.run(HZ, None, stop)?;
                        super::super::slow_keys(pc, &keys, Model::Advantage, stop)?;
                    }
                }
            }
            Self::Cyrus => {
                // The DOS input loop flushes pending keys between coordinates.
                for byte in keys.bytes() {
                    pc.text(&[byte]);
                    pc.run(HZ / 5, None, stop)?;
                }
                pc.text(b"\r");
            }
        }
        Ok(())
    }

    fn step(self, pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if matches!(self, Self::Bluebush) {
            reach(pc, self.poll(), stop)
        } else {
            pc.run(HZ / 6, None, stop).map(|_| ())
        }
    }

    // Both cursors wrap at the edges. SPOC numbers squares from one and
    // reverses the files when the human plays Black.
    fn select(
        self,
        pc: &mut Wide,
        side: Color,
        sq: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        pc.run(0, None, stop)?;
        let spoc = matches!(self, Self::Spoc);
        let sq = if spoc && side.is_black() {
            sq.flip_horizontal()
        } else {
            sq
        };
        let (base, stride, bias) = if spoc {
            (0x31de6, 8, 1)
        } else {
            (0x115eb, 10, 21)
        };
        for _ in 0..=16 {
            let cursor = pc
                .ram()
                .get(base)
                .and_then(|n| n.checked_sub(bias))
                .ok_or(Halt::Refused)?;
            let file = cursor % stride;
            let rank = cursor / stride;
            let down = u8::from(sq.rank()) < rank;
            let scan = if file != u8::from(sq.file()) {
                if u8::from(sq.file()) < file {
                    0x4b
                } else {
                    0x4d
                }
            } else if rank != u8::from(sq.rank()) {
                if down ^ (spoc && side.is_black()) {
                    0x50
                } else {
                    0x48
                }
            } else if spoc && pc.ram().get(0x31de8) == Some(&1) {
                // The last move is still highlighted. Enter dismisses it.
                0x1c
            } else {
                return pc.key(0x1c, 13, stop);
            };
            pc.key(scan, if scan == 0x1c { 13 } else { 0 }, stop)?;
            self.step(pc, stop)?;
        }
        Err(Halt::Refused)
    }

    pub(super) fn busy(self, pc: &Wide) -> bool {
        pc.input_pending()
            || match self {
                Self::Cyrus => pc.stack_pointer() != 0x5f0,
                Self::Mirage => pc.ram().get(0x1b993) != Some(&1),
                Self::Diep => pc.stack_pointer() != 0xfc4,
                Self::Virtua => false,
                Self::Gandalf => pc.stack_pointer() != 0xfce0,
                Self::Patzer => pc.stack_pointer() != 0xaa10,
                Self::KnightStalker | Self::Advantage | Self::Bluebush | Self::Spoc => false,
            }
    }

    pub(super) fn has_display_copy(self) -> bool {
        matches!(self, Self::Advantage | Self::KnightStalker | Self::Mirage)
    }

    pub(super) fn force(self, pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match self {
            Self::Mirage => mirage_keys(pc, &[0x18], stop),
            Self::Diep => {
                pc.text(b"m");
                Ok(())
            }
            Self::Gandalf | Self::KnightStalker => pc.key(0x39, 32, stop),
            _ => Ok(()),
        }
    }

    pub(super) fn piece(self, pc: &Wide, sq: Square, engine: Color) -> Option<Piece> {
        let i = usize::from(sq);
        match self {
            Self::Bluebush => {
                let code = *pc
                    .ram()
                    .get(0x1172f + 10 * usize::from(sq.rank()) + usize::from(sq.file()))?;
                numbered_piece(code & 7, code >> 7)
            }
            Self::Cyrus => philidor::board_piece(pc, sq, 0x14fe2),
            Self::Mirage => signed_piece((*pc.ram().get(0x1b46a + 2 * i)? as i8) / 2),
            Self::Virtua => {
                let i = usize::from(sq.file()) + 10 * usize::from(sq.rank());
                let code = *pc.ram().get(0x1f0af3 + i)?;
                numbered_piece(code & 15, code >> 4)
            }
            Self::Diep => numbered_piece(
                *pc.ram().get(0x3e04e + 2 * i)?,
                *pc.ram().get(0x3e0ce + 2 * i)?,
            ),
            Self::Gandalf => numbered_piece(
                *pc.ram().get(0x5134c + 2 * i)?,
                *pc.ram().get(0x51414 + 2 * i)?,
            ),
            Self::KnightStalker => {
                let i = 8 * usize::from(sq.file()) + usize::from(sq.rank());
                let code = *pc.ram().get(0x3fd16 + i)?;
                let role = match code & 7 {
                    1 => 6,
                    2 => 5,
                    3..=5 => (code & 7) - 1,
                    6 => 1,
                    _ => return None,
                };
                numbered_piece(role, (code >> 3) & 1)
            }
            Self::Advantage => {
                // The engine plays ahead in its search array while the
                // display still holds the committed position.
                let i = 10 * usize::from(sq.file()) + usize::from(sq.rank());
                let code = pc.ram().get(0x1624b8 + 4 * i)?.checked_sub(2)?;
                numbered_piece(1 + code % 6, code / 6)
            }
            Self::Patzer => {
                let code = pc.ram().get(0x1852b0 + i)?.checked_sub(1)?;
                numbered_piece(1 + code % 6, code / 6)
            }
            Self::Spoc => {
                let sq = if engine.is_white() {
                    sq.flip_horizontal()
                } else {
                    sq
                };
                signed_piece(*pc.ram().get(0x33088 + 2 * usize::from(sq))? as i8)
            }
        }
    }
}
