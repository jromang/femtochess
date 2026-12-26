//! Applied Concepts' Boris (1978) and Boris Diplomat (1979), on a Fairchild F8, played by their
//! keys alone. The hardware follows MAME's drivers (`src/mame/appliedconcepts/boris.cpp` and
//! `borisdpl.cpp`, BSD-3-Clause, copyright Sandro Ronco, hap, thanks to Sean Riddle):
//!
//! - Boris: a 3850 CPU at 2 MHz and a 3853 memory interface (its timer interrupts), the 3 KB of
//!   ROM at 0, 256 bytes of RAM at `$0C00`; port 0 selects a digit or a row of keys (a 4028
//!   decoder, inverted) and reads the keys, port 1 drives the segments of an 8-digit
//!   16-segment display, whose other eight segments a 4042 latches from port 1;
//! - Boris Diplomat: a 3870 microcontroller at 1.5 MHz (its 2 KB of ROM, its timer), 256 bytes
//!   of RAM behind its ports A (data) and B (address); port 0 selects a digit or a row of keys,
//!   port 1 drives the segments of an 8-digit 7-segment display.
//!
//! A move is typed as its squares (the keys A.1 to H.8, a letter then a digit, twice), then
//! Enter; the machine shows its own on the display: the piece's square, a sign of its side, the
//! square it goes to (Ronco's interfaces). Boris promotes to a queen.
//!
//! The ROMs are the user's own (`engines/retro/boris.zip`… on the card), never in this
//! repository.

use std::sync::Arc;

use shakmaty::{Role, Square};

use crate::cpu::f8::{self, Chip, Timer};
use crate::cpu::run::fairchild::{Board, Core};
use crate::devices::leds::{Duty, LedMatrix};
use crate::devices::seg7;
pub use crate::follow::Halt;
use crate::opponent::Program;
use crate::rom::VerifiedSet;

models! {
    /// The machines of this family, by their MAME set.
    pub enum Model {
        /// Boris, revision 01 ("Boris awaits your move").
        Boris = "boris",
        /// Boris, revision 00 ("Boris plays black").
        BorisRev00 = "borisa",
        Diplomat = "borisdpl",
    }
}

impl Model {
    /// The CPU clock, in Hz.
    pub(crate) fn clock(self) -> u64 {
        match self {
            Model::Boris | Model::BorisRev00 => 2_000_000,
            Model::Diplomat => 1_500_000,
        }
    }

    /// The program memory (4 KB, the Diplomat's 2 KB twice), from the set's ROMs
    /// (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x1000]> {
        match self {
            Model::Diplomat => crate::image::placed(&[(0, set), (0x800, set)]),
            _ => crate::image::placed(&[(0, set)]),
        }
    }
}

/// The keys. Each number key is also a file (1 = A … 8 = H); some name pieces too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A, 1, Pawn.
    A1,
    /// B, 2, Knight.
    B2,
    /// C, 3, Bishop.
    C3,
    /// D, 4, Rook.
    D4,
    /// E, 5, Queen.
    E5,
    /// F, 6, King.
    F6,
    G7,
    H8,
    /// Set (the level), 9.
    Set9,
    Zero,
    /// Clear Entry.
    Ce,
    Time,
    Rank,
    /// `-`: an empty square, when a position is set up.
    Minus,
    /// Black/White: the side the machine plays.
    BlackWhite,
    Enter,
}

impl Key {
    /// The key of a digit (0 to 9).
    pub fn digit(n: u8) -> Key {
        [
            Key::Zero,
            Key::A1,
            Key::B2,
            Key::C3,
            Key::D4,
            Key::E5,
            Key::F6,
            Key::G7,
            Key::H8,
            Key::Set9,
        ][usize::from(n.min(9))]
    }

    /// The key of a file or a rank (0 to 7).
    fn coordinate(n: u32) -> Key {
        Key::digit((n & 7) as u8 + 1)
    }

    /// Its row of the key matrix (MAME's `IN.0` to `IN.3`) and its bit there.
    fn row_bit(self, model: Model) -> (usize, u8) {
        // Boris's rows; the Diplomat's are the same keys, its rows in another order.
        let (row, bit) = match self {
            Key::G7 => (0, 0x01),
            Key::H8 => (0, 0x02),
            Key::Set9 => (0, 0x04),
            Key::Ce => (0, 0x08),
            Key::D4 => (1, 0x01),
            Key::E5 => (1, 0x02),
            Key::F6 => (1, 0x04),
            Key::Time => (1, 0x08),
            Key::A1 => (2, 0x01),
            Key::B2 => (2, 0x02),
            Key::C3 => (2, 0x04),
            Key::Rank => (2, 0x08),
            Key::Zero => (3, 0x01),
            Key::Minus => (3, 0x02),
            Key::BlackWhite => (3, 0x04),
            Key::Enter => (3, 0x08),
        };
        match model {
            Model::Diplomat => ([3, 2, 1, 0][row], bit),
            _ => (row, bit),
        }
    }
}

/// Everything the CPU sees: memory, the ports, the timer.
#[derive(Clone)]
struct Io {
    diplomat: bool,
    rom: Arc<[u8; 0x1000]>,
    ram: [u8; 0x100],
    /// The Diplomat's RAM address (its port B).
    ram_address: u8,
    /// Port 0: the digit and key row selected, the 4042's clock (Boris).
    select: u8,
    /// Port 1: the segments (inverted on Boris).
    segments: u8,
    /// Boris's 4042: the upper eight segments.
    latch: u8,
    keys: [u8; 4],
    timer: Timer,
    /// The segments' on-times: the low eight, the high eight (Boris).
    low: LedMatrix<128>,
    high: LedMatrix<128>,
    now: u64,
}

impl Io {
    fn new(model: Model, rom: Arc<[u8; 0x1000]>) -> Io {
        let diplomat = model == Model::Diplomat;
        Io {
            diplomat,
            rom,
            ram: [0; 0x100],
            ram_address: 0,
            select: 0,
            segments: 0,
            latch: 0,
            keys: [0; 4],
            timer: Timer::new(if diplomat {
                Chip::F38T56 { vector: 0x5020 }
            } else {
                Chip::F3853
            }),
            low: LedMatrix::new(8),
            high: LedMatrix::new(8),
            now: 0,
        }
    }

    /// The digit lit and its segments (MAME's `update_display`).
    fn update_display(&mut self) {
        if self.diplomat {
            let select = 1u16 << (self.select & 7);
            self.low
                .drive(self.now, u32::from(select), u32::from(self.segments));
            return;
        }
        if self.select & 8 != 0 {
            // bitswap<8>(io1, 4,2,0,6,5,1,3,7)
            let d = self.segments;
            let bit = |n: u8| (d >> n) & 1;
            self.latch = bit(4) << 7
                | bit(2) << 6
                | bit(0) << 5
                | bit(6) << 4
                | bit(5) << 3
                | bit(1) << 2
                | bit(3) << 1
                | bit(7);
        }
        let select = 1u16 << (!self.select & 7);
        self.low
            .drive(self.now, u32::from(select), u32::from(!self.segments));
        self.high
            .drive(self.now, u32::from(select), u32::from(!self.latch));
    }
}

impl f8::Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        let address = address & 0x0fff;
        if !self.diplomat && address >= 0x0c00 {
            return self.ram[usize::from(address & 0xff)];
        }
        self.rom[usize::from(address)]
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        if !self.diplomat && address & 0x0fff >= 0x0c00 {
            self.ram[usize::from(address & 0xff)] = value;
        }
    }

    fn port_read(&mut self, port: u8) -> u8 {
        match port {
            0 if self.diplomat => {
                let mut data = self.select;
                if self.select & 7 < 4 {
                    data |= self.keys[usize::from(self.select & 3)] << 4;
                }
                data
            }
            0 => {
                let mut data = self.select;
                let row = !self.select & 7;
                if row >= 4 {
                    data |= self.keys[usize::from(row & 3)] << 4;
                }
                data
            }
            4 if self.diplomat => self.ram[usize::from(self.ram_address)],
            5 if self.diplomat => self.ram_address,
            6 | 7 if self.diplomat => self.timer.read(port),
            0x0c..=0x0f if !self.diplomat => self.timer.read(port),
            _ => 0,
        }
    }

    fn port_write(&mut self, port: u8, value: u8) {
        match port {
            0 => {
                self.select = value;
                self.update_display();
            }
            1 => {
                self.segments = if self.diplomat { !value & 0x7f } else { value };
                self.update_display();
            }
            4 if self.diplomat => self.ram[usize::from(self.ram_address)] = value,
            5 if self.diplomat => self.ram_address = value,
            6 | 7 if self.diplomat => self.timer.write(port, value),
            0x0c..=0x0f if !self.diplomat => self.timer.write(port, value),
            _ => {}
        }
    }

    #[inline]
    fn interrupt(&mut self) -> Option<u16> {
        self.timer.acknowledge()
    }
}

impl Board for Io {
    #[inline]
    fn timer(&mut self) -> &mut Timer {
        &mut self.timer
    }

    fn set_now(&mut self, now: u64) {
        self.now = now;
    }
}

/// A Boris, its time counted in its own clock cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
}

debug_by_time!(Machine);

impl Machine {
    /// The machine switched on, from its set's ROMs (`rom::load_set`).
    pub fn new(model: Model, set: &VerifiedSet) -> Machine {
        Machine {
            model,
            core: Core::new(Io::new(model, model.image(set.bytes())), model.clock()),
        }
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (row, bit) = key.row_bit(self.model);
        self.core.board.keys[row & 3] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board.keys[row & 3] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Presses Reset (on Boris a switch, on and off again) for two thirds of `seconds`, then
    /// lets it go.
    pub(crate) fn reset(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.hold_reset(true);
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.hold_reset(false);
        self.run(seconds / 3.0, stop)
    }

    /// The segments since the last look.
    fn leds(&mut self) -> (Duty<128>, Duty<128>) {
        let now = self.core.cycles();
        let board = &mut self.core.board;
        (board.low.look(now), board.high.look(now))
    }

    /// The display since the last look, digit 0 to 7 (MAME's `digit0` to `digit7`): Boris's
    /// 16 segments, the Diplomat's 7 and its dot.
    pub fn display(&mut self) -> [u16; 8] {
        let (low, high) = self.leds();
        let low = low.brightest::<8>();
        let high = high.brightest::<8>();
        std::array::from_fn(|n| u16::from(high[n]) << 8 | u16::from(low[n]))
    }

    /// The Diplomat waits for a key (its RAM address register at 0x0F, as Ronco's interface
    /// reads it).
    fn waiting(&self) -> bool {
        self.core.board.ram_address == 0x0f
    }
}

// ---- The machine as an engine ----

use shakmaty::{Chess, Color, File, Move, Position, Rank};

use crate::follow::{Clocked, FollowError, Hands, Shown, move_from_to, target};
use crate::player::keypad::{self, Keypad};

/// How long a finger stays on a key (Ronco's interfaces), seconds of the machine's time.
const FINGER: f64 = 0.5;
/// Boris's 16-segment files A to H and ranks 1 to 8 (Ronco's interface).
const BORIS_FILES: [u16; 8] = [
    0x03cf, 0x0e3f, 0x00f3, 0x0c3f, 0x01f3, 0x01c3, 0x02fb, 0x03cc,
];
const BORIS_RANKS: [u16; 8] = [
    0x0c31, 0x0377, 0x023f, 0x038c, 0x03bb, 0x03fb, 0x4803, 0x03ff,
];

/// The square a letter and a digit of Boris's display show.
fn boris_square(file: u16, rank: u16) -> Option<Square> {
    let f = BORIS_FILES.iter().position(|&d| d == file)?;
    let r = BORIS_RANKS.iter().position(|&d| d == rank)?;
    Some(Square::from_coords(
        File::new(f as u32),
        Rank::new(r as u32),
    ))
}

/// A level as Randy's tables give it: up to six digits, hours, minutes and seconds a move
/// (`000005`, `100` for a minute).
fn level_digits(level: &str) -> Option<String> {
    let level = level.trim();
    (!level.is_empty() && level.len() <= 6 && level.bytes().all(|b| b.is_ascii_digit()))
        .then(|| format!("{level:0>6}"))
}

impl Machine {
    /// Sets the time a move, `HHMMSS` (Ronco's interface): Set, CE, the six digits, Enter.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(digits) = level_digits(level) else {
            return Ok(());
        };
        self.press(Key::Set9, FINGER, stop)?;
        self.run(FINGER, stop)?;
        self.press(Key::Ce, FINGER, stop)?;
        self.run(FINGER, stop)?;
        for d in digits.bytes() {
            self.press(Key::digit(d - b'0'), FINGER, stop)?;
        }
        self.press(Key::Enter, FINGER, stop)?;
        self.run(FINGER, stop)
    }

    /// Types a square: its file's key, its rank's.
    fn type_square(&mut self, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::coordinate(u32::from(square.file())), FINGER, stop)?;
        self.press(Key::coordinate(u32::from(square.rank())), FINGER, stop)
    }
}

impl Keypad for Machine {
    /// Short: while it thinks, the machine shows its best move so far, flashing.
    fn look_time(&self) -> f64 {
        0.05
    }

    /// The piece's square in the first two digits, the side that moves in the third (a mark at
    /// its bottom for Black, at its top for White), the square it goes to in the fourth and
    /// fifth (Ronco's interfaces).
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let d = self.display();
        let white = position.turn() == Color::White;
        let (from, to) = match self.model {
            Model::Diplomat => {
                let d = d.map(|s| s as u8);
                if !self.waiting() || d[2] != if white { 0x08 } else { 0x01 } {
                    return None;
                }
                (seg7::square(d[0], d[1])?, seg7::square(d[3], d[4])?)
            }
            _ => {
                if d[5] != if white { 0x30 } else { 0x03 } {
                    return None;
                }
                (boris_square(d[7], d[6])?, boris_square(d[4], d[3])?)
            }
        };
        move_from_to(position, from, to, None)
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.run(seconds, stop)
    }

    fn seconds(&self) -> f64 {
        self.core.seconds()
    }
}

impl Hands for Machine {
    /// The move's squares (a castling's king's), then Enter. Boris knows no underpromotion.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Refused);
        }
        let Some(from) = m.from() else {
            return Ok(());
        };
        self.type_square(from, stop)?;
        self.type_square(target(position, m), stop)?;
        self.press(Key::Enter, FINGER, stop)?;
        self.run(FINGER / 2.0, stop)
    }

    /// Black/White, Enter: the machine plays White.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::BlackWhite, FINGER, stop)?;
        self.press(Key::Enter, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        keypad::answer(self, position, longest, stop)
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = String;

    /// `Level`: the time a move, `HHMMSS`.
    fn level(&self, text: &str) -> Option<String> {
        level_digits(text)
    }

    fn first_level(&self) -> String {
        "000005".to_owned()
    }

    /// The machine switched on and set to `level` (Ronco's interfaces): Boris given ten seconds to
    /// greet, the Diplomat reset.
    fn begin(&mut self, level: String, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match self.model {
            Model::Diplomat => {
                self.run(0.5, stop)?;
                self.reset(FINGER, stop)?;
                self.run(1.0, stop)?;
            }
            _ => self.run(10.0, stop)?,
        }
        self.set_level(&level, stop)?;
        Ok(())
    }
}
