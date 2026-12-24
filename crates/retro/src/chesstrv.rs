//! SciSys's Chess Traveler (1980, also Novag's Pocket Chess) and Chess Intercontinental Traveler
//! (1982), on a Fairchild 3870, played by their keys alone. The hardware follows MAME's driver
//! (`src/mame/saitek/chesstrv.cpp`, BSD-3-Clause, copyright Sandro Ronco, hap, thanks to Sean
//! Riddle and Berger):
//!
//! - the 3870 at 2.25 MHz (the Intercontinental at 3 MHz), its 2 KB of ROM; it uses neither its
//!   timer nor interrupts;
//! - 256 bytes of RAM behind port 0 (the address) and port A (the data);
//! - a 4-digit display (LEDs, on the Intercontinental an LCD), its digits selected by port B
//!   (active low), its segments by port 1; 15 keys in a 4 × 4 matrix read back on port B.
//!
//! A move is typed as its squares (a letter, then a digit, twice), then Enter; the machine shows
//! its own on the display (Ronco's interface). The machine's own promotion is a queen.
//!
//! The ROMs are the user's own (`engines/retro/chesstrv.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Role, Square};

use crate::cpu::f8::{self, Chip, Timer};
use crate::fairchild::{self, Board, Core};
pub use crate::follow::Halt;
use crate::r65c02::Lamps;

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Traveler,
    Intercontinental,
}

impl Model {
    pub const ALL: [Model; 2] = [Model::Traveler, Model::Intercontinental];

    /// The MAME set, the name on the card (`chesstrv.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Traveler => "chesstrv",
            Model::Intercontinental => "chesstrvi",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Traveler => "Chess Traveler 1980",
            Model::Intercontinental => "Intercontinental Traveler 1982",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The CPU clock, in Hz.
    pub fn clock(self) -> u64 {
        match self {
            Model::Traveler => 2_250_000,
            Model::Intercontinental => 3_000_000,
        }
    }

    /// The 2 KB of ROM, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x800]> {
        fairchild::image(&[(0, set)])
    }
}

/// The keys. The first eight are the files A to H and the ranks 1 to 8.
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
    /// G, 7, White.
    G7,
    /// H, 8, Black.
    H8,
    /// Level, Clear Square.
    Level,
    /// Find Position.
    Find,
    /// Enter Position.
    Position,
    /// Clear Board, New Game.
    NewGame,
    /// Clear Entry.
    Ce,
    Enter,
    /// Multi Move.
    MultiMove,
}

impl Key {
    const COORDINATES: [Key; 8] = [
        Key::A1,
        Key::B2,
        Key::C3,
        Key::D4,
        Key::E5,
        Key::F6,
        Key::G7,
        Key::H8,
    ];

    /// The key of a file or a rank (0 to 7), of a level (1 to 8).
    pub fn number(n: u8) -> Key {
        Key::COORDINATES[usize::from(n.clamp(1, 8) - 1)]
    }

    /// Its row of the key matrix (MAME's `IN.0` to `IN.3`) and its bit there.
    fn row_bit(self) -> (usize, u8) {
        let index = match self {
            Key::Level => 8,
            Key::Find => 9,
            Key::Position => 10,
            Key::NewGame => 11,
            Key::Ce => 12,
            Key::Enter => 13,
            Key::MultiMove => 14,
            _ => Key::COORDINATES
                .iter()
                .position(|&k| k == self)
                .unwrap_or(0),
        };
        (index / 4, 1 << (index % 4))
    }
}

/// Everything the CPU sees: memory, the ports, the timer.
#[derive(Clone)]
struct Io {
    rom: Arc<[u8; 0x800]>,
    ram: [u8; 0x100],
    ram_address: u8,
    /// Port B: the digits (active low) and the key matrix's lines.
    mux: u8,
    segments: u8,
    keys: [u8; 4],
    timer: Timer,
    lamps: Lamps,
    now: u64,
}

impl Io {
    /// The keys pressed on the lines driven: lines 4 to 7 drive the rows, read back on 0 to 3;
    /// lines 0 to 3 drive the columns, read back on 4 to 7 (MAME's `input_r`).
    fn input(&self) -> u8 {
        let mut data = self.mux;
        for (i, &row) in self.keys.iter().enumerate() {
            if self.mux & (0x10 << i) != 0 {
                data |= row;
            }
            if self.mux & row != 0 {
                data |= 0x10 << i;
            }
        }
        data
    }

    fn update_display(&mut self) {
        let digits = u16::from(!self.mux & 0x0f);
        self.lamps.drive(self.now, digits, self.segments);
    }
}

impl f8::Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        self.rom[usize::from(address & 0x7ff)]
    }

    #[inline]
    fn write(&mut self, _address: u16, _value: u8) {}

    fn port_read(&mut self, port: u8) -> u8 {
        match port {
            0 => self.ram_address,
            4 => self.ram[usize::from(self.ram_address)],
            5 => self.input(),
            6 | 7 => self.timer.read(port),
            _ => 0,
        }
    }

    fn port_write(&mut self, port: u8, value: u8) {
        match port {
            0 => self.ram_address = value,
            1 => {
                self.segments = value.reverse_bits() & 0x7f;
                self.update_display();
            }
            4 => self.ram[usize::from(self.ram_address)] = value,
            5 => {
                self.mux = value;
                self.update_display();
            }
            6 | 7 => self.timer.write(port, value),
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

/// A Chess Traveler, its time counted in its own clock cycles.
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
    /// The machine switched on, from its set's ROM (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let io = Io {
            rom: model.image(set),
            ram: [0; 0x100],
            ram_address: 0,
            mux: 0xff,
            segments: 0,
            keys: [0; 4],
            timer: Timer::new(Chip::F38T56 { vector: 0 }),
            lamps: Lamps::default(),
            now: 0,
        };
        Machine {
            model,
            core: Core::new(io, model.clock()),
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
        let (row, bit) = key.row_bit();
        self.core.board.keys[row & 3] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board.keys[row & 3] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// The display since the last look, left to right: 7-segment patterns (bit 0 segment a …
    /// bit 6 g).
    pub fn display(&mut self) -> [u8; 4] {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        let leds = self.core.board.lamps.take(since, now);
        let lit = fairchild::lit(&leds, 4);
        // MAME's digit3 is the leftmost.
        [lit[3], lit[2], lit[1], lit[0]]
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to, target};
use crate::keypad::{self, Keypad};

/// How long a finger stays on a key (Ronco's interface), seconds of the machine's time.
const FINGER: f64 = 1.0;
const TAP: f64 = 0.5;

impl Machine {
    /// Sets a level, 1 to 8 (Ronco's interface): Level, its number, Enter.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Level, TAP, stop)?;
        self.press(Key::number(level), TAP, stop)?;
        self.press(Key::Enter, TAP, stop)
    }

    /// Types a square: its file's key, its rank's.
    fn type_square(&mut self, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::number(square.file() as u8 + 1), TAP, stop)?;
        self.press(Key::number(square.rank() as u8 + 1), TAP, stop)
    }
}

impl Keypad for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The piece's square in the first two digits, the square it goes to in the last two
    /// (Ronco's interface).
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let d = self.display();
        let from = keypad::square_shown(d[0], d[1])?;
        let to = keypad::square_shown(d[2], d[3])?;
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
    /// The move's squares (a castling's king's), then Enter. The machine is not told an
    /// underpromotion.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Crashed);
        }
        let Some(from) = m.from() else {
            return Ok(());
        };
        self.type_square(from, stop)?;
        self.type_square(target(position, m), stop)?;
        self.press(Key::Enter, FINGER, stop)
    }

    /// Enter: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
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

/// The machine switched on, its game new at `level` (Ronco's interface: CE, then the level).
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(0.5, stop)?;
    m.press(Key::Ce, FINGER, stop)?;
    m.run(1.0, stop)?;
    m.set_level(level, stop)?;
    Ok(m)
}

/// A level, 1 to 8.
fn level_number(level: &str) -> Option<u8> {
    let n: u8 = level.trim().parse().ok()?;
    (1..=8).contains(&n).then_some(n)
}

/// The Chess Traveler playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct ChessTraveler {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl ChessTraveler {
    /// The machine from its set's ROM (`rom::load_set`), at `level`, `1` to `8` (`1` if it is
    /// not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> ChessTraveler {
        ChessTraveler {
            model,
            fresh: Machine::new(model, set),
            level: level_number(level).unwrap_or(1),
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
        let (fresh, level) = (&self.fresh, self.level);
        self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )
    }
}

impl Engine for ChessTraveler {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `1` to `8`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(n) = level_number(value)
            && n != self.level
        {
            self.level = n;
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
