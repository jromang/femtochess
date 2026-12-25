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
use std::time::Duration;

use shakmaty::{Role, Square};

use crate::cpu::f8::{self, Chip, Timer};
use crate::fairchild::{self, Board, Core};
pub use crate::follow::Halt;
use crate::r65c02::{Lamps, Leds};

/// The machines of this family, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// Boris, revision 01 ("Boris awaits your move").
    Boris,
    /// Boris, revision 00 ("Boris plays black").
    BorisRev00,
    Diplomat,
}

impl Model {
    pub const ALL: [Model; 3] = [Model::Boris, Model::BorisRev00, Model::Diplomat];

    /// The MAME set, the name on the card (`boris.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Boris => "boris",
            Model::BorisRev00 => "borisa",
            Model::Diplomat => "borisdpl",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Boris => "Boris 1978",
            Model::BorisRev00 => "Boris rev. 00 1978",
            Model::Diplomat => "Boris Diplomat 1979",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The CPU clock, in Hz.
    pub fn clock(self) -> u64 {
        match self {
            Model::Boris | Model::BorisRev00 => 2_000_000,
            Model::Diplomat => 1_500_000,
        }
    }

    /// The program memory (4 KB, the Diplomat's 2 KB twice), from the set's ROMs
    /// (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x1000]> {
        match self {
            Model::Diplomat => fairchild::image(&[(0, set), (0x800, set)]),
            _ => fairchild::image(&[(0, set)]),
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
    low: Lamps,
    high: Lamps,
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
            low: Lamps::default(),
            high: Lamps::default(),
            now: 0,
        }
    }

    /// The digit lit and its segments (MAME's `update_display`).
    fn update_display(&mut self) {
        if self.diplomat {
            let select = 1u16 << (self.select & 7);
            self.low.drive(self.now, select, self.segments);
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
        self.low.drive(self.now, select, !self.segments);
        self.high.drive(self.now, select, !self.latch);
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
    looked: u64,
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("model", &self.model)
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

impl Machine {
    /// The machine switched on, from its set's ROMs (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        Machine {
            model,
            core: Core::new(Io::new(model, model.image(set)), model.clock()),
            looked: 0,
        }
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.core.seconds()
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.run(seconds, stop)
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
    pub fn reset(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.hold_reset(true);
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.hold_reset(false);
        self.run(seconds / 3.0, stop)
    }

    /// The segments since the last look.
    fn leds(&mut self) -> (Leds, Leds) {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        let board = &mut self.core.board;
        (board.low.take(since, now), board.high.take(since, now))
    }

    /// The display since the last look, digit 0 to 7 (MAME's `digit0` to `digit7`): Boris's
    /// 16 segments, the Diplomat's 7 and its dot.
    pub fn display(&mut self) -> [u16; 8] {
        let (low, high) = self.leds();
        let low = fairchild::lit(&low, 8);
        let high = fairchild::lit(&high, 8);
        std::array::from_fn(|n| u16::from(high[n]) << 8 | u16::from(low[n]))
    }

    /// The Diplomat waits for a key (its RAM address register at 0x0F, as Ronco's interface
    /// reads it).
    fn waiting(&self) -> bool {
        self.core.board.ram_address == 0x0f
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Color, File, Move, Position, Rank};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to, target};
use crate::keypad::{self, Keypad};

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
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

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
                (
                    keypad::square_shown(d[0], d[1])?,
                    keypad::square_shown(d[3], d[4])?,
                )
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
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }
}

impl Hands for Machine {
    /// The move's squares (a castling's king's), then Enter. Boris knows no underpromotion.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Crashed);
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
    ) -> Option<Shown> {
        keypad::answer(self, position, longest, stop)
    }
}

/// The machine switched on and set to `level` (Ronco's interfaces): Boris given ten seconds to
/// greet, the Diplomat reset.
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    match m.model {
        Model::Diplomat => {
            m.run(0.5, stop)?;
            m.reset(FINGER, stop)?;
            m.run(1.0, stop)?;
        }
        _ => m.run(10.0, stop)?,
    }
    m.set_level(level, stop)?;
    Ok(m)
}

/// Boris playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Boris {
    model: Model,
    fresh: Machine,
    /// The time a move, `HHMMSS`.
    level: String,
    follower: Follower<Machine>,
}

impl Boris {
    /// The machine from its set's ROMs (`rom::load_set`), at `level`: the time a move, up to
    /// six digits `HHMMSS` (`000005`, five seconds, if it is not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> Boris {
        Boris {
            model,
            fresh: Machine::new(model, set),
            level: level_digits(level).unwrap_or_else(|| "000005".to_string()),
            follower: Follower::default(),
        }
    }

    /// The machine's move in `position` after the game `history`, or `None` if it cannot follow
    /// the game or was stopped.
    pub fn find(
        &mut self,
        position: &Chess,
        history: &[Chess],
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        self.find_within(position, history, crate::follow::LONGEST, stop)
    }

    /// [`Self::find`], the machine given up if it shows no move within `longest` seconds of its
    /// time.
    pub fn find_within(
        &mut self,
        position: &Chess,
        history: &[Chess],
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        let (fresh, level) = (&self.fresh, self.level.as_str());
        self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )
    }
}

impl Engine for Boris {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: the time a move, `HHMMSS`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = level_digits(value)
            && level != self.level
        {
            self.level = level;
            self.follower.clear();
        }
    }

    fn new_game(&mut self) {
        self.follower.clear();
    }

    fn idle(&mut self) -> Option<Duration> {
        self.follower.idle()
    }

    fn hurried_by(&mut self, hurry: &femtochess_engines::StopFlag) -> bool {
        self.follower.hurried_by(hurry)
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        let stop = || limits.stop.is_stopped();
        let longest = crate::follow::longest(limits, position);
        let best = self.find_within(position, history, longest, &stop)?;
        Some(SearchResult {
            best,
            ponder: None,
            score: None,
        })
    }
}
