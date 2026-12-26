//! H8 pressure boards. Wiring after hap's MAME newcrest/legend.cpp,
//! saitek/prisma.cpp and saitek/chessac.cpp (BSD-3-Clause, thanks to Berger
//! and Sean Riddle). Key sequences follow Sandro Ronco's interfaces.
//! The Academy is played with speech switched off.
use crate::{
    cpu::h8::{Board, Core, Part},
    devices::board::Buttons,
    devices::leds::Matrix,
    follow::{Clocked, Halt, Hands, Shown},
    opponent::{Program, number_in, square_named},
    player::pressure::{self, PAUSE, PressureBoard},
    rom::VerifiedSet,
};
use Kind::{Academy, Legend, Prisma};
use shakmaty::{Bitboard, Chess, Move, Role, Square};

models! {
    pub(crate) enum Model {
        Prisma = "prisma",
        Academy = "chessac" | "schachak",
        Legend = "slegend" | "kchala",
        /// The Legend's board with an H8/3256.
        Challenge = "kchal" | "regency",
    }
}

/// The three boards.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Legend,
    Prisma,
    Academy,
}

/// A level: the Legend and the Academy number theirs, the Prisma has a square for each.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Level {
    Number(u8),
    Square(Square),
}

#[derive(Clone)]
struct Io {
    model: Kind,
    buttons: Buttons,
    keys: [u8; 3],
    mux: u16,
    rows: u8,
    data: u8,
    leds: Matrix<64>,
    ports: [u8; 8],
    piece: u8,
    lcd: Matrix<4>,
}

fn permute(x: u8, bits: [u8; 8]) -> u8 {
    bits.into_iter().fold(0, |v, b| (v << 1) | (x >> b & 1))
}
impl Board for Io {
    fn read_port(&mut self, now: u64, p: u8) -> u8 {
        self.buttons.advance(now);
        match (self.model, p) {
            (Legend, 2) => {
                if self.ports[4] & 1 == 0 {
                    0xef
                } else {
                    0xff
                }
            }
            (Legend, 6) => {
                if !self.ports[7] & self.keys[1] != 0 {
                    0xbf
                } else {
                    0xff
                }
            }
            (Prisma, 5) => {
                let mut v = 0;
                for i in 0..3 {
                    if self.mux as u8 & self.keys[i] != 0 {
                        v |= 1 << i;
                    }
                }
                !v
            }
            (Legend | Prisma, 7) | (Academy, 4) => {
                let mut v = 0;
                for i in 0..8 {
                    if self.mux & (1 << i) != 0 {
                        v |= self
                            .buttons
                            .file(if self.model == Legend { i ^ 7 } else { i });
                    }
                }
                if self.model == Prisma {
                    return permute(!v, [6, 5, 3, 2, 0, 1, 7, 4]);
                }
                if self.model == Academy {
                    v = v.reverse_bits();
                }
                for i in 0..2 {
                    if self.mux & (256 << i) != 0 {
                        v |= self.keys[i];
                    }
                }
                !v
            }
            _ => 0xff,
        }
    }
    fn write_port(&mut self, now: u64, p: u8, v: u8, _: u8) {
        let Some(slot) = self.ports.get_mut(p as usize) else {
            return;
        };
        let old = std::mem::replace(slot, v);
        match (self.model, p) {
            (Legend, 2) => {
                self.data = !v;
                self.mux = self.mux & 0x300 | u16::from(!v);
            }
            (Legend, 5) => {
                self.rows = !v >> 4 & 3;
                self.mux = self.mux & 0x2ff | (u16::from(!v & 4) << 6);
            }
            (Legend, 6) => {
                self.mux = self.mux & 0x1ff | (u16::from(!v & 64) << 3);
                return;
            }
            (Prisma, 2) => {
                self.data = permute(!v, [7, 6, 5, 4, 0, 3, 1, 2]);
                self.mux = self.data.into();
            }
            (Prisma, 4) => {
                // Only the SED1502's piece cell is needed to read a promotion.
                if !v & old & 4 != 0 && v & 1 == 0 && self.ports[6] & 127 == 0x4c {
                    self.piece = permute(self.ports[3], [3, 4, 5, 6, 7, 0, 1, 2]) >> 1;
                }
                return;
            }
            (Prisma, 5) => self.rows = !v >> 4 & 3,
            (Academy, 1 | 2 | 5..=7) => {
                if p == 6 {
                    self.mux = self.mux & 255 | (u16::from(!v & 0x60) << 3);
                }
                if p == 7 {
                    self.mux = self.mux & 0x300 | u16::from(!v);
                }
                let a = self.ports;
                if a[5] & 1 != 0 {
                    self.piece = a[1];
                }
                // Common 1, segments 14,16,17,19.
                let bits = (self.piece >> 6 & 1)
                    | (a[1] >> 5 & 2)
                    | (a[1] >> 3 & 4)
                    | (self.piece >> 2 & 8);
                let lit = match a[6] >> 2 & 3 {
                    0 => bits,
                    3 => !bits & 15,
                    _ => 0,
                };
                self.lcd.set(now, 1, lit.into());
                if p != 5 && p != 7 {
                    return;
                }
                if a[5] & 16 != 0 {
                    self.rows = !a[7];
                }
                if a[5] & 32 != 0 {
                    self.data = a[7];
                }
            }
            _ => return,
        }
        self.leds.set(now, self.rows.into(), self.data.into());
    }
}
#[derive(Clone)]
pub(crate) struct Machine {
    core: Core<Io>,
    hz: u32,
}
impl Machine {
    pub(crate) fn new(model: Model, set: &VerifiedSet) -> Machine {
        let (model, part, hz) = match model {
            Model::Academy => (Academy, Part::H83214, 16_000_000),
            Model::Prisma => (Prisma, Part::H8325, 10_000_000),
            Model::Challenge => (Legend, Part::H83256, 10_000_000),
            Model::Legend => (Legend, Part::H8325, 10_000_000),
        };
        let io = Io {
            model,
            buttons: Buttons::default(),
            keys: [0; 3],
            mux: 0,
            rows: 0,
            data: 0,
            leds: Matrix::new(8),
            ports: [255; 8],
            piece: 0,
            lcd: Matrix::new(4),
        };
        Machine {
            core: Core::new(part, set.bytes(), hz, io),
            hz,
        }
    }

    fn key(&mut self, row: usize, bit: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // The Legend loses a third of its levels at a quarter of a second, a press falling now
        // and then where it does not look at its keys; from half a second it repeats the key.
        let time = if self.core.board.model == Legend {
            0.3
        } else {
            0.25
        };
        self.core.board.keys[row] = bit;
        self.core.run(time, stop)?;
        self.core.board.keys[row] = 0;
        self.core.run(time, stop)
    }
    /// Presses the key of a piece.
    fn piece(&mut self, r: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let idx = r as usize - 2;
        let (row, bit) = match self.core.board.model {
            Legend => [(0, 1), (1, 64), (0, 64), (0, 2)],
            Prisma => [(1, 4), (0, 8), (2, 8), (2, 4)],
            Academy => [(1, 32), (1, 64), (0, 64), (1, 128)],
        }[idx];
        self.key(row, bit, stop)
    }
    fn lights(&mut self) -> (Bitboard, Option<Role>) {
        let now = self.core.cycles();
        let io = &mut self.core.board;
        let d = io.leds.look(now);
        if io.model == Academy {
            let lcd = io.lcd.look(now);
            let piece = [Role::Queen, Role::Rook, Role::Bishop, Role::Knight]
                .into_iter()
                .enumerate()
                .find(|&(i, _)| lcd.lit(0, i as u32, 0.04))
                .map(|(_, r)| r);
            return (
                (0..64)
                    .filter(|&i| d.lit(7 - i / 8, i % 8, 0.01))
                    .map(Square::new)
                    .collect(),
                piece,
            );
        }
        let piece = if io.model == Prisma {
            match io.piece {
                0x3e => Some(Role::Queen),
                0x3f => Some(Role::Rook),
                0x36 => Some(Role::Bishop),
                0x7c => Some(Role::Knight),
                _ => None,
            }
        } else {
            None
        };
        let mut squares = Bitboard::EMPTY;
        for r in 0..8 {
            if d.lit(0, r, 0.01) {
                for f in 0..8 {
                    if d.lit(1, if io.model == Legend { 7 - f } else { f }, 0.01) {
                        squares.add(Square::new(r * 8 + f));
                    }
                }
            }
        }
        (squares, piece)
    }
}
impl Program for Machine {
    type Model = Model;
    type Level = Level;

    fn level(&self, text: &str) -> Option<Level> {
        match self.core.board.model {
            Legend | Academy => number_in(text, 1..=100).map(Level::Number),
            Prisma => square_named(text).map(Level::Square),
        }
    }
    fn first_level(&self) -> Level {
        match self.core.board.model {
            Legend => Level::Number(6),
            Prisma => Level::Square(Square::A3),
            Academy => Level::Number(63),
        }
    }
    fn begin(&mut self, level: Level, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let set = level != self.first_level();
        match self.core.board.model {
            Legend => {
                self.core.run(2., stop)?;
                if let Level::Number(n) = level
                    && set
                {
                    self.key(0, 8, stop)?;
                    let delta = (i32::from(n) - 6 + 50).rem_euclid(100) - 50;
                    for _ in 0..delta.abs() {
                        self.key(usize::from(delta < 0), 16, stop)?;
                    }
                    self.key(0, 8, stop)?;
                }
            }
            Prisma => {
                self.core.ram_mut().fill(0xff);
                self.core.run(6., stop)?;
                if let Level::Square(s) = level
                    && set
                {
                    self.key(2, 1, stop)?;
                    for _ in 0..s.file() as u8 {
                        self.key(1, 2, stop)?;
                    }
                    let delta = s.rank() as i32 - 2;
                    for _ in 0..delta.abs() {
                        if delta > 0 {
                            self.key(2, 128, stop)?;
                        } else {
                            self.key(0, 2, stop)?;
                        }
                    }
                    self.key(1, 1, stop)?;
                }
            }
            Academy => {
                self.core.run(2., stop)?;
                // Option, forward, cycle Sound to zero, exit.
                for (row, key) in [(1, 1), (0, 16), (0, 1), (0, 1), (0, 1), (0, 1), (0, 2)] {
                    self.key(row, key, stop)?;
                }
                if let Level::Number(n) = level
                    && set
                {
                    self.key(1, 2, stop)?;
                    let delta = (i32::from(n) - 63).rem_euclid(100);
                    let tens = (delta + 4) / 10;
                    for _ in 0..tens {
                        self.key(1, 2, stop)?;
                    }
                    let units = delta - 10 * tens;
                    for _ in 0..units.abs() {
                        self.key(usize::from(units < 0), 16, stop)?;
                    }
                    self.key(0, 1, stop)?;
                }
            }
        }
        Ok(())
    }
}
impl PressureBoard for Machine {
    fn press_square(&mut self, s: Square, t: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // The Legend misses a finger of a quarter of a second now and then, and takes one of
        // nearly half a second for two.
        let hundredths = if self.core.board.model == Legend {
            37
        } else {
            15
        };
        let touch = u64::from(self.hz) * hundredths / 100;
        self.core.board.buttons.press(s, self.core.cycles(), touch);
        self.core.run(t, stop)
    }
    fn press_promotion(&mut self, r: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.core.board.model == Legend && r != Role::Queen {
            self.piece(r, stop)?;
        }
        self.piece(r, stop)
    }
    /// The Legend names the piece on its display, and waits for its key. A copy of the machine
    /// tries the four: once it has the right one it can take the move back, and shows it.
    fn promotion_after(
        &mut self,
        _to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        if self.core.board.model != Legend {
            return Ok(None);
        }
        for role in [Role::Queen, Role::Rook, Role::Knight, Role::Bishop] {
            let mut trial = self.clone();
            trial.own_promotion(Square::A1, role, stop)?;
            trial.lights();
            trial.key(1, 16, stop)?;
            if !trial.lights().0.is_empty() {
                return Ok(Some(role));
            }
        }
        Ok(None)
    }
    fn own_promotion(
        &mut self,
        _to: Square,
        role: Role,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        if self.core.board.model != Legend {
            return Ok(());
        }
        self.core.run(PAUSE, stop)?;
        self.piece(role, stop)?;
        self.core.run(PAUSE, stop)
    }
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let (b, p) = self.lights();
        (b.first(), p)
    }
    fn look_squares(&mut self) -> (Bitboard, Option<Role>) {
        self.lights()
    }
}
impl Clocked for Machine {
    fn run(&mut self, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.run(s, stop)
    }
    fn seconds(&self) -> f64 {
        self.core.seconds()
    }
}
impl Hands for Machine {
    fn play(&mut self, p: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.core.board.model == Prisma
            && let (Some(from), Some(r)) = (m.from(), m.promotion())
        {
            self.press_square(from, 1., stop)?;
            self.press_promotion(r, stop)?;
            return self.press_square(m.to(), 1., stop);
        }
        pressure::play(self, p, m, stop)
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match self.core.board.model {
            Academy => self.key(0, 1, stop),
            Legend => self.key(1, 4, stop),
            Prisma => self.key(2, 2, stop),
        }
    }
    fn answer_within(&mut self, p: &Chess, longest: f64, stop: &dyn Fn() -> bool) -> Option<Shown> {
        pressure::answer(self, p, longest, stop)
    }
}
