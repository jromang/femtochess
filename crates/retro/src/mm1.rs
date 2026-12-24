//! Hegener + Glaser's Mephisto MM I (1983) and Mephisto Mirage (1984), Thomas Nitsche and Elmar
//! Henne's programs on an RCA CDP1806. The hardware follows MAME's driver
//! (`src/mame/hegenerglaser/mm1.cpp`, `mboard.cpp`, `mdisplay1.cpp`; BSD-3-Clause, copyright
//! hap, thanks to Berger):
//!
//! - a CDP1806 at 8 MHz, its program's 32 KB of ROM from `$0000`, 4 KB of RAM at `$D000` (seen
//!   again at `$F000`); MM I's opening library slot at `$8000` for the HG 170;
//! - no interrupt from outside: the program's clock is the CDP1806's own timer;
//! - eighteen keys (sixteen on the Mirage) in two lines of eight, the line's key selected by the
//!   OUT 2 byte (a low bit each) and read on EF3 and EF4;
//! - the modular board on INP 3 and OUT 4 and 5: the program selects ranks (a low bit each),
//!   reads a low bit for each square holding a piece (MM I's magnets; the Mirage's buttons) and
//!   lights the board's LEDs through the same selection;
//! - the 4-digit LCD of [`crate::brikett`] on OUT 6, its common driven by Q; EF1 on MM I: the
//!   piece notation (German, as MAME has it).
//!
//! MM I plays on its board, its move shown on the LCD and the board's LEDs, as Sandro Ronco's
//! `mame-chessengine` interface plays it (BSD-3-Clause); the Mirage plays by its keys, as his
//! interface for it does: a move typed, the machine's read on the LCD.
//!
//! The ROMs are the user's own (`engines/retro/mm1.zip`… on the card), never in this repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Bitboard, Rank, Square};

use crate::brikett::{Lcd, Levels};
use crate::cpu::cosmac::{self, Cpu};
pub use crate::follow::Halt;
pub use crate::mephisto::Key;
use crate::r65c02::{Lamps, Leds};

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Mm1,
    Mm1a,
    Mirage,
}

/// The CPU clock: 8 MHz.
pub const CLOCK: u64 = 8_000_000;

impl Model {
    pub const ALL: [Model; 3] = [Model::Mm1, Model::Mm1a, Model::Mirage];

    /// The MAME set, the name on the card (`mm1.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Mm1 => "mm1",
            Model::Mm1a => "mm1a",
            Model::Mirage => "mmirage",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Mm1 => "MM I 1983",
            Model::Mm1a => "MM I (A) 1983",
            Model::Mirage => "Mirage 1984",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The machine plays on its board (MM I), else by its keys (the Mirage).
    pub fn plays_on_board(self) -> bool {
        self != Model::Mirage
    }

    fn levels(self) -> Levels {
        if self.plays_on_board() {
            Levels::Third
        } else {
            Levels::Second
        }
    }

    /// The 32 KB from `$0000`, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x8000]> {
        crate::r65c02::image(&[(0, set)])
    }
}

/// The keys: (line, bit) in MAME's `IN.0` and `IN.1`. The Mirage's STA is INFO, its LIST POS,
/// its REV MEM.
fn line_bit(model: Model, key: Key) -> (usize, u8) {
    if model == Model::Mirage {
        return match key {
            Key::Cl => (0, 0x01),
            Key::A1 => (0, 0x02),
            Key::Ent => (0, 0x04),
            Key::B2 => (0, 0x08),
            Key::Info => (0, 0x10),
            Key::C3 => (0, 0x20),
            Key::Lev => (0, 0x40),
            Key::D4 => (0, 0x80),
            Key::Pos => (1, 0x01),
            Key::E5 => (1, 0x02),
            Key::Black => (1, 0x04),
            Key::F6 => (1, 0x08),
            Key::White => (1, 0x10),
            Key::G7 => (1, 0x20),
            Key::Mem => (1, 0x40),
            Key::H8 => (1, 0x80),
        };
    }
    match key {
        Key::E5 => (0, 0x01),
        Key::Info => (0, 0x02),
        Key::White => (0, 0x04),
        Key::Pos => (0, 0x08),
        Key::H8 => (0, 0x10),
        Key::Lev => (0, 0x20),
        Key::G7 => (0, 0x40),
        Key::Mem => (0, 0x80),
        Key::Black => (1, 0x01),
        Key::Cl => (1, 0x02),
        Key::C3 => (1, 0x04),
        Key::Ent => (1, 0x08),
        Key::D4 => (1, 0x10),
        Key::A1 => (1, 0x20),
        Key::F6 => (1, 0x40),
        Key::B2 => (1, 0x80),
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    rom: Arc<[u8; 0x8000]>,
    ram: [u8; 0x1000],
    /// MM I's empty module slot reads high.
    slot: bool,
    module: Option<Arc<[u8]>>,
    /// The keypad's selection (a high bit each), and the keys held down by line.
    keypad: u8,
    keys: [u8; 2],
    /// The board: its ranks selected (a low bit each), its LEDs' files, the squares holding a
    /// piece (MM I's magnets: the Mirage's buttons are never pressed here).
    mux: u8,
    leds: u8,
    occupied: Bitboard,
    magnets: bool,
    lamps: Lamps,
    lcd: Lcd,
    /// The cycle count the current slice started at.
    now: u64,
}

impl cosmac::Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        match address {
            0x0000..=0x7fff => self.rom[usize::from(address & 0x7fff)],
            0xd000..=0xdfff | 0xf000..=0xffff => self.ram[usize::from(address & 0x0fff)],
            0x8000..=0xbfff if self.slot => self
                .module
                .as_ref()
                .map_or(0xff, |rom| rom[usize::from(address - 0x8000)]),
            _ => 0,
        }
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        if let 0xd000..=0xdfff | 0xf000..=0xffff = address {
            self.ram[usize::from(address & 0x0fff)] = value;
        }
    }

    /// INP 3: the board's selected ranks, a low bit for each square holding a piece.
    #[inline]
    fn input(&mut self, port: u8) -> u8 {
        if port != 3 {
            return 0;
        }
        let mut data = 0xff;
        if self.magnets {
            for rank in 0..8 {
                if self.mux & (1 << rank) == 0 {
                    data &= !((self.occupied.0 >> (8 * rank)) as u8);
                }
            }
        }
        data
    }

    #[inline]
    fn output(&mut self, port: u8, value: u8) {
        match port {
            2 => self.keypad = !value,
            4 => {
                self.mux = value;
                self.lamps.drive(self.now, u16::from(!self.mux), self.leds);
            }
            5 => {
                self.leds = value;
                self.lamps.drive(self.now, u16::from(!self.mux), self.leds);
            }
            6 => self.lcd.write(self.now, value),
            _ => {}
        }
    }

    /// EF3 and EF4: a selected key of line 0 or 1 held down; EF1: the piece notation (German).
    #[inline]
    fn ef(&mut self, line: u8) -> bool {
        match line {
            3 => self.keys[0] & self.keypad != 0,
            4 => self.keys[1] & self.keypad != 0,
            _ => false,
        }
    }

    #[inline]
    fn q(&mut self, on: bool) {
        self.lcd.set_common(self.now, on);
    }
}

/// The longest run of the CPU between two looks at the time, in clocks: the LEDs' resolution.
const SLICE: u64 = crate::brikett::SLICE;
/// Slices between two looks at the stop flag.
const STOP_EVERY: u32 = 256;

/// An MM I or a Mirage, its time counted in its CPU's clocks.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Cpu,
    io: Io,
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
    /// The machine switched on, its pieces on their starting squares, from its set's ROM
    /// (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let io = Io {
            rom: model.image(set),
            ram: [0; 0x1000],
            slot: model != Model::Mirage,
            module: None,
            keypad: 0,
            keys: [0; 2],
            mux: 0xff,
            leds: 0,
            occupied: Bitboard::from_rank(Rank::First)
                | Bitboard::from_rank(Rank::Second)
                | Bitboard::from_rank(Rank::Seventh)
                | Bitboard::from_rank(Rank::Eighth),
            magnets: model.plays_on_board(),
            lamps: Lamps::default(),
            lcd: Lcd::default(),
            now: 0,
        };
        Machine {
            model,
            cpu: Cpu::new(cosmac::Model::Cdp1806),
            io,
            looked: 0,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cpu.cycles as f64 / CLOCK as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles + (seconds.max(0.0) * CLOCK as f64) as u64;
        let mut slices = 0u32;
        loop {
            let now = self.cpu.cycles;
            if now >= end {
                return Ok(());
            }
            let deadline = end.min(now + SLICE);
            self.io.now = now;
            while self.cpu.cycles < deadline {
                self.cpu.step(&mut self.io);
                if self.cpu.is_idle() {
                    // IDL stops the timer: nothing happens until the slice's end.
                    self.cpu.cycles = self.cpu.cycles.max(deadline);
                }
            }
            slices = slices.wrapping_add(1);
            if slices.is_multiple_of(STOP_EVERY) && stop() {
                return Err(Halt::Stopped);
            }
        }
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (line, bit) = line_bit(self.model, key);
        self.io.keys[line & 1] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io.keys[line & 1] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Lifts the piece on `square` (or puts one there) on MM I's board, then waits `seconds`.
    pub fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.io.occupied.set(square, occupied);
        self.run(seconds, stop)
    }

    /// The board's LEDs since the last look: a row a rank, a column a file.
    pub fn leds(&mut self) -> Leds {
        let now = self.cpu.cycles;
        let since = std::mem::replace(&mut self.looked, now);
        self.io.lamps.take(since, now)
    }

    /// The LCD's four digits, left to right, as 7-segment patterns (bit 0 segment a … bit 6 g,
    /// bit 7 the dot).
    pub fn display(&self) -> [u8; 4] {
        self.io.lcd.digits(self.cpu.cycles)
    }

    /// The display as text: 7-segment patterns read as letters and digits, `?` otherwise.
    pub fn display_text(&self) -> String {
        self.display()
            .iter()
            .map(|&d| crate::mephisto::segment_char(d & 0x7f))
            .collect()
    }

    /// The squares holding a piece, as the board sees them.
    pub fn occupied(&self) -> Bitboard {
        self.io.occupied
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Role};

use crate::brikett::{HAND_PAUSE, LIT, TAP, coordinate_key, first_level, lcd_move, level_keys};
use crate::follow::{Clocked, Follower, Hands, Shown, target};
use crate::keypad::{self, Keypad};
use crate::sensors::{self, FINGER, SensorBoard};

impl Machine {
    /// Sets `level` as Ronco's interfaces do: LEV, the level's keys, ENT. MM I takes a digit,
    /// the Mirage a letter and a digit (`a1` to `h8`), or `a8` to `d8` and a time a move (`b8
    /// 0005`: 5 seconds).
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(keys) = level_keys(self.model.levels(), level) else {
            return Ok(());
        };
        self.press(Key::Lev, TAP, stop)?;
        for key in keys {
            self.press(key, TAP, stop)?;
        }
        self.press(Key::Ent, TAP, stop)
    }

    /// Types `m`, the other side's move in `position`, on the Mirage: its squares (a castling
    /// the king's), then STA. The machine makes a promotion a queen: another piece cannot be
    /// told, and the machine cannot follow the game.
    fn type_move(
        &mut self,
        position: &Chess,
        m: Move,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let Some(from) = m.from() else {
            return Ok(());
        };
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Stopped);
        }
        let to = target(position, m);
        for square in [from, to] {
            self.press(coordinate_key(u32::from(square.file())), TAP, stop)?;
            self.press(coordinate_key(u32::from(square.rank())), TAP, stop)?;
        }
        self.press(Key::Info, FINGER, stop)
    }
}

impl Keypad for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The move on the LCD (the machine promotes to a queen).
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        lcd_move(self.display(), position)
    }
}

impl SensorBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::press(self, key, seconds, stop)
    }

    /// A hand stays a second on each square, and waits a second before it lifts a piece (Ronco's
    /// interface waits half a second more around a castling).
    fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        if !occupied {
            Machine::run(self, HAND_PAUSE, stop)?;
        }
        Machine::set_square(self, square, occupied, seconds.max(HAND_PAUSE), stop)
    }

    fn display_text(&self) -> String {
        Machine::display_text(self)
    }

    fn display(&self) -> [u8; 4] {
        Machine::display(self)
    }

    /// The piece keys: F (queen), E (rook), D (bishop), C (knight).
    fn promotion_key(&self, role: Role) -> Key {
        match role {
            Role::Rook => Key::E5,
            Role::Bishop => Key::D4,
            Role::Knight => Key::C3,
            _ => Key::F6,
        }
    }

    /// INFO, 1, then 0 to the next page, INFO to close (Ronco's interface).
    fn promotion_pages(&self) -> Option<(&'static [Key], Key, Key)> {
        Some((&[Key::Info, Key::A1], Key::White, Key::Info))
    }

    /// The move on the LCD, its squares' LEDs lit on the board (Ronco's interface).
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let leds = self.leds();
        let m = lcd_move(self.display(), position)?;
        let lit = |s: Square| leds.duty(usize::from(s.rank()), usize::from(s.file())) > LIT;
        (lit(m.from()?) || lit(target(position, m))).then_some(m)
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
        if self.model.plays_on_board() {
            crate::brikett::play_on_board(self, position, m, stop)
        } else {
            self.type_move(position, m, stop)
        }
    }

    /// The machine plays the side to move: ENT on MM I, STA on the Mirage.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = if self.model.plays_on_board() {
            Key::Ent
        } else {
            Key::Info
        };
        self.press(key, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        if self.model.plays_on_board() {
            sensors::answer(self, position, longest, stop)
        } else {
            keypad::answer(self, position, longest, stop)
        }
    }
}

/// The machine switched on and set to `level` (Ronco's interfaces).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    m.set_level(level, stop)?;
    m.run(0.5, stop)?;
    Ok(m)
}

/// An MM I or a Mirage playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Mm1 {
    model: Model,
    fresh: Machine,
    level: String,
    follower: Follower<Machine>,
}

impl Mm1 {
    pub(crate) fn with_module(mut self, data: &[u8]) -> Self {
        self.fresh.io.module = Some(Arc::from(data));
        self
    }

    /// The machine from its set's ROM (`rom::load_set`), at `level` (its quickest if `level` is
    /// not one of its own): `0` to `9` for MM I; `a1` to `h8`, or `a8` to `d8` and a time (`b8
    /// 0005`), for the Mirage.
    pub fn new(model: Model, set: &[u8], level: &str) -> Mm1 {
        let level = if level_keys(model.levels(), level).is_some() {
            level.trim().to_ascii_lowercase()
        } else {
            first_level(model.levels()).to_string()
        };
        Mm1 {
            model,
            fresh: Machine::new(model, set),
            level,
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

impl Engine for Mm1 {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: as typed after LEV (`3`; the Mirage's `b8 0005`).
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") || level_keys(self.model.levels(), value).is_none() {
            return;
        }
        let level = value.trim().to_ascii_lowercase();
        if level != self.level {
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
