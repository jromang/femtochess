//! Yeno's 301 XL (1988), a program by Intelligent Chess Software (© 1988 Bray) on an HD6301X0 at
//! 8 MHz ([`crate::cpu::hd6301`]). The hardware follows MAME's driver (`src/mame/yeno/
//! 301xl.cpp`, BSD-3-Clause, copyright hap, thanks to Berger and Sean Riddle):
//!
//! - the program in the MCU's 4 KB of mask ROM, its 192 bytes of RAM; it sounds its beeper from
//!   the TRAP of an undefined opcode;
//! - a button board: port 6 selects its files (a low bit each), P40 and P41 the two rows of keys,
//!   port 2 reads them (a low bit per pressed square, a rank a bit, or per pressed key);
//! - 16 LEDs in a matrix, their columns from port 6, their rows from P44 (one beside each file)
//!   and P45 (one beside each rank).
//!
//! The program follows the moving pieces only: a castling's rook is moved unseen, and it always
//! promotes to a queen.
//!
//! The ROM is the user's own (`engines/retro/y301xl.zip` on the card), never in this repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{File, Rank, Role, Square};

use crate::cpu::hd6301::{Bus, Cpu, Variant};
pub use crate::follow::Halt;
use crate::hitachi::{Board, Core, Lamps, Lights, Squares};

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Yeno301Xl,
}

/// The crystal: 8 MHz.
pub const CRYSTAL: u64 = 8_000_000;

impl Model {
    pub const ALL: [Model; 1] = [Model::Yeno301Xl];

    /// The MAME set, the name on the card (`y301xl.zip`).
    pub fn set(self) -> &'static str {
        "y301xl"
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        "301 XL 1988"
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The 4 KB of mask ROM at `$F000`, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x1000]> {
        crate::hitachi::image(&[(0, set)])
    }
}

/// The keys, as MAME's `IN.0` and `IN.1` rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
    Sound,
    Play,
    TakeBack,
    Level,
    New,
    SetUp,
    Black,
    White,
}

impl Key {
    fn row_bit(self) -> (usize, u8) {
        match self {
            Key::Pawn => (0, 0x01),
            Key::Knight => (0, 0x02),
            Key::Bishop => (0, 0x04),
            Key::Rook => (0, 0x08),
            Key::Queen => (0, 0x10),
            Key::King => (0, 0x20),
            Key::Sound => (1, 0x01),
            Key::Play => (1, 0x02),
            Key::TakeBack => (1, 0x04),
            Key::Level => (1, 0x08),
            Key::New => (1, 0x10),
            Key::SetUp => (1, 0x20),
            Key::Black => (1, 0x40),
            Key::White => (1, 0x80),
        }
    }
}

/// Everything the CPU sees: the ROM and the I/O.
#[derive(Clone)]
struct Io {
    rom: Arc<[u8; 0x1000]>,
    /// The selected files, high when selected (the LEDs' columns).
    mux: u8,
    /// Port 4: the rows of keys (P40, P41) and of LEDs (P44, P45, P42), low when selected.
    control: u8,
    keys: [u8; 2],
    squares: Squares,
    lamps: Lamps,
    now: u64,
}

impl Io {
    fn drive_lamps(&mut self) {
        let rows = !self.control;
        let select = (rows >> 4 & 3) | (rows & 4);
        self.lamps
            .drive(self.now, u16::from(select), u16::from(self.mux));
    }
}

impl Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        if address >= 0xf000 {
            return self.rom[usize::from(address) & 0x0fff];
        }
        0
    }

    #[inline]
    fn write(&mut self, _address: u16, _value: u8) {}

    fn port_read(&mut self, port: u8) -> u8 {
        if port != 2 {
            return 0xff;
        }
        let mut data = 0;
        for (line, &keys) in self.keys.iter().enumerate() {
            if self.control & (1 << line) == 0 {
                data |= keys;
            }
        }
        for file in 0..8u32 {
            if self.mux & (1 << file) != 0 {
                data |= self.squares.pressed_on_file(file);
            }
        }
        !data
    }

    fn port_write(&mut self, port: u8, value: u8) {
        match port {
            4 => {
                self.control = value;
                self.drive_lamps();
            }
            6 => {
                self.mux = !value;
                self.drive_lamps();
            }
            _ => {}
        }
    }
}

impl Board for Io {
    #[inline]
    fn set_now(&mut self, now: u64) {
        self.now = now;
    }

    fn next_event(&self) -> u64 {
        self.squares.next_event()
    }

    fn service(&mut self, _cpu: &mut Cpu, now: u64) {
        self.squares.service(now);
    }
}

/// How long a pressed square reads pressed (MAME's sensor board delay: 150 ms), in seconds.
const PRESSED: f64 = 0.15;

/// A 301 XL, its time counted in its E cycles.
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
    /// The machine switched on for the first time (its memory blank), its pieces in the
    /// starting position, from its set's ROM (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let io = Io {
            rom: model.image(set),
            mux: 0,
            control: 0xff,
            keys: [0; 2],
            squares: Squares::default(),
            lamps: Lamps::default(),
            now: 0,
        };
        Machine {
            model,
            core: Core::new(Variant::Hd6301X0, io, CRYSTAL),
            looked: 0,
        }
    }

    pub fn model(&self) -> Model {
        self.model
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

    /// Presses `square` for a moment, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let until = self.core.cycles() + self.core.cycles_in(PRESSED);
        let squares = &mut self.core.board.squares;
        squares.pressed = Some(square);
        squares.until = until;
        self.run(seconds, stop)
    }

    /// The LEDs since the last look: row 0 the files' (column 0 the a-file), row 1 the ranks'
    /// (column 0 the first), row 2 the green LED's.
    pub fn leds(&mut self) -> Lights {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        self.core.board.lamps.take(since, now)
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, FINGER, PAUSE, PressureBoard};

/// An LED on for this share of a look is lit.
const LIT: f32 = 0.03;
/// A short press, as Ronco's interface presses Level.
const TAP: f64 = 0.5;
/// The levels, 1 to 16.
const LEVELS: u8 = 16;

/// A level, `1` to `16`.
fn level_number(level: &str) -> Option<u8> {
    let n: u8 = level.trim().parse().ok()?;
    (1..=LEVELS).contains(&n).then_some(n)
}

impl Machine {
    /// The square the LEDs show: one file's LED and one rank's.
    fn lit_square(leds: &Lights) -> Option<Square> {
        let file = (0..8usize).filter(|&f| leds.duty(0, f) > LIT);
        let rank = (0..8usize).filter(|&r| leds.duty(1, r) > LIT);
        let (mut file, mut rank) = (file.peekable(), rank.peekable());
        let (f, r) = (file.next()?, rank.next()?);
        (file.next().is_none() && rank.next().is_none())
            .then(|| Square::from_coords(File::new(f as u32), Rank::new(r as u32)))
    }

    /// Sets the level of a machine just switched on (at level 1), as Ronco's interface does:
    /// Level pressed once per level up from the first; the first press only shows the level when
    /// the h-file's LED is lit, as it is once the machine is on.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(n) = level_number(level).filter(|&n| n > 1) else {
            return Ok(());
        };
        self.leds();
        self.run(TAP, stop)?;
        let showing = self.leds().duty(0, 7) <= LIT;
        let presses = if showing { n - 1 } else { n };
        for _ in 0..presses {
            self.press(Key::Level, TAP, stop)?;
        }
        Ok(())
    }

    /// The level the rank LEDs show after Level, from 1 to 8 (levels 9 to 16 show as 1 to 8).
    pub fn shown_level(&mut self) -> u8 {
        let leds = self.leds();
        (0..8).filter(|&r| leds.duty(1, r) > LIT).count() as u8
    }
}

impl PressureBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::press_square(self, square, seconds, stop)
    }

    /// The program promotes to a queen and asks for no key; it cannot be told another piece.
    fn press_promotion(&mut self, role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if role == Role::Queen {
            Ok(())
        } else {
            Err(Halt::Crashed)
        }
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (Machine::lit_square(&self.leds()), None)
    }

    /// A castling's rook is moved unseen; a pawn taken en passant is pressed by the machine's
    /// hands themselves (see [`Hands::answer`]).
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
    /// The other side's move: the piece's square and the one it goes to pressed, a pawn taken en
    /// passant pressed too; a castling's rook moved unseen (Ronco's interface). An
    /// under-promotion cannot be told: the machine stops following the game.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        pressure::play(self, position, m, stop)?;
        self.taken_pawn(m, stop)
    }

    /// Play: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Play, TAP, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let Shown { m, at } = pressure::answer(self, position, longest, stop)?;
        self.taken_pawn(m, stop).ok()?;
        Some(Shown { m, at })
    }
}

impl Machine {
    /// Presses the square of a pawn taken en passant, as Ronco's plugin does.
    fn taken_pawn(&mut self, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if let Move::EnPassant { from, to } = m {
            Machine::press_square(
                self,
                Square::from_coords(to.file(), from.rank()),
                FINGER,
                stop,
            )?;
            Machine::run(self, PAUSE, stop)?;
        }
        Ok(())
    }
}

/// How long the machine takes to wake when it is switched on (seconds).
pub const WAKING: f64 = 1.0;

/// The machine switched on and set to `level` (Ronco's interface: a moment to wake, Level
/// pressed up to the level).
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(WAKING, stop)?;
    m.set_level(&level.to_string(), stop)?;
    m.run(PAUSE, stop)?;
    Ok(m)
}

/// A 301 XL playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Yeno301 {
    model: Model,
    fresh: Machine,
    /// 1 to 16.
    level: u8,
    follower: Follower<Machine>,
}

impl Yeno301 {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: `1` (5 s a move) to `16`.
    pub fn new(model: Model, set: &[u8], level: &str) -> Yeno301 {
        Yeno301 {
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
        let m = self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )?;
        position.is_legal(m).then_some(m)
    }
}

impl Engine for Yeno301 {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `1` to `16`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = level_number(value)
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
