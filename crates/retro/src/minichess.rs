//! SciSys's Mini Chess (1981), a pocket chess computer shaped like a calculator: Mark Taylor's
//! program for Philidor Software (with David Levy), the first chess program on a Hitachi
//! HMCS40, played by its keys alone. The hardware follows MAME's driver
//! (`src/mame/saitek/minichess.cpp`, BSD-3-Clause, copyright hap, thanks to Sean Riddle):
//!
//! - the HD44801 (its mask A34, [`crate::cpu::hmcs40`]) at about 400 kHz;
//! - D9–D12 select one of four key rows (active low), read on D13–D15; D0 and D2 read the Level
//!   and Multi Move switches;
//! - a 4-digit LCD: R2 and R3 give a digit's segments, D5–D8 select the digit, D3 the phase of
//!   the backplane (the segments inverted with it). The program leaves the LCD undriven while
//!   it thinks.
//!
//! A move is typed as its squares (each key a file and a rank: A1 … H8), then Enter; the
//! machine shows its own in the four digits, the piece's square then the square it goes to
//! (Sandro Ronco's interface). The machine's own promotion is read in its RAM, the board at
//! `file × 16 + rank` (Ronco's interface); it is told no underpromotion.
//!
//! The ROM is the user's own (`engines/retro/smchess.zip` on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::cpu::hmcs40::{self, Part, ROM_WORDS};
pub use crate::follow::Halt;
use crate::hmcs::{self, Board, Core};
use crate::r65c02::Lamps;

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    MiniChess,
}

/// The oscillator: about 400 kHz (MAME's approximation; a resistor sets it).
pub const OSCILLATOR: u64 = 400_000;

impl Model {
    pub const ALL: [Model; 1] = [Model::MiniChess];

    /// The MAME set, the name on the card (`smchess.zip`).
    pub fn set(self) -> &'static str {
        "smchess"
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        "Mini Chess 1981"
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The ROM, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u16; ROM_WORDS]> {
        hmcs::image(set)
    }
}

/// The keys. The first eight are the files A to H and the ranks 1 to 8 (and the pieces).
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
    /// Find Position.
    Fp,
    NewGame,
    /// Clear Entry.
    Ce,
    Enter,
}

impl Key {
    /// The key of a file or rank number, 1 to 8.
    pub fn number(n: u8) -> Key {
        [
            Key::A1,
            Key::B2,
            Key::C3,
            Key::D4,
            Key::E5,
            Key::F6,
            Key::G7,
            Key::H8,
        ][usize::from(n.clamp(1, 8) - 1)]
    }

    /// The key's row (MAME's `IN.n`) and bit.
    fn row_bit(self) -> (usize, u8) {
        match self {
            Key::A1 => (0, 0x01),
            Key::B2 => (0, 0x02),
            Key::C3 => (0, 0x04),
            Key::D4 => (1, 0x01),
            Key::E5 => (1, 0x02),
            Key::F6 => (1, 0x04),
            Key::G7 => (2, 0x01),
            Key::H8 => (2, 0x02),
            Key::Fp => (2, 0x04),
            Key::NewGame => (3, 0x01),
            Key::Ce => (3, 0x02),
            Key::Enter => (3, 0x04),
        }
    }
}

/// The switches on D0 and D2: the level (on: level 2) and Multi Move.
const LEVEL_SWITCH: u8 = 0x01;
const MULTI_MOVE_SWITCH: u8 = 0x04;

/// Everything the CPU sees around it: the keys and switches, the LCD.
#[derive(Clone)]
struct Io {
    keys: [u8; 4],
    switches: u8,
    /// The key rows selected (D9–D12, active low).
    mux: u8,
    /// D3 and D5–D8 (D3 in bit 0, D5 in bit 2).
    lcd_select: u8,
    /// R2 (low nibble) and R3.
    lcd_data: u8,
    lamps: Lamps,
    now: u64,
}

impl Io {
    /// The LCD's digits as MAME's `update_lcd` gives them: the segments made visible (inverted
    /// with the backplane), in segment order.
    fn update_lcd(&mut self) {
        let raw = if self.lcd_select & 1 != 0 {
            self.lcd_data ^ 0xff
        } else {
            self.lcd_data
        };
        let bit = |n: u8| (raw >> n) & 1;
        // bitswap<8>(raw, 2,4,6,7,5,1,0,3)
        let segments = bit(2) << 7
            | bit(4) << 6
            | bit(6) << 5
            | bit(7) << 4
            | bit(5) << 3
            | bit(1) << 2
            | bit(0) << 1
            | bit(3);
        self.lamps
            .drive(self.now, u16::from(self.lcd_select >> 2), segments);
    }
}

impl hmcs40::Bus for Io {
    fn write_r(&mut self, port: u8, value: u8) {
        let shift = match port {
            2 => 0,
            3 => 4,
            _ => return,
        };
        self.lcd_data = (self.lcd_data & !(0x0f << shift)) | (value & 0x0f) << shift;
        self.update_lcd();
    }

    fn read_d(&mut self) -> u16 {
        let mut data = u16::from(self.switches & (LEVEL_SWITCH | MULTI_MOVE_SWITCH));
        for (row, keys) in self.keys.iter().enumerate() {
            if self.mux & (1 << row) != 0 {
                data |= u16::from(*keys) << 13;
            }
        }
        !data
    }

    fn write_d(&mut self, value: u16) {
        self.mux = (!value >> 9) as u8 & 0x0f;
        self.lcd_select = (value >> 3) as u8 & 0x3f;
        self.update_lcd();
    }
}

impl Board for Io {
    fn set_now(&mut self, now: u64) {
        self.now = now;
    }
}

/// A Mini Chess, its time counted in its instruction cycles.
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
    /// The machine switched on, from its set's ROM (`rom::load_set`), its switches off.
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let io = Io {
            keys: [0; 4],
            switches: 0,
            mux: 0,
            lcd_select: 0,
            lcd_data: 0,
            lamps: Lamps::default(),
            now: 0,
        };
        Machine {
            model,
            core: Core::new(Part::Cmos, model.image(set), io, OSCILLATOR),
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

    /// Sets the Level switch: on for level 2.
    pub fn set_level_switch(&mut self, on: bool) {
        self.core.board.switches &= !LEVEL_SWITCH;
        if on {
            self.core.board.switches |= LEVEL_SWITCH;
        }
    }

    /// The LCD since the last look, left to right: 7-segment patterns (bit 0 segment a … bit 6
    /// g).
    pub fn display(&mut self) -> [u8; 4] {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        let leds = self.core.board.lamps.take(since, now);
        let lit = crate::fairchild::lit(&leds, 4);
        [lit[0], lit[1], lit[2], lit[3]].map(|d| d & 0x7f)
    }

    /// The piece the machine's board in RAM has on `square`: Ronco's codes, 1 a pawn to 6 a
    /// king, 8 more for Black, 0 none.
    pub fn piece_at(&self, square: Square) -> u8 {
        self.core
            .cpu
            .ram((square.file() as u8) << 4 | square.rank() as u8)
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Role, Square};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to, target};
use crate::keypad::{self, Keypad};

/// How long a finger stays on a key (Ronco's interface), and the pause after Enter.
const FINGER: f64 = 0.6;
const AFTER_ENTER: f64 = 0.4;

impl Machine {
    /// Types a square: its file's key, its rank's.
    fn type_square(&mut self, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::number(square.file() as u8 + 1), FINGER, stop)?;
        self.press(Key::number(square.rank() as u8 + 1), FINGER, stop)
    }
}

impl Keypad for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The piece's square in the first two digits, the square it goes to in the last two; a
    /// promotion's piece from the machine's board.
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let d = self.display();
        let from = keypad::square_shown(d[0], d[1])?;
        let to = keypad::square_shown(d[2], d[3])?;
        let promotion = match self.piece_at(to) & 7 {
            2 => Role::Knight,
            3 => Role::Bishop,
            4 => Role::Rook,
            _ => Role::Queen,
        };
        move_from_to(position, from, to, Some(promotion))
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
        self.press(Key::Enter, FINGER, stop)?;
        self.run(AFTER_ENTER, stop)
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

/// The machine switched on, its level set (the Level switch), New Game pressed (Ronco's
/// interface).
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.set_level_switch(level == 2);
    m.run(1.0, stop)?;
    m.press(Key::NewGame, 1.0, stop)?;
    m.run(0.5, stop)?;
    Ok(m)
}

/// A level, 1 or 2.
fn level_number(level: &str) -> Option<u8> {
    let n: u8 = level.trim().parse().ok()?;
    (1..=2).contains(&n).then_some(n)
}

/// The Mini Chess playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct MiniChess {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl MiniChess {
    /// The machine from its set's ROM (`rom::load_set`), at `level`, `1` or `2` (`1` if it is
    /// not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> MiniChess {
        MiniChess {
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

impl Engine for MiniChess {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `1` or `2` (the Level switch).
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
