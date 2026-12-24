//! Newcrest and CXG's Sphinx 40 (1987): Mark Taylor's Cyrus 68K, with advice from David Levy,
//! on a 68000. The hardware follows MAME's driver (`src/mame/newcrest/sphinx40.cpp`,
//! BSD-3-Clause, copyright hap, thanks to Berger):
//!
//! - a 68000 at 8 MHz, 64 KB of ROM at 0, 128 KB of RAM, 2 KB of battery-backed RAM (its
//!   settings: the level among them);
//! - an interrupt at level 4, 1953 times a second, held until acknowledged;
//! - a 6821 PIA whose port A selects ranks of the magnet board and rows of its LEDs (an LED on
//!   each square), port B the LEDs of the rows selected (both active low);
//! - twenty keys read four lines at a time;
//! - an HD61603 LCD driver for two displays of four digits.
//!
//! The ROMs are the user's own (`engines/retro/sphinx40.zip` on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use m68k::{IackResponse, Processor, Size};
use shakmaty::{Bitboard, File, Rank, Square};

use crate::bus68k::{self, Bus68k, Io68k, Matrix, Pins};
pub use crate::follow::Halt;

/// The machines of the driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Sphinx40,
}

impl Model {
    pub const ALL: [Model; 1] = [Model::Sphinx40];

    /// The MAME set, the name on the card (`sphinx40.zip`).
    pub fn set(self) -> &'static str {
        "sphinx40"
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        "Sphinx 40 1987"
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The CPU clock.
    pub fn clock(self) -> u64 {
        8_000_000
    }

    /// The 64 KB the CPU reads, from the set's two ROMs (even and odd bytes).
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        let (even, odd) = set.split_at(set.len() / 2);
        crate::mephisto68k::interleave(even, odd)
    }
}

/// The keys, as MAME's `IN.0` to `IN.3` ports: (port, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Clock,
    Move,
    Level,
    Function,
    Hint,
    Rook,
    Black,
    Forwards,
    WhatIf,
    Bishop,
    Knight,
    Sound,
    Backwards,
    Analysis,
    Pawn,
    King,
    White,
    SetUp,
    NewGame,
    Queen,
}

impl Key {
    fn port_bit(self) -> (usize, u8) {
        match self {
            Key::Clock => (0, 0x01),
            Key::Move => (0, 0x02),
            Key::Level => (0, 0x04),
            Key::Function => (0, 0x08),
            Key::Hint => (0, 0x10),
            Key::Rook => (1, 0x01),
            Key::Black => (1, 0x02),
            Key::Forwards => (1, 0x04),
            Key::WhatIf => (1, 0x08),
            Key::Bishop => (1, 0x10),
            Key::Knight => (2, 0x01),
            Key::Sound => (2, 0x02),
            Key::Backwards => (2, 0x04),
            Key::Analysis => (2, 0x08),
            Key::Pawn => (2, 0x10),
            Key::King => (3, 0x01),
            Key::White => (3, 0x02),
            Key::SetUp => (3, 0x04),
            Key::NewGame => (3, 0x08),
            Key::Queen => (3, 0x10),
        }
    }
}

/// A 6821 PIA's registers, as the program uses them (no handshakes, no interrupts).
#[derive(Clone, Copy, Debug, Default)]
struct Pia {
    out: [u8; 2],
    ddr: [u8; 2],
    control: [u8; 2],
}

impl Pia {
    /// The pins of port `p` as written: inputs read high.
    fn port(&self, p: usize) -> u8 {
        (self.out[p] & self.ddr[p]) | !self.ddr[p]
    }
}

/// The memories: the ROM, the RAM.
#[derive(Clone)]
struct Memory {
    rom: Arc<[u8; 0x1_0000]>,
    ram: Box<[u8; 0x2_0000]>,
}

impl Memory {
    /// The CPU's bus: the ROM at 0, the RAM at `$100000`, the I/O.
    fn bus<'a>(&'a mut self, pins: &'a mut Pins, io: &'a mut Io) -> Bus68k<'a> {
        Bus68k::new(0xff_ffff, pins, io)
            .rom(0, &self.rom[..], 0)
            .ram(0x10_0000, &mut self.ram[..], 0)
    }
}

/// The I/O.
#[derive(Clone)]
struct Io {
    /// The battery-backed RAM: the odd bytes of `$400000` to `$400FFF`.
    nvram: Box<[u8; 0x800]>,
    pia: Pia,
    /// The keys' lines selected.
    key_mux: u8,
    keys: [u8; 4],
    occupied: Bitboard,
    /// The HD61603: its command being written (four nibbles), its segments.
    lcd_command: u16,
    lcd_count: u8,
    lcd: u64,
    lcd_blank: bool,
    matrix: Matrix,
    /// The cycle the slice started at, and the cycles run in it.
    base: u64,
    elapsed: u32,
}

impl Io {
    /// The board's ranks selected (a bit each) and the LEDs lit on them.
    fn settle(&mut self) {
        let rows = u16::from(!self.pia.port(0));
        let leds = !self.pia.port(1);
        let now = self.base + u64::from(self.elapsed);
        self.matrix.settle(now, rows, leds, 0);
    }

    /// The ranks selected, a set bit per piece (file a in bit 7).
    fn board(&self) -> u8 {
        let rows = !self.pia.port(0);
        (0..8)
            .filter(|&rank| rows & (1 << rank) != 0)
            .fold(0, |data, rank| {
                data | ((self.occupied.0 >> (8 * rank)) as u8).reverse_bits()
            })
    }

    fn panel(&self) -> u8 {
        let data = (0..4)
            .filter(|&line| self.key_mux & (1 << line) != 0)
            .fold(0, |data, line| data | self.keys[line]);
        !data & 0x1f
    }

    /// MAME's `hd61603_device::data_w`: a command of four nibbles.
    fn lcd_write(&mut self, data: u8) {
        if self.lcd_count == 0 && data & 0xc == 0xc {
            return;
        }
        self.lcd_command = self.lcd_command << 4 | u16::from(data & 0xf);
        self.lcd_count = (self.lcd_count + 1) & 3;
        if self.lcd_count != 0 {
            return;
        }
        let c = self.lcd_command;
        match c >> 14 {
            0 => {
                let shift = u64::from(c >> 8 & 7) * 8;
                let digit = (c as u8).reverse_bits();
                self.lcd = self.lcd & !(0xff << shift) | u64::from(digit) << shift;
            }
            1 => {
                let mask = 1u64 << (c & 0x3f);
                self.lcd = if c & 0x2000 != 0 {
                    self.lcd | mask
                } else {
                    self.lcd & !mask
                };
            }
            2 => self.lcd_blank = c & 4 != 0,
            _ => {}
        }
    }

    fn read_io(&mut self, a: u32) -> u8 {
        match a {
            0x70_fcf1 => self.board(),
            0x70_fd71 => self.panel(),
            0x70_fff0..=0x70_fff7 if a & 1 == 0 => {
                let reg = (a >> 1 & 3) as usize;
                let p = reg / 2;
                if reg & 1 != 0 {
                    self.pia.control[p]
                } else if self.pia.control[p] & 4 != 0 {
                    self.pia.port(p)
                } else {
                    self.pia.ddr[p]
                }
            }
            _ => 0,
        }
    }

    fn write_io(&mut self, a: u32, value: u8) {
        match a {
            0x70_fdb1 => self.key_mux = !value & 0xf,
            0x70_fde0 => self.lcd_write(value),
            0x70_fff0..=0x70_fff7 if a & 1 == 0 => {
                let reg = (a >> 1 & 3) as usize;
                let p = reg / 2;
                self.settle();
                if reg & 1 != 0 {
                    self.pia.control[p] = value & 0x3f;
                } else if self.pia.control[p] & 4 != 0 {
                    self.pia.out[p] = value;
                } else {
                    self.pia.ddr[p] = value;
                }
            }
            _ => {}
        }
    }
}

impl Io68k for Io {
    fn read(&mut self, pins: &mut Pins, a: u32, size: Size) -> u32 {
        self.elapsed = pins.elapsed;
        let mut value = 0;
        for k in 0..size.bytes() {
            let a = a.wrapping_add(k);
            let byte = if a.wrapping_sub(0x40_0000) < 0x1000 {
                if a & 1 != 0 {
                    self.nvram[(a as usize >> 1) & 0x7ff]
                } else {
                    0
                }
            } else {
                self.read_io(a)
            };
            value = value << 8 | u32::from(byte);
        }
        value
    }

    fn write(&mut self, pins: &mut Pins, a: u32, size: Size, value: u32) {
        self.elapsed = pins.elapsed;
        let n = size.bytes();
        for k in 0..n {
            let a = a.wrapping_add(k);
            let byte = (value >> (8 * (n - 1 - k))) as u8;
            if a.wrapping_sub(0x40_0000) < 0x1000 {
                if a & 1 != 0 {
                    self.nvram[(a as usize >> 1) & 0x7ff] = byte;
                }
            } else {
                self.write_io(a, byte);
            }
        }
    }

    /// The interrupt is held until acknowledged (MAME's `irq4_line_hold`).
    fn iack(&mut self, pins: &mut Pins, _level: u8) -> IackResponse {
        pins.ipl = 0;
        IackResponse::Autovector
    }
}

/// A Sphinx 40, its time counted in its CPU's cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Processor,
    mem: Memory,
    /// The interrupt at level 4, held until acknowledged.
    pins: Pins,
    io: Io,
    cycles: u64,
    next_tick: u64,
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("model", &self.model)
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

/// Cycles between two interrupts: 8 MHz / 4096.
const TICK: u64 = 0x1000;
/// An LED off for longer than this has gone off.
const GAP_MS: u64 = 50;

impl Machine {
    /// The machine switched on for the first time (its memory blank), its pieces in the
    /// starting position (`image`: [`Model::image`]).
    pub fn new(model: Model, image: &[u8]) -> Machine {
        let mut mem = Memory {
            rom: bus68k::rom(image, 0),
            ram: bus68k::zeroed(),
        };
        let mut pins = Pins::default();
        let mut io = Io {
            nvram: bus68k::zeroed(),
            pia: Pia::default(),
            key_mux: 0,
            keys: [0; 4],
            occupied: Bitboard::from_rank(Rank::First)
                | Bitboard::from_rank(Rank::Second)
                | Bitboard::from_rank(Rank::Seventh)
                | Bitboard::from_rank(Rank::Eighth),
            lcd_command: 0,
            lcd_count: 0,
            lcd: 0,
            lcd_blank: false,
            matrix: Matrix::new(model.clock() * GAP_MS / 1000),
            base: 0,
            elapsed: 0,
        };
        let mut cpu = Processor::new(m68k::Model::M68000);
        cpu.reset(&mut mem.bus(&mut pins, &mut io));
        Machine {
            model,
            cpu,
            mem,
            pins,
            io,
            cycles: 0,
            next_tick: TICK,
        }
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cycles as f64 / self.model.clock() as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cycles + (seconds * self.model.clock() as f64) as u64;
        while self.cycles < end {
            let now = self.cycles;
            if now >= self.next_tick {
                self.pins.ipl = 4;
                self.next_tick += TICK;
            }
            let deadline = end.min(self.next_tick);
            self.io.base = now;
            let bus = &mut self.mem.bus(&mut self.pins, &mut self.io);
            let used = bus68k::run_slice(&mut self.cpu, bus, (deadline - now).max(1) as u32);
            self.cycles += u64::from(used);
            if bus68k::halted(&self.cpu) {
                return Err(Halt::Crashed);
            }
            if stop() {
                return Err(Halt::Stopped);
            }
        }
        Ok(())
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (port, bit) = key.port_bit();
        self.io.keys[port] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io.keys[port] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Lifts the piece on `square` (or puts one there), then waits `seconds`.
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

    /// The battery-backed RAM's byte `index` (MAME's `nvram` share).
    pub fn nvram(&self, index: usize) -> u8 {
        self.io.nvram[index & 0x7ff]
    }

    /// The LCD's eight digits as 7-segment patterns: the left display's then the right's.
    pub fn digits(&self) -> [u8; 8] {
        let lcd = if self.io.lcd_blank { 0 } else { self.io.lcd };
        [0, 1, 2, 3, 4, 5, 6, 7].map(|i| (lcd >> (8 * i)) as u8 & 0x7f)
    }

    /// The LEDs since the last look.
    pub fn leds(&mut self) -> Leds {
        self.io.base = self.cycles;
        self.io.elapsed = 0;
        self.io.settle();
        Leds {
            look: self.io.matrix.look(self.cycles),
        }
    }
}

/// The LEDs over a look.
#[derive(Clone, Debug)]
pub struct Leds {
    look: bus68k::Look,
}

impl Leds {
    /// The LED of rank `rank` and `bit` (file a in bit 7) was on all through the look.
    pub fn steady(&self, rank: usize, bit: usize) -> bool {
        self.look.steady[(rank * 8 + bit) & 127]
    }

    /// The share of the look the LED of `rank` and `bit` was on.
    pub fn duty(&self, rank: usize, bit: usize) -> f32 {
        self.look.duty[(rank * 8 + bit) & 127]
    }

    /// The squares lit all through the look (a king in check flashes).
    pub fn squares(&self) -> Bitboard {
        let mut lit = Bitboard::EMPTY;
        for rank in 0..8 {
            for bit in 0..8 {
                if self.steady(rank, bit) {
                    lit.add(Square::from_coords(
                        File::new(7 - bit as u32),
                        Rank::new(rank as u32),
                    ));
                }
            }
        }
        lit
    }

    /// `square`'s LED was on during the look.
    fn shows(&self, square: Square) -> bool {
        self.duty(usize::from(square.rank()), 7 - usize::from(square.file())) > GHOST_DUTY
    }
}

/// An LED on for less than this share of a look is a ghost.
const GHOST_DUTY: f32 = 0.01;

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};
use crate::mephisto::Key as MephistoKey;
use crate::sensors::{self, SensorBoard};

/// How long a finger stays on a key while a level is set (Ronco's interface).
const TAP: f64 = 0.25;
/// The levels: 1 to 16, and 17 (analysis).
const LEVELS: u8 = 17;

impl Machine {
    /// Sets the level (1 to 17): Level until the battery-backed RAM's byte 1 reads 0 (the
    /// level's page), Forwards or Backwards from the level shown (byte 3, from 0), Clock
    /// (Ronco's interface).
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        for _ in 0..8 {
            self.press(Key::Level, TAP, stop)?;
            if self.nvram(1) == 0 {
                break;
            }
        }
        let shown = i32::from(self.nvram(3)) + 1;
        let mut n = i32::from(level) - shown;
        let half = i32::from(LEVELS) / 2;
        if n > half {
            n -= i32::from(LEVELS);
        } else if n < -half {
            n += i32::from(LEVELS);
        }
        let key = if n > 0 { Key::Forwards } else { Key::Backwards };
        for _ in 0..n.unsigned_abs() {
            self.press(key, TAP, stop)?;
        }
        self.press(Key::Clock, TAP, stop)
    }

    /// The level set (1 to 17), from the battery-backed RAM.
    pub fn level(&self) -> u8 {
        self.nvram(3) + 1
    }

    fn piece_key(role: Role) -> Key {
        match role {
            Role::Rook => Key::Rook,
            Role::Bishop => Key::Bishop,
            Role::Knight => Key::Knight,
            _ => Key::Queen,
        }
    }
}

impl SensorBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The piece keys of a promotion; the others are not needed.
    fn press(
        &mut self,
        key: MephistoKey,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let role = match key {
            MephistoKey::F6 => Role::Queen,
            MephistoKey::E5 => Role::Rook,
            MephistoKey::D4 => Role::Bishop,
            MephistoKey::C3 => Role::Knight,
            _ => return Machine::run(self, seconds, stop),
        };
        Machine::press(self, Machine::piece_key(role), seconds, stop)
    }

    fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::set_square(self, square, occupied, seconds, stop)
    }

    fn display_text(&self) -> String {
        String::new()
    }

    fn display(&self) -> [u8; 4] {
        [0; 4]
    }

    fn promotion_key(&self, role: Role) -> MephistoKey {
        match role {
            Role::Rook => MephistoKey::E5,
            Role::Bishop => MephistoKey::D4,
            Role::Knight => MephistoKey::C3,
            _ => MephistoKey::F6,
        }
    }

    fn promotion_pages(&self) -> Option<(&'static [MephistoKey], MephistoKey, MephistoKey)> {
        None
    }

    /// Two squares lit: a piece of the side to move and where it goes.
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let lit = self.leds().squares();
        let from = (lit & position.us()).single_square()?;
        let to = (lit & !Bitboard::from_square(from)).single_square()?;
        move_from_to(position, from, to, None)
    }

    /// The piece keys, one after the other: the square's LED lights for the promoted piece's
    /// (Ronco's interface).
    fn promotion_after(
        &mut self,
        to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        for role in [Role::Queen, Role::Knight, Role::Bishop, Role::Rook] {
            self.leds();
            Machine::press(self, Machine::piece_key(role), 0.5, stop)?;
            for _ in 0..5 {
                Machine::run(self, 0.1, stop)?;
                if self.leds().shows(to) {
                    return Ok(Some(role));
                }
            }
        }
        Ok(None)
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
        sensors::play(self, position, m, stop)
    }

    /// Move: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::press(self, Key::Move, 0.6, stop)?;
        Machine::run(self, 1.0, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        sensors::answer(self, position, longest, stop)
    }
}

/// The machine switched on (until its display lights), New Game pressed, and set to `level`
/// (Ronco's interface).
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    for _ in 0..20 {
        if m.digits()[4] != 0 {
            break;
        }
        m.run(0.5, stop)?;
    }
    m.press(Key::NewGame, 1.0, stop)?;
    m.run(1.0, stop)?;
    if m.level() != level {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// The Sphinx 40 playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Sphinx40 {
    model: Model,
    fresh: Machine,
    /// 1 to 16.
    level: u8,
    follower: Follower<Machine>,
}

impl Sphinx40 {
    /// The machine from its MAME set's ROMs in order (`rom::load_set`, made into its memory by
    /// [`Model::image`]), at `level`: `1` (5 s a move) to `16`.
    pub fn new(model: Model, set: &[u8], level: &str) -> Sphinx40 {
        Sphinx40 {
            model,
            fresh: Machine::new(model, &model.image(set)),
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

/// A level of the table: `1` to `16`.
fn parse_level(level: &str) -> Option<u8> {
    level
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|l| (1..LEVELS).contains(l))
}

impl Engine for Sphinx40 {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `1` (5 s a move) to `16`.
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
