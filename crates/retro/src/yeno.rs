//! Yeno's 532 XL (1989), Ulf Rathsman's program on an R65C02 at 4 MHz. The hardware follows
//! MAME's driver (`src/mame/yeno/532xl.cpp`, BSD-3-Clause, copyright hap, thanks to Mr. Lars):
//!
//! - 8 KB of RAM, the 32 KB ROM at `$8000` (the program looks for an opening book module at
//!   `$4000`, which the machine has no slot for);
//! - an NMI every 8192 cycles (about 488 a second);
//! - a button board, its files selected by a low bit of the mux byte, read a high bit per
//!   pressed square with the keys of the lines the control latch selects;
//! - a LED on each square (a row a file) and seven beside the board, lit through the same
//!   selection;
//! - two 4-digit LCDs on an HD61603, fed a nibble at a time: the machine's move shows there,
//!   its squares' LEDs lit with it.
//!
//! The ROM is the user's own (`engines/retro/y532xl.zip` on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory, Pins};
use shakmaty::{Bitboard, File, Rank, Role, Square};

pub use crate::follow::Halt;
use crate::r65c02::{Board, Core, Lamps, Leds, Press, Ticker};

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Yeno532Xl,
}

/// The CPU clock: 4 MHz.
pub const CLOCK: u64 = 4_000_000;

impl Model {
    pub const ALL: [Model; 1] = [Model::Yeno532Xl];

    /// The MAME set, the name on the card (`y532xl.zip`).
    pub fn set(self) -> &'static str {
        "y532xl"
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        "532 XL 1989"
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The 32 KB at `$8000`, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x8000]> {
        crate::r65c02::image(&[(0, set)])
    }
}

/// How long a pressed square reads pressed (MAME's sensor board delay: 150 ms), in cycles.
const PRESSED: u64 = CLOCK * 150 / 1000;

/// The keys, as MAME's `IN.0` to `IN.2` ports: (port, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Option,
    ShowMove,
    Play,
    Level,
    /// New Game, Clear Board.
    NewGame,
    SetUp,
    MultiMove,
    Teach,
    /// 9, Take Back.
    Nine,
    /// 0, Forward.
    Zero,
    /// A, 1, Pawn.
    Pawn,
    /// B, 2, Knight.
    Knight,
    /// C, 3, Bishop.
    Bishop,
    /// D, 4, Rook.
    Rook,
    /// E, 5, Queen.
    Queen,
    /// F, 6, King.
    King,
    /// G, 7, Black.
    Black,
    /// H, 8, White.
    White,
}

impl Key {
    fn port_bit(self) -> (usize, u8) {
        match self {
            Key::Option => (0, 0x40),
            Key::ShowMove => (0, 0x80),
            Key::Play => (1, 0x01),
            Key::Level => (1, 0x02),
            Key::NewGame => (1, 0x04),
            Key::SetUp => (1, 0x08),
            Key::MultiMove => (1, 0x10),
            Key::Teach => (1, 0x20),
            Key::Nine => (1, 0x40),
            Key::Zero => (1, 0x80),
            Key::Pawn => (2, 0x01),
            Key::Knight => (2, 0x02),
            Key::Bishop => (2, 0x04),
            Key::Rook => (2, 0x08),
            Key::Queen => (2, 0x10),
            Key::King => (2, 0x20),
            Key::Black => (2, 0x40),
            Key::White => (2, 0x80),
        }
    }

    /// The key of a number, 1 to 10 (10 on the 0 key).
    pub fn number(n: u8) -> Key {
        match n {
            0 | 10.. => Key::Zero,
            9 => Key::Nine,
            _ => [
                Key::Pawn,
                Key::Knight,
                Key::Bishop,
                Key::Rook,
                Key::Queen,
                Key::King,
                Key::Black,
                Key::White,
            ][usize::from(n - 1) & 7],
        }
    }
}

/// The HD61603 LCD driver, as MAME has it (`hd61603.cpp`): commands of four nibbles that write
/// a byte or a bit of its 64 segments, or blank them.
#[derive(Clone, Copy, Debug, Default)]
struct Hd61603 {
    data: u16,
    count: u8,
    ram: u64,
    blank: bool,
}

impl Hd61603 {
    fn write(&mut self, nibble: u8) {
        // A lone nibble 0xC to 0xF is a no-op command.
        if self.count == 0 && nibble & 0x0c == 0x0c {
            return;
        }
        self.data = self.data << 4 | u16::from(nibble & 0x0f);
        self.count = (self.count + 1) & 3;
        if self.count != 0 {
            return;
        }
        match self.data >> 14 {
            0 => {
                let shift = (self.data >> 8 & 7) * 8;
                let byte = (self.data as u8).reverse_bits();
                self.ram = (self.ram & !(0xff << shift)) | u64::from(byte) << shift;
            }
            1 => {
                let mask = 1u64 << (self.data & 0x3f);
                if self.data & 0x2000 != 0 {
                    self.ram |= mask;
                } else {
                    self.ram &= !mask;
                }
            }
            2 => self.blank = self.data & 4 != 0,
            _ => {}
        }
    }

    /// Digit `n` (0 to 7: MAME's `digit0` to `digit7`), as 7-segment patterns (bit 0 segment a
    /// … bit 6 g, bit 7 the dot).
    fn digit(&self, n: usize) -> u8 {
        if self.blank {
            return 0;
        }
        let d = (self.ram >> (8 * (n & 7))) as u8;
        let bit = |b: u8| (d >> b) & 1;
        let digit = bit(7) << 7
            | bit(3) << 6
            | bit(2) << 5
            | bit(4) << 4
            | bit(5) << 3
            | bit(6) << 2
            | bit(0) << 1
            | bit(1);
        if n & 3 == 0 { digit & 0x7f } else { digit }
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    /// The board's files selected (a low bit each), the LCD's data nibble.
    mux: u8,
    leds: u8,
    /// The 74259 latch: key lines (bits 0 to 2, low), the side LEDs (bit 0, low), the
    /// speaker, and the LCD's write strobe (bit 7).
    control: u8,
    keys: [u8; 3],
    pressed: Press,
    lcd: Hd61603,
    lamps: Lamps,
    now: u64,
}

impl Io {
    /// The keys of the selected lines and the pressed squares of the selected files: a high bit
    /// per rank (bit 0 the first).
    fn input(&self) -> u8 {
        let mut data = 0;
        for line in 0..3 {
            if self.control & (1 << line) == 0 {
                data |= self.keys[line];
            }
        }
        for file in 0..8u32 {
            if self.mux & (1 << file) == 0 {
                data |= self.pressed.file(file);
            }
        }
        data
    }

    fn drive_lamps(&mut self) {
        let select = !(u16::from(self.control) << 8 | u16::from(self.mux)) & 0x1ff;
        self.lamps.drive(self.now, select, self.leds);
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        if address >= 0x8000 {
            return mem.rom[usize::from(address) & 0x7fff];
        }
        if address < 0x2000 {
            return mem.ram[usize::from(address) & 0x1fff];
        }
        if address == 0x2100 {
            return self.input();
        }
        0
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        if address < 0x2000 {
            mem.ram[usize::from(address) & 0x1fff] = value;
            return;
        }
        match address {
            0x2000 => {
                self.mux = value;
                self.drive_lamps();
            }
            0x2080 => {
                self.leds = value;
                self.drive_lamps();
            }
            0x2180..=0x2187 => {
                let before = self.control;
                let bit = 1u8 << (address & 7);
                if value & 1 != 0 {
                    self.control |= bit;
                } else {
                    self.control &= !bit;
                }
                self.drive_lamps();
                if !before & self.control & 0x80 != 0 {
                    self.lcd.write(self.mux & 0x0f);
                }
            }
            _ => {}
        }
    }
}

impl Board for Io {
    fn set_now(&mut self, now: u64) {
        self.now = now;
    }

    fn set_interrupt(&mut self, pins: &mut Pins, on: bool) {
        pins.set_nmi(on);
    }

    fn next_event(&self) -> u64 {
        self.pressed.next_event()
    }

    fn service(&mut self, now: u64) {
        self.pressed.service(now);
    }
}

/// A 532 XL, its time counted in its own cycles.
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
    /// The machine switched on for the first time (its memory blank), from its set's ROM
    /// (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let mut mem = Memory::new(model.image(set), 0x2000);
        mem.map.ram(0x0000, 0x1fff, usize::from);
        mem.map.rom(0x8000, 0xffff, |a| usize::from(a & 0x7fff));
        let io = Io {
            mux: 0xff,
            leds: 0,
            control: 0xff,
            keys: [0; 3],
            pressed: Press::default(),
            lcd: Hd61603::default(),
            lamps: Lamps::default(),
            now: 0,
        };
        // The NMI: a pulse every 8192 cycles.
        Machine {
            model,
            core: Core::new(mem, io, CLOCK, Ticker::new(0x2000, 1, 1)),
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
        let (port, bit) = key.port_bit();
        self.core.board().keys[port % 3] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board().keys[port % 3] &= !bit;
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
        self.core.board().pressed = Press {
            square: Some(square),
            until,
        };
        self.run(seconds, stop)
    }

    /// The LEDs since the last look: a row a file (8 the side LEDs), a column a rank.
    pub fn leds(&mut self) -> Leds {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        self.core.board().lamps.take(since, now)
    }

    /// The LCDs' eight digits as 7-segment patterns (bit 0 segment a … bit 6 g, bit 7 the
    /// dot): MAME's `digit0` to `digit7`.
    pub fn lcd(&mut self) -> [u8; 8] {
        let lcd = self.core.board().lcd;
        std::array::from_fn(|n| lcd.digit(n))
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::r65c02::{self, FINGER, Sensory};

/// An LED on for this share of a look is lit.
const LIT: f32 = 0.03;
/// A short press, as Ronco's interface presses keys while setting a level.
const TAP: f64 = 0.5;
/// The files a to h and the ranks 1 to 8 on the LCD.
const FILES: [u8; 8] = [0x77, 0x7c, 0x39, 0x5e, 0x79, 0x71, 0x3d, 0x76];
const RANKS: [u8; 8] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f];
/// `P` in the first digit: the promotion's piece shown in the fourth.
const PROMOTING: u8 = 0x73;
/// The first character of the time levels' name (`TI`).
const TIME_LEVELS: u8 = 0x31;

/// The square a letter and a digit of the LCD show.
fn square_shown(file: u8, rank: u8) -> Option<Square> {
    let f = FILES.iter().position(|&d| d == file & 0x7f)?;
    let r = RANKS.iter().position(|&d| d == rank & 0x7f)?;
    Some(Square::from_coords(
        File::new(f as u32),
        Rank::new(r as u32),
    ))
}

/// A level of Randy's table, `TI n` (n from 1 to 10): its number.
fn level_number(level: &str) -> Option<u8> {
    let level = level.trim().to_ascii_uppercase();
    let n: u8 = level.strip_prefix("TI")?.trim().parse().ok()?;
    (1..=10).contains(&n).then_some(n)
}

impl Machine {
    /// Sets a time level (`TI 1` to `TI 10`) as Ronco's interface does: Level until the LCD
    /// shows the time levels, the level's number, Play.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(n) = level_number(level) else {
            return Ok(());
        };
        for _ in 0..8 {
            self.press(Key::Level, TAP, stop)?;
            if self.lcd()[3] == TIME_LEVELS {
                break;
            }
        }
        self.press(Key::number(n), TAP, stop)?;
        self.press(Key::Play, TAP, stop)
    }
}

impl Sensory for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    fn magnets(&self) -> bool {
        false
    }

    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::press_square(self, square, seconds, stop)
    }

    fn set_square(
        &mut self,
        _square: Square,
        _occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.run(seconds, stop)
    }

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = match role {
            Role::Rook => Key::Rook,
            Role::Bishop => Key::Bishop,
            Role::Knight => Key::Knight,
            _ => Key::Queen,
        };
        self.press(key, FINGER, stop)
    }

    /// The squares lit that the LCD shows too (the move's, its first two digits and its last
    /// two), or any lit while it shows a promotion (Ronco's interface).
    fn look(&mut self) -> Bitboard {
        let leds = self.leds();
        let d = self.lcd();
        let promoting = d[7] & 0x7f == PROMOTING;
        let shown: Bitboard = [square_shown(d[7], d[6]), square_shown(d[5], d[4])]
            .into_iter()
            .flatten()
            .collect();
        let mut lit = Bitboard::EMPTY;
        for f in 0..8usize {
            for r in 0..8usize {
                if leds.duty(f, r) > LIT {
                    let square = Square::from_coords(File::new(f as u32), Rank::new(r as u32));
                    if promoting || shown.contains(square) {
                        lit.add(square);
                    }
                }
            }
        }
        lit
    }

    /// `P` and the piece's letter on the LCD (Ronco's interface).
    fn promotion(&mut self, _to: Square) -> Option<Role> {
        let d = self.lcd();
        if d[7] & 0x7f != PROMOTING {
            return None;
        }
        match d[4] & 0x7f {
            0x67 => Some(Role::Queen),
            0x50 => Some(Role::Rook),
            0x7c => Some(Role::Bishop),
            0x54 => Some(Role::Knight),
            _ => None,
        }
    }

    /// A pawn taken en passant is taken off the board unseen (Ronco's interface).
    fn presses_taken_pawn(&self) -> bool {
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
        r65c02::play(self, position, m, stop)
    }

    /// Play: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Play, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        r65c02::answer(self, position, longest, stop)
    }
}

/// The machine switched on, its game new and set to `level` (Ronco's interface: New Game when
/// the LCD does not show the starting display, the level always set).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    if m.lcd()[7] != 0x3f {
        m.press(Key::NewGame, FINGER, stop)?;
        m.run(1.0, stop)?;
    }
    m.set_level(level, stop)?;
    m.run(1.0, stop)?;
    Ok(m)
}

/// The 532 XL playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Yeno {
    model: Model,
    fresh: Machine,
    /// `TI 1` to `TI 10`.
    level: String,
    follower: Follower<Machine>,
}

impl Yeno {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: a time level, `TI 1`
    /// (5 s a move) to `TI 10`.
    pub fn new(model: Model, set: &[u8], level: &str) -> Yeno {
        let n = level_number(level).unwrap_or(1);
        Yeno {
            model,
            fresh: Machine::new(model, set),
            level: format!("TI {n}"),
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

impl Engine for Yeno {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: a time level, `TI 1` to `TI 10`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(n) = level_number(value) {
            let level = format!("TI {n}");
            if level != self.level {
                self.level = level;
                self.follower.clear();
            }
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
