//! SciSys's Travel Sensor Chess (1982): Mark Taylor's program for Intelligent Software (Philidor
//! Software as it was), on a Hitachi HMCS40, with a board of buttons under the squares. The
//! hardware follows MAME's driver (`src/mame/saitek/tschess.cpp`, BSD-3-Clause, copyright hap,
//! thanks to Sean Riddle):
//!
//! - the HD44801 (its mask A85, [`crate::cpu::hmcs40`]) at about 400 kHz;
//! - R2 and R3 (active low) select the board's files and the keys, and light the LEDs of the
//!   row D1–D3 select (active low): the rank LEDs, the file LEDs, the others;
//! - D8–D15 read the files' squares pressed (D8 the first rank), D6 and D7 the keys; D4 drives
//!   the piezo;
//! - New Game is wired to the CPU's reset.
//!
//! A move is two presses, on the piece's square and on the square it goes to; the machine shows
//! its own on the LEDs beside the ranks and below the files, the piece's square first, then
//! where it goes (Sandro Ronco's interface). A castling's rook and a pawn taken en passant are
//! moved unseen; the machine promotes to a queen and is told no other promotion.
//!
//! The ROM is the user's own (`engines/retro/tschess.zip` on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Color, File, Rank, Role, Square};

use crate::cpu::hmcs40::{self, Part, ROM_WORDS};
pub use crate::follow::Halt;
use crate::hmcs::{self, Board, Core};
use crate::r65c02::{Lamps, Leds, Press};

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    TravelSensor,
}

/// The oscillator: about 400 kHz (MAME's approximation; a resistor sets it).
pub const OSCILLATOR: u64 = 400_000;

impl Model {
    pub const ALL: [Model; 1] = [Model::TravelSensor];

    /// The MAME set, the name on the card (`tschess.zip`).
    pub fn set(self) -> &'static str {
        "tschess"
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        "Travel Sensor Chess 1982"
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

/// How long a pressed square reads pressed (MAME's sensor board delay: 150 ms), in cycles.
const PRESSED: u64 = OSCILLATOR / 4 * 150 / 1000;

/// Where the program keeps its level, less one (Ronco's interface).
const LEVEL_NIBBLE: u8 = 0xc9;

/// The keys (New Game apart: it is the reset).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    WhiteBlack,
    King,
    Queen,
    Rook,
    Bishop,
    Knight,
    Pawn,
    Compute,
    SetUp,
    Sound,
    Level,
}

impl Key {
    /// The key's row (MAME's `IN.n`) and bit.
    fn row_bit(self) -> (usize, u8) {
        match self {
            Key::WhiteBlack => (0, 0x02),
            Key::King => (0, 0x04),
            Key::Queen => (0, 0x08),
            Key::Rook => (0, 0x10),
            Key::Bishop => (0, 0x20),
            Key::Knight => (0, 0x40),
            Key::Pawn => (0, 0x80),
            Key::Compute => (1, 0x10),
            Key::SetUp => (1, 0x20),
            Key::Sound => (1, 0x40),
            Key::Level => (1, 0x80),
        }
    }
}

/// Everything the CPU sees around it: the board, the keys, the LEDs.
#[derive(Clone)]
struct Io {
    keys: [u8; 2],
    /// R2 (low nibble) and R3, inverted: the files and keys selected, the LEDs' data.
    mux: u8,
    /// The LED rows selected (D1–D3, active low).
    rows: u8,
    pressed: Press,
    lamps: Lamps,
    /// The piezo's line (D4), and when it last changed.
    speaker: bool,
    sounded: u64,
    now: u64,
}

impl hmcs40::Bus for Io {
    fn write_r(&mut self, port: u8, value: u8) {
        let shift = match port {
            2 => 0,
            3 => 4,
            _ => return,
        };
        self.mux = (self.mux & !(0x0f << shift)) | ((value ^ 0x0f) & 0x0f) << shift;
        self.lamps.drive(self.now, u16::from(self.rows), self.mux);
    }

    /// The keys on D6 and D7, the board on D8–D15 (MAME's `input_r`): active low.
    fn read_d(&mut self) -> u16 {
        let mut data = 0u16;
        for (row, keys) in self.keys.iter().enumerate() {
            if self.mux & keys != 0 {
                data |= 0x40 << row;
            }
        }
        for line in 0..8u32 {
            if self.mux & (1 << line) != 0 {
                data |= u16::from(self.pressed.file(line ^ 7)) << 8;
            }
        }
        !data
    }

    fn write_d(&mut self, value: u16) {
        self.rows = (!value >> 1) as u8 & 7;
        self.lamps.drive(self.now, u16::from(self.rows), self.mux);
        let speaker = value & 0x10 != 0;
        if speaker != self.speaker {
            self.speaker = speaker;
            self.sounded = self.now;
        }
    }
}

impl Board for Io {
    fn set_now(&mut self, now: u64) {
        self.now = now;
    }

    fn next_event(&self) -> u64 {
        self.pressed.next_event()
    }

    fn service(&mut self, now: u64) {
        self.pressed.service(now);
    }
}

/// The board's LEDs over a look.
#[derive(Clone, Copy, Debug)]
pub struct BoardLeds(Leds);

impl BoardLeds {
    /// The duty of the LED of `row` (0: the others, 1: the files, 2: the ranks) and `column`.
    pub fn duty(&self, row: usize, column: usize) -> f32 {
        self.0.duty(row, column)
    }

    /// The duty of the LED of the side to move: WHITE (row 0, column 0) or BLACK (column 1).
    pub fn side(&self, color: Color) -> f32 {
        self.0.duty(0, if color == Color::White { 0 } else { 1 })
    }

    /// The duty of the LEDs that light with the side's while the machine thinks (row 0, columns
    /// 2 and 3, not on its panel).
    pub fn thinking(&self) -> f32 {
        self.0.duty(0, 2)
    }

    /// The duty of the CHECK LED (row 0, column 7); MATE is column 6, SET UP column 4.
    pub fn check(&self) -> f32 {
        self.0.duty(0, 7)
    }

    /// The duty of the LED below `file` (row 1, the a-file in column 7).
    pub fn file(&self, file: File) -> f32 {
        self.0.duty(1, 7 - file as usize)
    }

    /// The duty of the LED beside `rank` (row 2, the first rank in column 7).
    pub fn rank(&self, rank: Rank) -> f32 {
        self.0.duty(2, 7 - rank as usize)
    }

    /// The square shown: one file's LED and one rank's lit (at least a third of the brightest).
    pub fn square(&self) -> Option<Square> {
        let files = File::ALL.map(|f| self.file(f));
        let ranks = Rank::ALL.map(|r| self.rank(r));
        let brightest = files.iter().chain(&ranks).fold(0f32, |a, &b| a.max(b));
        if brightest <= 0.0 {
            return None;
        }
        let lit = |v: &[f32; 8]| {
            let mut on = (0..8u32).filter(|&i| v[i as usize] * 3.0 >= brightest);
            let first = on.next()?;
            on.next().is_none().then_some(first)
        };
        Some(Square::from_coords(
            File::new(lit(&files)?),
            Rank::new(lit(&ranks)?),
        ))
    }
}

/// A Travel Sensor Chess, its time counted in its instruction cycles.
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
            keys: [0; 2],
            mux: 0,
            rows: 0,
            pressed: Press::default(),
            lamps: Lamps::default(),
            speaker: false,
            sounded: 0,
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
        self.core.board.keys[row & 1] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board.keys[row & 1] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// New Game: the CPU held in reset for two thirds of `seconds`, then let go.
    pub fn new_game(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.hold_reset(true);
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.hold_reset(false);
        self.run(seconds / 3.0, stop)
    }

    /// Presses `square` for a moment, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let until = self.core.cycles() + PRESSED;
        self.core.board.pressed = Press {
            square: Some(square),
            until,
        };
        self.run(seconds, stop)
    }

    /// The board's LEDs since the last look.
    pub fn leds(&mut self) -> BoardLeds {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        BoardLeds(self.core.board.lamps.take(since, now))
    }

    /// The machine's time since the piezo last sounded.
    pub fn silent_for(&self) -> f64 {
        let cycles = self.core.cycles().saturating_sub(self.core.board.sounded);
        cycles as f64 / (OSCILLATOR / 4) as f64
    }

    /// The level the program is at, 1 to 4 (its RAM, as Ronco's interface reads it).
    pub fn level(&self) -> u8 {
        self.core.cpu.ram(LEVEL_NIBBLE) + 1
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, PressureBoard};

/// How long a finger stays on a key (Ronco's interface), seconds of the machine's time.
const FINGER: f64 = 0.6;
/// The pause before a square is pressed (Ronco's interface), then how long the piezo must
/// have been quiet (the program sounds it in a loop and sees no square meanwhile: a check's
/// alarm lasts a third of a second), and the longest wait for it.
const BEFORE_PRESS: f64 = 0.5;
const QUIET: f64 = 0.2;
const LONGEST_SOUND: f64 = 10.0;
/// The longest wait for the machine to be ready for the player's move.
const LONGEST_WAIT: f64 = 30.0;

impl Machine {
    /// Waits until the piezo has been quiet for a moment (at most [`LONGEST_SOUND`]).
    fn wait_quiet(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let start = self.seconds();
        while self.silent_for() < QUIET && self.seconds() - start < LONGEST_SOUND {
            self.run(0.05, stop)?;
        }
        Ok(())
    }

    /// Waits until the machine is ready for `side`'s move (at most [`LONGEST_WAIT`]): its
    /// side's LED lit, not thinking, the piezo quiet. After its own move the program spends a
    /// second looking at the position (and sounding a check) before it looks at the board.
    fn wait_ready(&mut self, side: Color, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let start = self.seconds();
        self.leds();
        while self.seconds() - start < LONGEST_WAIT {
            self.run(0.1, stop)?;
            let leds = self.leds();
            if leds.side(side) > 0.02 && leds.thinking() == 0.0 && self.silent_for() >= QUIET {
                break;
            }
        }
        Ok(())
    }

    /// Sets a level, 1 to 4 (Ronco's interface): Level until the program is at it.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        for _ in 0..8 {
            if self.level() == level {
                return Ok(());
            }
            self.press(Key::Level, FINGER, stop)?;
        }
        Err(Halt::Crashed)
    }
}

impl PressureBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// Half a second first, as Ronco's interface waits before each press, then until the piezo
    /// is quiet: a press comes and goes unseen while the machine sounds.
    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.run(BEFORE_PRESS, stop)?;
        self.wait_quiet(stop)?;
        Machine::press_square(self, square, seconds, stop)
    }

    /// The machine promotes to a queen; it is not told another piece.
    fn press_promotion(&mut self, role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if role == Role::Queen {
            Ok(())
        } else {
            Err(Halt::Crashed)
        }
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (self.leds().square(), None)
    }

    /// A castling's rook and a pawn taken en passant are moved without pressing.
    fn follows_extra_pieces(&self) -> bool {
        false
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
    /// Once the machine is ready for it, the move pressed.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.wait_ready(position.turn(), stop)?;
        pressure::play(self, position, m, stop)
    }

    /// Compute: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Compute, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        pressure::answer(self, position, longest, stop)
    }
}

/// The machine switched on and set to `level` (Ronco's interface: a second, then the level).
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    m.set_level(level, stop)?;
    m.run(0.5, stop)?;
    Ok(m)
}

/// A level, 1 to 4.
fn level_number(level: &str) -> Option<u8> {
    let n: u8 = level.trim().parse().ok()?;
    (1..=4).contains(&n).then_some(n)
}

/// The Travel Sensor Chess playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct TravelSensor {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl TravelSensor {
    /// The machine from its set's ROM (`rom::load_set`), at `level`, `1` to `4` (`1` if it is
    /// not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> TravelSensor {
        TravelSensor {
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

impl Engine for TravelSensor {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `1` to `4`.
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
