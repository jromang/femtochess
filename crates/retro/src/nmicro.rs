//! Novag's Micro Chess (1981), on a Mostek 3875 (a Fairchild 3870 with 64 bytes of RAM kept by
//! a battery). The hardware follows MAME's driver (`src/mame/novag/micro.cpp`, BSD-3-Clause,
//! copyright hap, thanks to Sean Riddle and Berger):
//!
//! - the 3875 at 2.25 MHz, its 4 KB of ROM (the last 64 bytes of which are its RAM, at `$0FC0`);
//!   it uses no interrupt;
//! - port A selects the key row and two lines of the board's multiplexer and some LEDs, port B
//!   the other LEDs, port 0 the rest of the board's multiplexer; port 1 reads the board's
//!   buttons and the keys;
//! - a board of buttons under the squares, a LED beside each rank and below each file.
//!
//! A move is two presses, on the piece's square and on the square it goes to; the machine shows
//! its own the same way, the piece's square first, then where it goes (Ronco's interface). A
//! castling's rook and a pawn taken en passant are moved unseen; a promotion is a queen.
//!
//! The ROM is the user's own (`engines/retro/nmicro.zip` on the card), never in this repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{File, Rank, Role, Square};

use crate::cpu::f8::{self, Chip, Timer};
use crate::fairchild::{self, Board, Core};
pub use crate::follow::Halt;
use crate::r65c02::{Lamps, Leds, Press};

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    MicroChess,
}

/// The CPU clock: 2.25 MHz.
pub const CLOCK: u64 = 2_250_000;

impl Model {
    pub const ALL: [Model; 1] = [Model::MicroChess];

    /// The MAME set, the name on the card (`nmicro.zip`).
    pub fn set(self) -> &'static str {
        "nmicro"
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        "Micro Chess 1981"
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The 4 KB of ROM, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x1000]> {
        fairchild::image(&[(0, set)])
    }
}

/// How long a pressed square reads pressed (MAME's sensor board delay: 150 ms), in cycles.
const PRESSED: u64 = CLOCK * 150 / 1000;

/// The keys, MAME's `IN.0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Level, Bishop.
    Level,
    /// Sound, Queen.
    Sound,
    /// Take Back, King.
    TakeBack,
    Go,
    /// Black/White.
    BlackWhite,
    /// Verify, Pawn.
    Verify,
    /// Set Up, Rook.
    SetUp,
    /// New Game, Knight.
    NewGame,
}

impl Key {
    fn bit(self) -> u8 {
        match self {
            Key::Level => 0x01,
            Key::Sound => 0x02,
            Key::TakeBack => 0x04,
            Key::Go => 0x08,
            Key::BlackWhite => 0x10,
            Key::Verify => 0x20,
            Key::SetUp => 0x40,
            Key::NewGame => 0x80,
        }
    }
}

/// Everything the CPU sees: memory, the ports.
#[derive(Clone)]
struct Io {
    rom: Arc<[u8; 0x1000]>,
    ram: [u8; 0x40],
    /// Port 0, shifted: part of the board's multiplexer.
    mux: u8,
    /// Port A: LED selection, the keys (bit 4), the board's multiplexer (bits 5 and 6).
    control: u8,
    /// Port B: the LEDs' data (bits 0 to 5) and selection (bits 6 and 7).
    leds: u8,
    keys: u8,
    pressed: Press,
    timer: Timer,
    lamps: Lamps,
    now: u64,
}

impl Io {
    fn update_leds(&mut self) {
        let rows = (self.control << 2 & 0x3c) | (self.leds >> 6 & 3);
        self.lamps
            .drive(self.now, u16::from(rows), self.leds & 0x3f);
    }

    /// The board's files selected and the keys (MAME's `input_r`).
    fn input(&self) -> u8 {
        let select = self.mux << 2 | (self.control >> 5 & 3);
        let bit = |n: u8| (select >> n) & 1;
        // bitswap<8>(select, 4,5,6,7,1,0,3,2)
        let files = bit(4) << 7
            | bit(5) << 6
            | bit(6) << 5
            | bit(7) << 4
            | bit(1) << 3
            | bit(0) << 2
            | bit(3) << 1
            | bit(2);
        let mut data = 0;
        for file in 0..8u32 {
            if files & (1 << file) != 0 {
                // bitswap<8>(file, 4,5,6,7,3,2,1,0): the fifth to eighth ranks reversed.
                let f = self.pressed.file(file);
                data |= (f & 0x0f) | (f & 0xf0).reverse_bits() << 4;
            }
        }
        if self.control & 0x10 != 0 {
            data |= self.keys;
        }
        data
    }
}

impl f8::Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        let address = address & 0x0fff;
        if address >= 0x0fc0 {
            self.ram[usize::from(address & 0x3f)]
        } else {
            self.rom[usize::from(address)]
        }
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        if address & 0x0fff >= 0x0fc0 {
            self.ram[usize::from(address & 0x3f)] = value;
        }
    }

    fn port_read(&mut self, port: u8) -> u8 {
        match port {
            1 => self.input(),
            4 => self.control,
            6 | 7 => self.timer.read(port),
            _ => 0,
        }
    }

    fn port_write(&mut self, port: u8, value: u8) {
        match port {
            0 => self.mux = value >> 2,
            4 => {
                self.control = value;
                self.update_leds();
            }
            5 => {
                self.leds = value;
                self.update_leds();
            }
            6 | 7 => self.timer.write(port, value),
            _ => {}
        }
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
    /// The duty of the LED below `file`.
    pub fn file(&self, file: File) -> f32 {
        let f = file as usize;
        if f < 6 {
            self.0.duty(0, f)
        } else {
            self.0.duty(1, f - 2)
        }
    }

    /// The duty of the LED beside `rank`.
    pub fn rank(&self, rank: Rank) -> f32 {
        let r = rank as usize;
        if r >= 2 {
            self.0.duty(2, 7 - r)
        } else {
            self.0.duty(1, 1 - r)
        }
    }

    /// The square shown: one file's LED and one rank's lit (at least a third of the brightest).
    pub fn square(&self) -> Option<Square> {
        let files: Vec<f32> = File::ALL.iter().map(|&f| self.file(f)).collect();
        let ranks: Vec<f32> = Rank::ALL.iter().map(|&r| self.rank(r)).collect();
        let brightest = files.iter().chain(&ranks).fold(0f32, |a, &b| a.max(b));
        if brightest <= 0.0 {
            return None;
        }
        let lit = |v: &[f32]| {
            let on: Vec<usize> = (0..8).filter(|&i| v[i] * 3.0 >= brightest).collect();
            (on.len() == 1).then(|| on[0] as u32)
        };
        Some(Square::from_coords(
            File::new(lit(&files)?),
            Rank::new(lit(&ranks)?),
        ))
    }
}

/// A Micro Chess, its time counted in its own clock cycles.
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
    /// The machine switched on for the first time (its battery-kept memory all ones), from its
    /// set's ROM (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let io = Io {
            rom: model.image(set),
            ram: [0xff; 0x40],
            mux: 0,
            control: 0,
            leds: 0,
            keys: 0,
            pressed: Press::default(),
            timer: Timer::new(Chip::F38T56 { vector: 0 }),
            lamps: Lamps::default(),
            now: 0,
        };
        Machine {
            model,
            core: Core::new(io, CLOCK),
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
        self.core.board.keys |= key.bit();
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board.keys &= !key.bit();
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
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, PressureBoard};

/// How long a finger stays on a key (Ronco's interface), seconds of the machine's time.
const FINGER: f64 = 0.5;

impl Machine {
    /// Sets a level, 1 to 8, from a new game's (level 1), as Ronco's interface does: sound
    /// off, Level (it shows the level), Level until the level wanted, Go, sound on.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Sound, FINGER, stop)?;
        self.run(0.25, stop)?;
        self.press(Key::Level, FINGER, stop)?;
        self.run(0.25, stop)?;
        for _ in 1..level.clamp(1, 8) {
            self.press(Key::Level, FINGER, stop)?;
            self.run(0.3, stop)?;
        }
        self.press(Key::Go, FINGER, stop)?;
        self.run(0.25, stop)?;
        self.press(Key::Sound, FINGER, stop)
    }
}

impl PressureBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// Half a second first, as Ronco's interface waits before each press: a press comes and
    /// goes while the machine beeps.
    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.run(0.5, stop)?;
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
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        pressure::play(self, position, m, stop)
    }

    /// Go: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Go, FINGER, stop)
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

/// The machine switched on, New Game pressed and set to `level` (Ronco's interface).
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    m.press(Key::NewGame, FINGER, stop)?;
    m.run(0.5, stop)?;
    m.set_level(level, stop)?;
    m.run(1.0, stop)?;
    Ok(m)
}

/// A level, 1 to 8.
fn level_number(level: &str) -> Option<u8> {
    let n: u8 = level.trim().parse().ok()?;
    (1..=8).contains(&n).then_some(n)
}

/// The Micro Chess playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct MicroChess {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl MicroChess {
    /// The machine from its set's ROM (`rom::load_set`), at `level`, `1` to `8` (`1` if it is
    /// not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> MicroChess {
        MicroChess {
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

impl Engine for MicroChess {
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
