//! Chess King's Triomphe (1985), Intelligent Chess Software's program on an HD6301V1 at 4 MHz
//! running its own mask ROM ([`crate::cpu::hd6301`]). The hardware follows MAME's driver
//! (`src/mame/chessking/triomphe.cpp`, BSD-3-Clause, copyright hap, thanks to Berger):
//!
//! - a button board, its files selected by port 3 (a low bit each, which also drives the LEDs'
//!   columns), read on port 1 (a low bit per pressed square), the two rows of keys on the same
//!   port through P40 and P41;
//! - a LED below each file and beside each rank, in two rows P44 and P45 select: the machine's
//!   move shows there, a square at a time, and the level as that many rank LEDs;
//! - a beeper the program drives from the TRAP of an undefined opcode, which play does not need.
//!
//! The machine takes a promoted queen only (Ronco's interface): a player's under-promotion
//! cannot be told to it. A castling's rook and a pawn taken en passant are moved unseen.
//!
//! The ROM is the user's own (`engines/retro/triomphe.zip` on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{File, Rank, Role, Square};

use crate::cpu::hd6301::{Bus, Cpu, Variant};
pub use crate::follow::Halt;
use crate::hitachi::{Board, Core, Lamps, Lights, Squares};

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Triomphe,
}

/// The crystal: 4 MHz.
pub const CRYSTAL: u64 = 4_000_000;

impl Model {
    pub const ALL: [Model; 1] = [Model::Triomphe];

    /// The MAME set, the name on the card (`triomphe.zip`).
    pub fn set(self) -> &'static str {
        "triomphe"
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        "Triomphe 1985"
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The 4 KB mask ROM at `$F000`, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x1000]> {
        crate::hitachi::image(&[(0, set)])
    }
}

/// How long a pressed square reads pressed (MAME's sensor board delay: 150 ms), in seconds.
const PRESSED: f64 = 0.15;

/// The keys, as MAME's `IN.0` and `IN.1`: (row, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
    Sound,
    /// Move: the machine plays the side to move.
    Move,
    TakeBack,
    Level,
    NewGame,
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
            Key::Move => (1, 0x02),
            Key::TakeBack => (1, 0x04),
            Key::Level => (1, 0x08),
            Key::NewGame => (1, 0x10),
        }
    }
}

/// Everything the CPU sees: the mask ROM and the I/O.
#[derive(Clone)]
struct Io {
    rom: Arc<[u8; 0x1000]>,
    /// The board's files selected (bits 0 to 7, high) and the rows of keys (bits 8 and 9).
    mux: u16,
    keys: [u8; 2],
    squares: Squares,
    led_rows: u8,
    led_columns: u8,
    lamps: Lamps,
    now: u64,
}

impl Io {
    fn update_lamps(&mut self) {
        self.lamps.drive(
            self.now,
            u16::from(self.led_rows),
            u16::from(self.led_columns),
        );
    }

    /// The keys of the selected rows and the pressed squares of the selected files, low when
    /// pressed: bit n for the rank n + 1.
    fn inputs(&self) -> u8 {
        let mut data = 0;
        for row in 0..2 {
            if self.mux & (0x100 << row) != 0 {
                data |= self.keys[row];
            }
        }
        let mut files = self.mux as u8;
        while files != 0 {
            let file = files.trailing_zeros();
            files &= files - 1;
            data |= self.squares.pressed_on_file(file);
        }
        !data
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
        match port {
            1 => self.inputs(),
            // The frequency selection: low.
            4 => 0,
            _ => 0xff,
        }
    }

    fn port_write(&mut self, port: u8, value: u8) {
        match port {
            3 => {
                self.mux = (self.mux & 0x300) | u16::from(!value);
                self.led_columns = !value;
                self.update_lamps();
            }
            4 => {
                self.mux = (self.mux & 0xff) | (u16::from(!value) << 8 & 0x300);
                self.led_rows = !value >> 4 & 3;
                self.update_lamps();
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

/// A Triomphe, its time counted in its E cycles.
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
            mux: 0,
            keys: [0; 2],
            squares: Squares::default(),
            led_rows: 0,
            led_columns: 0,
            lamps: Lamps::default(),
            now: 0,
        };
        Machine {
            model,
            core: Core::new(Variant::Hd6301V1, io, CRYSTAL),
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

    /// The LEDs since the last look: row 0 the files', row 1 the ranks' (column n the n-th).
    pub fn leds(&mut self) -> Lights {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        self.core.board.lamps.take(since, now)
    }

    /// The files and the ranks lit in `leds`.
    fn lit(leds: &Lights) -> (Vec<File>, Vec<Rank>) {
        let files = (0..8u32)
            .filter(|&n| leds.duty(0, n as usize) > LIT)
            .map(File::new)
            .collect();
        let ranks = (0..8u32)
            .filter(|&n| leds.duty(1, n as usize) > LIT)
            .map(Rank::new)
            .collect();
        (files, ranks)
    }

    /// The square the LEDs show: one file and one rank lit.
    pub fn shown_square(&mut self) -> Option<Square> {
        let leds = self.leds();
        match Machine::lit(&leds) {
            (files, ranks) if files.len() == 1 && ranks.len() == 1 => {
                Some(Square::from_coords(files[0], ranks[0]))
            }
            _ => None,
        }
    }

    /// The number of rank LEDs lit: the level, after Level.
    pub fn shown_level(&mut self) -> usize {
        let leds = self.leds();
        Machine::lit(&leds).1.len()
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, PressureBoard};

/// An LED on for this share of a look is lit.
const LIT: f32 = 0.03;
/// A press while setting a level, as Ronco's interface presses.
const TAP: f64 = 0.5;
/// The time the machine is left after its own move is made on its board.
const SETTLE: f64 = 1.5;

/// A level, 1 to 8.
fn level_number(level: &str) -> Option<u8> {
    let n: u8 = level.trim().parse().ok()?;
    (1..=8).contains(&n).then_some(n)
}

impl Machine {
    /// Sets the level as Ronco's interface does: Level until as many rank LEDs as the level are
    /// lit (each press shows the next level).
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(n) = level_number(level) else {
            return Ok(());
        };
        for _ in 0..9 {
            self.leds();
            self.press(Key::Level, TAP, stop)?;
            if self.shown_level() == usize::from(n) {
                break;
            }
        }
        Ok(())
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

    /// Only a queen can be told: the piece is left as the machine takes it.
    fn press_promotion(&mut self, role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if role == Role::Queen {
            Ok(())
        } else {
            Err(Halt::Stopped)
        }
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (self.shown_square(), None)
    }

    /// A castling's rook and a pawn taken en passant are moved unseen (Ronco's interface).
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
        if m.promotion().is_some_and(|r| r != Role::Queen) {
            return Err(Halt::Stopped);
        }
        pressure::play(self, position, m, stop)
    }

    /// Move: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Move, TAP, stop)
    }

    /// The machine's move, made on its board; then a moment for the machine to take it in.
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let m = pressure::answer(self, position, longest, stop)?;
        self.run(SETTLE, stop).ok()?;
        Some(m)
    }
}

/// The machine switched on, its game new and set to `level` (Ronco's interface: New Game, the
/// level set if it is not the first).
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    m.press(Key::NewGame, TAP, stop)?;
    m.run(TAP, stop)?;
    if level != 1 {
        m.set_level(&level.to_string(), stop)?;
    }
    m.run(TAP, stop)?;
    Ok(m)
}

/// The Triomphe playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Triomphe {
    model: Model,
    fresh: Machine,
    /// 1 to 8.
    level: u8,
    follower: Follower<Machine>,
}

impl Triomphe {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: `1` (10 s a move) to `8`.
    pub fn new(model: Model, set: &[u8], level: &str) -> Triomphe {
        Triomphe {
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

impl Engine for Triomphe {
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
