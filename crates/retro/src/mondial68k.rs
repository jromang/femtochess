//! Hegener + Glaser's Mephisto Mondial 68000XL (1988), made for the American market: Richard
//! Lang's Dallas program on a board of buttons. The hardware follows MAME's driver
//! (`src/mame/hegenerglaser/mondial68k.cpp`, and the PCF2112 of
//! `src/devices/video/pcf2100.cpp`; BSD-3-Clause, copyright Sandro Ronco, hap):
//!
//! - a 68000 at 12 MHz, the program's two 32 KB ROMs interleaved (even and odd bytes) at 0,
//!   16 KB of RAM at `$C00000`;
//! - an interrupt at level 6, 128 times a second, held until acknowledged;
//! - a board of buttons: the program selects ranks (a low bit each, the same byte driving the
//!   LEDs) and reads a high bit for each square pressed, with the keys of the rows it selects;
//! - sixteen LEDs beside the board, one per file and one per rank;
//! - a 4-digit LCD behind a PCF2112 driver, fed bit by bit through a 74HC259 latch.
//!
//! The ROMs come from MAME's set (`engines/retro/mondl68k.zip`), never from this repository.

use std::sync::Arc;
use std::time::Duration;

use m68k::m68000::Cpu;
use m68k::{Bus, BusFault, FunctionCode, IackResponse, Size};
use shakmaty::{Bitboard, Square};

pub use crate::follow::Halt;
use crate::mephisto::{Key, segment_char};
use crate::run68k::{Board68k, Leds, Timebase, load, store};

/// The CPU clock: 12 MHz.
pub const CLOCK: u64 = 12_000_000;

/// The machine, by its MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Mondl68k,
}

impl Model {
    pub const ALL: [Model; 1] = [Model::Mondl68k];

    /// The MAME set, the name on the card (`mondl68k.zip`).
    pub fn set(self) -> &'static str {
        "mondl68k"
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        "Mondial 68000XL 1988"
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The 64 KB the CPU reads, from the set's two ROMs in order (`rom::load_set`): the even
    /// bytes', then the odd bytes'.
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        let (even, odd) = set.split_at(set.len() / 2);
        crate::mephisto68k::interleave(even, odd)
    }
}

/// The keys: (row, bit), the row chosen by a low bit of the input selection.
fn row_bit(key: Key) -> (usize, u8) {
    match key {
        Key::A1 => (0, 0x01),
        Key::E5 => (0, 0x02),
        Key::Black => (0, 0x04),
        Key::Lev => (0, 0x08),
        Key::B2 => (1, 0x01),
        Key::F6 => (1, 0x02),
        Key::White => (1, 0x04),
        Key::Mem => (1, 0x08),
        Key::C3 => (2, 0x01),
        Key::G7 => (2, 0x02),
        Key::Info => (2, 0x04),
        Key::Cl => (2, 0x08),
        Key::D4 => (3, 0x01),
        Key::H8 => (3, 0x02),
        Key::Pos => (3, 0x04),
        Key::Ent => (3, 0x08),
    }
}

/// The PCF2112 LCD driver: 32 segments shifted in serially while DLEN is high (after a
/// leading 0), loaded into the output latch by a clock pulse once DLEN is low.
#[derive(Clone, Debug, Default)]
struct Pcf2112 {
    shift: u64,
    count: u32,
    clb: bool,
    data: bool,
    dlen: bool,
    segments: u32,
}

impl Pcf2112 {
    fn clb(&mut self, state: bool) {
        let rise = state && !self.clb;
        self.clb = state;
        if !rise {
            return;
        }
        if self.dlen {
            if (self.data && self.count == 0) || self.count > 34 {
                return;
            }
            self.shift |= u64::from(self.data) << self.count;
            self.count += 1;
        } else {
            // The load bit selects the one backplane's latch.
            if self.count == 34 && self.shift & (1 << 33) != 0 {
                self.segments = (self.shift >> 1) as u32;
            }
            self.shift = 0;
            self.count = 0;
        }
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    /// The program's two ROMs, interleaved.
    rom: Arc<[u8]>,
    ram: Box<[u8; 0x4000]>,
    /// The 74HC259 latch's outputs (bits 0 to 2: the LCD driver's clock, data and DLEN).
    latch: u8,
    lcd: Pcf2112,
    /// Key rows (bits 0 to 3, a low bit selects), the LEDs' row (bit 6 files, bit 7 ranks).
    input_mux: u8,
    /// The board's ranks (a low bit selects), the LEDs (a low bit lights).
    board_mux: u8,
    /// The squares pressed.
    pressed: Bitboard,
    /// Keys held down, by row.
    keys: [u8; 4],
    /// LEDs seen at the looks: the files' in the first byte, the ranks' in the second.
    lit: Leds,
    /// The interrupt, until acknowledged.
    irq: bool,
}

impl Io {
    /// The keys of the selected rows and the squares pressed on the selected ranks, a high bit
    /// each.
    fn inputs(&self) -> u8 {
        let mut data = 0;
        for (row, keys) in self.keys.iter().enumerate() {
            if self.input_mux & (1 << row) == 0 {
                data |= keys;
            }
        }
        for rank in 0..8 {
            if self.board_mux & (1 << rank) == 0 {
                data |= (self.pressed.0 >> (8 * rank)) as u8;
            }
        }
        data
    }

    fn write_latch(&mut self, output: u32, state: bool) {
        let bit = 1 << output;
        if state {
            self.latch |= bit;
        } else {
            self.latch &= !bit;
        }
        match output {
            0 => self.lcd.clb(state),
            1 => self.lcd.data = state,
            2 => self.lcd.dlen = state,
            _ => {}
        }
    }

    fn read_io(&self, a: u32) -> u8 {
        match a {
            0x80_0000 => self.inputs(),
            _ => 0,
        }
    }

    fn write_io(&mut self, a: u32, data: u8) {
        match a {
            0x82_0000..=0x82_000f if a & 1 == 0 => self.write_latch((a >> 1) & 7, data & 1 != 0),
            0x84_0000 => self.input_mux = data,
            0x86_0000 => self.board_mux = data,
            _ => {}
        }
    }
}

impl Bus for Io {
    #[inline]
    fn read(&mut self, address: u32, size: Size, _fc: FunctionCode) -> Result<u32, BusFault> {
        let a = address & 0xff_ffff;
        if let Some(v) = load(&self.rom, a as usize, size) {
            return Ok(v);
        }
        if let Some(v) = load(&self.ram[..], a.wrapping_sub(0xc0_0000) as usize, size) {
            return Ok(v);
        }
        Ok(match size {
            Size::Byte => u32::from(self.read_io(a)),
            _ => u32::from(self.read_io(a)) << 8 | u32::from(self.read_io(a + 1)),
        })
    }

    #[inline]
    fn write(
        &mut self,
        address: u32,
        size: Size,
        value: u32,
        _fc: FunctionCode,
    ) -> Result<(), BusFault> {
        let a = address & 0xff_ffff;
        if store(
            &mut self.ram[..],
            a.wrapping_sub(0xc0_0000) as usize,
            size,
            value,
        ) {
            return Ok(());
        }
        match size {
            Size::Byte => self.write_io(a, value as u8),
            _ => {
                self.write_io(a, (value >> 8) as u8);
                self.write_io(a + 1, value as u8);
            }
        }
        Ok(())
    }

    /// The interrupt is acknowledged: the line drops (MAME's `irq6_line_hold`).
    fn iack(&mut self, _level: u8) -> IackResponse {
        self.irq = false;
        IackResponse::Autovector
    }
}

impl Board68k for Io {
    fn irq(&self) -> bool {
        self.irq
    }

    fn raise_irq(&mut self) {
        self.irq = true;
    }

    /// The LEDs lit now: the row bits of the input selection, a low bit of the board's.
    fn sample(&mut self) {
        let on = u64::from(!self.board_mux);
        let files = if self.input_mux & 0x40 != 0 { on } else { 0 };
        let ranks = if self.input_mux & 0x80 != 0 { on } else { 0 };
        self.lit.sample(files | ranks << 8);
    }
}

/// The Mondial 68000XL, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Cpu,
    io: Io,
    time: Timebase,
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("model", &self.model)
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

/// How long a finger presses a square (MAME's delay of the board).
const PRESSED: f64 = 0.1;

impl Machine {
    /// The machine switched on (`rom`: the 64 KB the CPU reads, [`Model::image`]).
    pub fn new(model: Model, rom: &[u8]) -> Machine {
        let mut io = Io {
            rom: Arc::from(rom),
            ram: Box::new([0; 0x4000]),
            latch: 0,
            lcd: Pcf2112::default(),
            input_mux: 0xff,
            board_mux: 0xff,
            pressed: Bitboard::EMPTY,
            keys: [0; 4],
            lit: Leds::default(),
            irq: false,
        };
        let mut cpu = Cpu::new();
        cpu.reset(&mut io);
        Machine {
            model,
            cpu,
            io,
            time: Timebase::new(CLOCK, 128, 6),
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.time.seconds()
    }

    /// The CPU's instructions since the machine was switched on.
    pub fn instructions(&self) -> u64 {
        self.time.instructions()
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.time.run(&mut self.cpu, &mut self.io, seconds, stop)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (row, bit) = row_bit(key);
        self.io.keys[row] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io.keys[row] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Presses `square`, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.io.pressed = Bitboard::from_square(square);
        self.run(PRESSED, stop)?;
        self.io.pressed = Bitboard::EMPTY;
        self.run(seconds - PRESSED, stop)
    }

    /// The LEDs seen lit since the last call: files a to h, ranks 1 to 8.
    pub fn take_lit(&mut self) -> (u8, u8) {
        let lit = self.io.lit.take().0;
        (lit as u8, (lit >> 8) as u8)
    }

    /// The LCD's four digits, left to right, as 7-segment patterns.
    pub fn display(&self) -> [u8; 4] {
        let data = self.io.lcd.segments & 0x7fff_ffff;
        [0, 1, 2, 3].map(|i| {
            let v = (data >> (8 * i)) as u8;
            // MAME's bitswap<8>(v, 7,4,5,0,1,2,3,6).
            (v & 0x80)
                | (v >> 4 & 1) << 6
                | (v & 0x20)
                | (v & 1) << 4
                | (v >> 1 & 1) << 3
                | (v & 0x04)
                | (v >> 3 & 1) << 1
                | (v >> 6 & 1)
        })
    }

    /// The display as text: 7-segment patterns read as letters and digits, `?` otherwise.
    pub fn display_text(&self) -> String {
        self.display()
            .iter()
            .map(|&d| segment_char(d & 0x7f))
            .collect()
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, File, Move, Rank, Role};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};
use crate::pressure::{self, FINGER, PressureBoard};

/// How long a finger stays on a key when typing a level or asking the machine.
const TYPING: f64 = 0.5;
/// The level the machine starts at.
const FIRST_LEVEL: &str = "2";

/// A level as typed after LEV: a digit, or 7 and a time for the game (`7 00:05:00`), 8 and a
/// time for a move.
fn valid_level(level: &str) -> bool {
    let typed = |c: char| c.is_ascii_digit() || matches!(c, ' ' | ':');
    !level.is_empty() && level.chars().all(typed)
}

impl Machine {
    /// Types a level after LEV as Sandro Ronco's interface does (BSD-3-Clause): its digits,
    /// ENT for a space or a colon, ENT at the end; a game's time (level 7) is typed for both
    /// sides.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let both;
        let level = match level.strip_prefix('7') {
            Some(time) if time.len() == 9 => {
                both = format!("{level}{time}");
                both.as_str()
            }
            _ => level,
        };
        self.press(Key::Lev, TYPING, stop)?;
        self.run(0.5, stop)?;
        for c in level.chars() {
            match c {
                ' ' | ':' => self.press(Key::Ent, TYPING, stop)?,
                _ => {
                    if let Some(d) = c.to_digit(10) {
                        self.press(Key::digit(d as u8), TYPING, stop)?;
                    }
                }
            }
        }
        self.press(Key::Ent, TYPING, stop)
    }

    /// The piece of the machine's promotion, as Ronco's interface asks it: INFO, 1, then 0 to
    /// the next page until the display reads `Pr` (six at most), the piece in the last digit;
    /// CL.
    fn asked_promotion(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<Role>, Halt> {
        self.press(Key::Info, TYPING, stop)?;
        self.press(Key::A1, TYPING, stop)?;
        let mut piece = None;
        for _ in 0..6 {
            let digits = self.display();
            if digits[0] & 0x7f == 0x73 && digits[1] & 0x7f == 0x50 {
                piece = match digits[3] & 0x7f {
                    0x5e => Some(Role::Queen),
                    0x31 => Some(Role::Rook),
                    0x38 => Some(Role::Bishop),
                    0x6d => Some(Role::Knight),
                    _ => None,
                };
                break;
            }
            self.press(Key::White, TYPING, stop)?;
        }
        self.press(Key::Cl, TYPING, stop)?;
        Ok(piece)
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

    /// The piece's key (as Ronco's interface: rook E, bishop D, knight C, queen F), ENT.
    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = match role {
            Role::Rook => Key::E5,
            Role::Bishop => Key::D4,
            Role::Knight => Key::C3,
            _ => Key::F6,
        };
        self.press(key, FINGER, stop)?;
        self.press(Key::Ent, TYPING, stop)
    }

    /// One file LED and one rank LED lit: their square. The promotion is asked once the move
    /// is made.
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let (files, ranks) = self.take_lit();
        let one = |bits: u8| (bits != 0 && bits & (bits - 1) == 0).then(|| bits.trailing_zeros());
        let square = match (one(files), one(ranks)) {
            (Some(file), Some(rank)) => Some(Square::from_coords(File::new(file), Rank::new(rank))),
            _ => None,
        };
        (square, None)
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

    /// ENT.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Ent, FINGER, stop)
    }

    /// The move on the LEDs, its squares pressed; a promotion's piece asked after.
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let Shown { m, at } = pressure::answer(self, position, longest, stop)?;
        if !m.is_promotion() {
            return Some(Shown { m, at });
        }
        let piece = self.asked_promotion(stop).ok()?;
        move_from_to(position, m.from()?, m.to(), piece.or(m.promotion())).map(|m| Shown { m, at })
    }
}

/// The machine switched on and set to `level`, at the starting position.
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(2.0, stop)?;
    if level != FIRST_LEVEL {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// The Mondial 68000XL playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Mondial68k {
    model: Model,
    fresh: Machine,
    /// As typed after LEV: `1`, `7 00:05:00`.
    level: String,
    follower: Follower<Machine>,
}

impl Mondial68k {
    /// The machine from its MAME set's ROMs in order (`rom::load_set`, made into the CPU's 64 KB
    /// by [`Model::image`]), at `level` as typed after LEV (`1`, `7 00:05:00`).
    pub fn new(model: Model, set: &[u8], level: &str) -> Mondial68k {
        Mondial68k {
            model,
            fresh: Machine::new(model, &model.image(set)),
            // None given: the level the machine starts at.
            level: match level.trim() {
                "" => FIRST_LEVEL.to_string(),
                level => level.to_string(),
            },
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

impl Engine for Mondial68k {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: as typed after LEV, digits with spaces and colons (`1`, `7 00:05:00`).
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        let value = value.trim();
        if name.eq_ignore_ascii_case("level") && valid_level(value) && value != self.level {
            self.level = value.to_string();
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
