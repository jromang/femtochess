//! SciSys's Chess Companion (1982), Julio Kaplan and Craig Barnes's program (Heuristic
//! Software). The hardware follows MAME's driver (`src/mame/saitek/companion.cpp`, BSD-3-Clause,
//! copyright hap, thanks to Berger):
//!
//! - a 6504 (a 6502 with 13 address lines and no interrupts) at about 1 MHz, 1 KB of RAM, the
//!   program's 4 KB ROM at `$1000`; a 6820 PIA, no interrupt at all: the program counts its
//!   time in its own loops;
//! - a pressure-sensory board (a pressed square reads pressed for 150 ms) whose files are
//!   selected by the PIA's port B, the keys on the mux's next two lines, read on port A;
//! - LEDs beside and below the board, one rank and one file showing a square; a third LED on
//!   some lines shows a promotion's piece.
//!
//! Played as Sandro Ronco's `mame-chessengine` interface plays it (BSD-3-Clause): Change Level
//! until the level's rank LED is lit, Play to start as White. A castling's rook is not pressed;
//! a promotion (always to a queen) is told by pressing the pawn's square again.
//!
//! The ROM is the user's own (`engines/retro/compan.zip` on the card), never in this repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory, Pins};
use shakmaty::{Bitboard, File, Rank, Square};

pub use crate::follow::Halt;
use crate::leds::{Duty, Matrix};
use crate::m6502::{self, Chip, Core, Hardware};
use crate::pia::{Pia, Written};

/// The CPU clock: about 1 MHz.
pub const CLOCK: u64 = 1_000_000;

/// The MAME set, the name on the card.
pub const SET: &str = "compan";

/// The machine's name for the screens.
pub const NAME: &str = "Chess Companion 1982";

/// The keys, as MAME's `IN.0` and `IN.1` ports: (port, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Pawn,
    Knight,
    Bishop,
    Queen,
    King,
    SwapSides,
    Color,
    NewGame,
    Rook,
    Play,
    ClearBoard,
    TakeBack,
    MultiMove,
    ChangeLevel,
}

impl Key {
    fn port_bit(self) -> (usize, u8) {
        match self {
            Key::Pawn => (0, 0x02),
            Key::Knight => (0, 0x04),
            Key::Bishop => (0, 0x08),
            Key::Queen => (0, 0x10),
            Key::King => (0, 0x20),
            Key::SwapSides => (0, 0x40),
            Key::Color => (0, 0x80),
            Key::NewGame => (1, 0x02),
            Key::Rook => (1, 0x04),
            Key::Play => (1, 0x08),
            Key::ClearBoard => (1, 0x10),
            Key::TakeBack => (1, 0x20),
            Key::MultiMove => (1, 0x40),
            Key::ChangeLevel => (1, 0x80),
        }
    }
}

/// The LEDs: three a mux line.
const LEDS: usize = 16 * 3;

/// Everything the CPU sees: memory and the PIA.
#[derive(Clone)]
struct Io {
    pia: Pia,
    mux: u8,
    keys: [u8; 2],
    /// A pressed square, and when it lets go.
    pressed: Option<Square>,
    release: u64,
    now: u64,
    leds: Matrix<LEDS>,
}

impl Io {
    /// Port A: the selected file's pressed square or keys, low when pressed.
    fn input(&self) -> u8 {
        let data = match self.mux {
            file @ 0..8 => match self.pressed {
                Some(square) if u8::from(square.file()) == file => 1 << u8::from(square.rank()),
                _ => 0,
            },
            8 | 9 => self.keys[usize::from(self.mux & 1)],
            _ => 0,
        };
        !data
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.now = mem.pins.now();
        let address = address & 0x1fff;
        match address {
            0x0000..=0x03ff => mem.ram[usize::from(address & 0x3ff)],
            0x1000..=0x1fff => mem.rom[usize::from(address & 0x0fff)],
            0x0800..=0x0803 => {
                let input = self.input();
                self.pia.read(address, input, 0)
            }
            _ => 0,
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.now = mem.pins.now();
        let address = address & 0x1fff;
        match address {
            0x0000..=0x03ff => mem.ram[usize::from(address & 0x3ff)] = value,
            0x0800..=0x0803 => {
                if let Written::B(data) = self.pia.write(address, value) {
                    self.mux = data & 0x0f;
                    self.leds
                        .set(self.now, 1 << self.mux, u32::from(!data >> 4 & 7));
                }
            }
            _ => {}
        }
    }
}

impl Hardware for Io {
    fn next_event(&self) -> u64 {
        if self.pressed.is_some() {
            self.release
        } else {
            u64::MAX
        }
    }

    fn advance(&mut self, _pins: &mut Pins, now: u64) {
        self.now = now;
        if self.pressed.is_some() && now >= self.release {
            self.pressed = None;
        }
    }
}

/// An LED lit for this share of a look is on: ten mux lines share the time.
const LIT: f32 = 0.02;

/// What the LEDs showed over a look.
#[derive(Clone, Debug, PartialEq)]
pub struct Leds {
    duty: Duty<LEDS>,
}

impl Leds {
    /// The ranks lit beside the board.
    pub fn ranks(&self) -> Bitboard {
        (0..8u32)
            .filter(|&r| self.duty.lit(r, 1, LIT))
            .fold(Bitboard::EMPTY, |b, r| {
                b | Bitboard::from_rank(Rank::new(r))
            })
    }

    /// The files lit below the board.
    pub fn files(&self) -> Bitboard {
        (0..8u32)
            .filter(|&f| self.duty.lit(f, 0, LIT))
            .fold(Bitboard::EMPTY, |b, f| {
                b | Bitboard::from_file(File::new(f))
            })
    }

    /// The square shown: one rank and one file lit.
    pub fn square(&self) -> Option<Square> {
        (self.ranks() & self.files()).single_square()
    }

    /// The promotion's piece shown (the third LED of lines 1, 3, 5, 7).
    pub fn promotion(&self) -> Option<Role> {
        [
            (1, Role::Queen),
            (3, Role::Rook),
            (5, Role::Bishop),
            (7, Role::Knight),
        ]
        .into_iter()
        .find(|&(row, _)| self.duty.lit(row, 2, LIT))
        .map(|(_, role)| role)
    }
}

/// A Chess Companion, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    core: Core<Io>,
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

impl Machine {
    /// The machine switched on, from its set's ROM (`rom::load_set`).
    pub fn new(set: &[u8]) -> Machine {
        let mut rom = [0xff; 0x1000];
        let n = set.len().min(0x1000);
        rom[..n].copy_from_slice(&set[..n]);
        let mut mem = Memory::new(Arc::new(rom), 0x400);
        // 13 address lines: the 8 KB seen eight times.
        for base in (0..=0xe000).step_by(0x2000) {
            mem.map.ram(base, base + 0x3ff, |a| usize::from(a & 0x3ff));
            mem.map
                .rom(base + 0x1000, base + 0x1fff, |a| usize::from(a & 0x0fff));
        }
        let io = Io {
            pia: Pia::default(),
            mux: 0,
            keys: [0; 2],
            pressed: None,
            release: 0,
            now: 0,
            leds: Matrix::new(3),
        };
        Machine {
            core: Core::new(Chip::Nmos, mem, io),
        }
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.core.cycles() as f64 / CLOCK as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        m6502::run(&mut self.core, (seconds * CLOCK as f64) as u64, stop)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (port, bit) = key.port_bit();
        self.core.io_mut().keys[port] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.io_mut().keys[port] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Presses the square `square`, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let io = self.core.io_mut();
        io.pressed = Some(square);
        io.release = io.now + CLOCK * 150 / 1000;
        self.run(seconds, stop)
    }

    /// The LEDs since the last look.
    pub fn leds(&mut self) -> Leds {
        let now = self.core.cycles();
        Leds {
            duty: self.core.io_mut().leds.look(now),
        }
    }

    /// The level shown: the rank LED lit (1 to 8).
    pub fn shown_level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<u8>, Halt> {
        self.leds();
        self.run(LOOK * 2.0, stop)?;
        let leds = self.leds();
        let mut lit = (0..8u32).filter(|&rank| leds.duty.lit(rank, 1, LIT));
        Ok(match (lit.next(), lit.next()) {
            (Some(rank), None) => Some(rank as u8 + 1),
            _ => None,
        })
    }

    /// Change Level until the level's rank LED is lit.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        for _ in 0..10 {
            if self.shown_level(stop)? == Some(level) {
                return Ok(true);
            }
            self.press(Key::ChangeLevel, 0.6, stop)?;
        }
        Ok(false)
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Role};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, FINGER, LOOK, PAUSE, PressureBoard};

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

    /// Always a queen: nothing to press.
    fn press_promotion(&mut self, _role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let leds = self.leds();
        (leds.square(), leds.promotion())
    }

    /// It moves a castling's rook by itself.
    fn follows_castling_rook(&self) -> bool {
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
    /// A move pressed; a promotion told by pressing the pawn's square again.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        pressure::play(self, position, m, stop)?;
        if m.is_promotion() {
            self.run(PAUSE, stop)?;
            Machine::press_square(self, m.to(), FINGER, stop)?;
        }
        Ok(())
    }

    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Play, FINGER, stop)
    }

    /// The machine's move; its promotion's square pressed again.
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let Shown { m, at } = pressure::answer(self, position, longest, stop)?;
        if m.is_promotion() {
            self.run(PAUSE, stop).ok()?;
            Machine::press_square(self, m.to(), FINGER, stop).ok()?;
        }
        Some(Shown { m, at })
    }
}

/// The machine switched on and set to `level`.
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    m.set_level(level, stop)?;
    Ok(m)
}

/// A Chess Companion playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Companion {
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl Companion {
    /// The machine from its set's ROM (`rom::load_set`), at `level` (1 to 8).
    pub fn new(set: &[u8], level: &str) -> Companion {
        Companion {
            fresh: Machine::new(set),
            level: parse_level(level).unwrap_or(1),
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

/// A level, 1 to 8.
fn parse_level(level: &str) -> Option<u8> {
    level
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|l| (1..=8).contains(l))
}

impl Engine for Companion {
    fn name(&self) -> &str {
        NAME
    }

    /// `Level`: 1 to 8.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = parse_level(value)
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
