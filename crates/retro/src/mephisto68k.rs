//! Hegener + Glaser's Mephisto modular chess computers on a 68000: Amsterdam (1985), Dallas
//! (1986) and Roma (1987), Richard Lang's programs. The hardware follows MAME's driver
//! (`src/mame/hegenerglaser/amsterdam.cpp`, `mboard.cpp`, `mdisplay1.cpp`; BSD-3-Clause,
//! copyright Dirk Verwiebe, Cowering, Sandro Ronco, hap):
//!
//! - a 68000 at 12 MHz, the program's two 32 KB ROMs interleaved (even and odd bytes) at 0,
//!   16 KB of RAM at `$FFC000`;
//! - a 50 Hz interrupt at level 5, held until acknowledged;
//! - the modular sensor board of the 6502 machines ([`crate::mephisto`]): ranks selected with a
//!   low bit, a low bit per occupied square, the LEDs through the same selection;
//! - the 4-digit LCD module, whose common (an address bit of the LED write) also chooses which
//!   of the two banks of keys is read.
//!
//! The ROMs come from MAME's sets (`engines/retro/amsterd.zip`…), never from this repository.

use std::sync::Arc;

use m68k::m68000::{Cpu, RunState};
use m68k::{Bus, BusFault, FunctionCode, IackResponse, Size};
use shakmaty::{Bitboard, File, Rank, Square};

pub use crate::follow::Halt;
use crate::mephisto::{Key, segment_char};

/// The CPU clock: 12 MHz.
pub const CLOCK: u64 = 12_000_000;
/// Cycles between two interrupts: 50 a second.
const TICK: u64 = CLOCK / 50;

/// The machines of this family, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Amsterdam,
    Dallas,
    Roma,
}

impl Model {
    /// The MAME set, the name on the card (`amsterd.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Amsterdam => "amsterd",
            Model::Dallas => "dallas16",
            Model::Roma => "roma16",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Amsterdam => "Amsterdam 1985",
            Model::Dallas => "Dallas 1986",
            Model::Roma => "Roma 1987",
        }
    }
}

/// The keys, as MAME's `KEY.0` and `KEY.1` ports: (bank, bit).
fn bank_bit(key: Key) -> (usize, u8) {
    match key {
        Key::Info => (0, 0x01),
        Key::Pos => (0, 0x02),
        Key::Lev => (0, 0x04),
        Key::Mem => (0, 0x08),
        Key::Cl => (0, 0x10),
        Key::Ent => (0, 0x20),
        Key::G7 => (0, 0x40),
        Key::H8 => (0, 0x80),
        Key::A1 => (1, 0x01),
        Key::B2 => (1, 0x02),
        Key::C3 => (1, 0x04),
        Key::D4 => (1, 0x08),
        Key::E5 => (1, 0x10),
        Key::F6 => (1, 0x20),
        Key::Black => (1, 0x40),
        Key::White => (1, 0x80),
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    /// Both ROMs, interleaved: the 64 KB the program's addresses read.
    rom: Arc<[u8]>,
    ram: Vec<u8>,
    /// The board's rank selection (a low bit selects).
    mux: u8,
    /// The board LEDs' byte.
    leds: u8,
    /// The LCD's shift register.
    lcd: u32,
    /// The LCD's common, which also selects the bank of keys.
    common: bool,
    /// The occupied squares, as the sensors see them.
    occupied: Bitboard,
    /// Keys held down, by bank.
    keys: [u8; 2],
    /// Board LEDs seen lit since the last look.
    lit: Bitboard,
    /// The interrupt, until acknowledged.
    irq: bool,
}

impl Io {
    /// The board's sensors for the selected ranks: a low bit per occupied square.
    fn sensors(&self) -> u8 {
        let mut data = 0xff;
        for rank in 0..8 {
            if self.mux & (1 << rank) == 0 {
                data &= !((self.occupied.0 >> (8 * rank)) as u8);
            }
        }
        data
    }

    /// The board LEDs lit now: a selected rank and a set bit of the LED byte for the file.
    fn note_leds(&mut self) {
        for rank in 0..8u32 {
            if self.mux & (1 << rank) == 0 {
                for file in 0..8u32 {
                    if self.leds & (1 << file) != 0 {
                        self.lit
                            .add(Square::from_coords(File::new(file), Rank::new(rank)));
                    }
                }
            }
        }
    }

    fn read8(&self, address: u32) -> u8 {
        match address {
            0x00_0000..=0x00_ffff => self.rom.get(address as usize).copied().unwrap_or(0),
            0x80_0020 => self.sensors(),
            0x80_0040 => self.keys[usize::from(self.common)],
            0xff_c000..=0xff_ffff => self.ram[(address - 0xff_c000) as usize],
            _ => 0,
        }
    }

    fn write8(&mut self, address: u32, value: u8) {
        match address {
            0x80_0002 => self.lcd = (self.lcd >> 8) | (u32::from(value) << 24),
            0x80_0008 | 0x80_0088 => {
                self.leds = value;
                self.common = address & 0x80 != 0;
                self.note_leds();
            }
            0x80_0010 => {
                self.mux = value;
                self.note_leds();
            }
            0xff_c000..=0xff_ffff => self.ram[(address - 0xff_c000) as usize] = value,
            _ => {}
        }
    }
}

impl Bus for Io {
    fn read(&mut self, address: u32, size: Size, _fc: FunctionCode) -> Result<u32, BusFault> {
        let byte = |a: u32| u32::from(self.read8(a & 0xff_ffff));
        Ok(match size {
            Size::Byte => byte(address),
            Size::Word => byte(address) << 8 | byte(address + 1),
            Size::Long => {
                byte(address) << 24
                    | byte(address + 1) << 16
                    | byte(address + 2) << 8
                    | byte(address + 3)
            }
        })
    }

    fn write(
        &mut self,
        address: u32,
        size: Size,
        value: u32,
        _fc: FunctionCode,
    ) -> Result<(), BusFault> {
        let count = size.bytes();
        for i in 0..count {
            let shift = 8 * (count - 1 - i);
            self.write8((address + i) & 0xff_ffff, (value >> shift) as u8);
        }
        Ok(())
    }

    /// The interrupt is acknowledged: the line drops (MAME's `irq5_line_hold`).
    fn iack(&mut self, _level: u8) -> IackResponse {
        self.irq = false;
        IackResponse::Autovector
    }
}

/// A 68000 Mephisto, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Cpu,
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

impl Machine {
    /// The machine switched on, its pieces in the starting position (`rom`: the 64 KB the CPU
    /// reads, both ROMs interleaved).
    pub fn new(model: Model, rom: &[u8]) -> Machine {
        let mut io = Io {
            rom: Arc::from(rom),
            ram: vec![0; 0x4000],
            mux: 0xff,
            leds: 0,
            lcd: 0,
            common: false,
            occupied: Bitboard::from_rank(Rank::First)
                | Bitboard::from_rank(Rank::Second)
                | Bitboard::from_rank(Rank::Seventh)
                | Bitboard::from_rank(Rank::Eighth),
            keys: [0; 2],
            lit: Bitboard::EMPTY,
            irq: false,
        };
        let mut cpu = Cpu::new();
        let cycles = u64::from(cpu.reset(&mut io));
        Machine {
            model,
            cpu,
            io,
            cycles,
            next_tick: TICK,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cycles as f64 / CLOCK as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cycles + (seconds * CLOCK as f64) as u64;
        let mut count = 0u32;
        while self.cycles < end {
            if self.cycles >= self.next_tick {
                self.next_tick += TICK;
                self.io.irq = true;
            }
            self.cpu.set_ipl(if self.io.irq { 5 } else { 0 });
            self.cycles += u64::from(self.cpu.step(&mut self.io));
            if self.cpu.run_state() == RunState::Halted {
                return Err(Halt::Crashed);
            }
            count = count.wrapping_add(1);
            if count.is_multiple_of(50_000) && stop() {
                return Err(Halt::Stopped);
            }
        }
        Ok(())
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (bank, bit) = bank_bit(key);
        self.io.keys[bank] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io.keys[bank] &= !bit;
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

    /// The board LEDs seen lit since the last call.
    pub fn take_lit(&mut self) -> Bitboard {
        std::mem::take(&mut self.io.lit)
    }

    /// The LCD's four digits, left to right, as 7-segment patterns.
    pub fn display(&self) -> [u8; 4] {
        let data = if self.io.common {
            !self.io.lcd
        } else {
            self.io.lcd
        };
        [3, 2, 1, 0].map(|i| (data >> (i * 8)) as u8)
    }

    /// The display as text: 7-segment patterns read as letters and digits, `?` otherwise.
    pub fn display_text(&self) -> String {
        self.display()
            .iter()
            .map(|&d| segment_char(d & 0x7f))
            .collect()
    }
}

/// The 64 KB a 68000 Mephisto's CPU reads, from its two ROMs: the even bytes' (`-u`) and the
/// odd bytes' (`-l`).
pub fn interleave(even: &[u8], odd: &[u8]) -> Vec<u8> {
    even.iter().zip(odd).flat_map(|(&e, &o)| [e, o]).collect()
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role};

use crate::follow::{Follower, Hands, move_from_to};
use crate::sensors::{self, FINGER, SensorBoard};

/// How long a finger stays on a key when typing a level.
const TYPING: f64 = 0.5;

impl Model {
    /// The level the machine starts at, as typed after LEV.
    fn first_level(self) -> &'static str {
        match self {
            Model::Roma => "02",
            _ => "2",
        }
    }
}

impl Machine {
    /// Types a level after LEV as Sandro Ronco's interfaces do (BSD-3-Clause): its digits, ENT
    /// for a space, a colon or a slash (`8 00:05:00`, `52 40/01:30`), ENT at the end; Roma asks
    /// for ENT once more after some levels' number (it shows `n`).
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Lev, TYPING, stop)?;
        for c in level.chars() {
            match c {
                ' ' | ':' | '/' => {
                    self.press(Key::Ent, TYPING, stop)?;
                    if c == ' ' && self.display()[0] & 0x7f == 0x54 {
                        self.press(Key::Ent, TYPING, stop)?;
                    }
                }
                _ => {
                    if let Some(d) = c.to_digit(10) {
                        self.press(Key::digit(d as u8), TYPING, stop)?;
                    }
                }
            }
        }
        self.press(Key::Ent, TYPING, stop)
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
        Machine::display_text(self)
    }

    fn display(&self) -> [u8; 4] {
        Machine::display(self)
    }

    /// INFO, 1, then 0 to the next page, CL to close (Ronco's interface for Amsterdam).
    fn promotion_pages(&self) -> (&'static [Key], Key, Key) {
        (&[Key::Info, Key::A1], Key::White, Key::Cl)
    }

    fn promotion_key(&self, role: Role) -> Key {
        match role {
            Role::Rook => Key::E5,
            Role::Bishop => Key::D4,
            Role::Knight => Key::C3,
            _ => Key::F6,
        }
    }

    /// The move on the display (`C2C4`), as Ronco's interface reads it; the board's LEDs flash
    /// whole files as they are driven, and are not read.
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        self.take_lit();
        let text: Vec<char> = self.display_text().to_ascii_lowercase().chars().collect();
        let square = |f: char, r: char| {
            Some(Square::from_coords(
                File::from_char(f)?,
                Rank::from_char(r)?,
            ))
        };
        let [f1, r1, f2, r2] = text[..] else {
            return None;
        };
        let (from, to) = (square(f1, r1)?, square(f2, r2)?);
        if !position.us().contains(from) {
            return None;
        }
        move_from_to(position, from, to, None)
    }
}

impl Hands for Machine {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        sensors::play(self, position, m, stop)
    }

    /// ENT.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Ent, FINGER, stop)
    }

    fn answer(&mut self, position: &Chess, stop: &dyn Fn() -> bool) -> Option<Move> {
        sensors::answer(self, position, stop)
    }
}

/// The machine switched on and set to `level`, at the starting position.
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    if level != m.model.first_level() {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A 68000 Mephisto playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Mephisto68k {
    model: Model,
    fresh: Machine,
    /// As typed after LEV (`1`, `8 00:05:00`, `03`…).
    level: String,
    follower: Follower<Machine>,
}

impl Mephisto68k {
    /// The machine from its MAME set's two ROMs one after the other, the even bytes' then the
    /// odd bytes' (`rom::load_set`), at `level` as typed after LEV.
    pub fn new(model: Model, set: &[u8], level: &str) -> Mephisto68k {
        let (even, odd) = set.split_at(set.len() / 2);
        Mephisto68k {
            model,
            fresh: Machine::new(model, &interleave(even, odd)),
            level: level.to_string(),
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
        let (fresh, level) = (&self.fresh, self.level.as_str());
        self.follower
            .find(|| switched_on(fresh, level, stop), position, history, stop)
    }
}

impl Engine for Mephisto68k {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: as typed after LEV, digits with spaces, colons and slashes.
    fn set_option(&mut self, name: &str, value: &str) {
        let value = value.trim();
        let typed = |c: char| c.is_ascii_digit() || matches!(c, ' ' | ':' | '/');
        if name.eq_ignore_ascii_case("level")
            && !value.is_empty()
            && value.chars().all(typed)
            && value != self.level
        {
            self.level = value.to_string();
            self.follower.clear();
        }
    }

    fn new_game(&mut self) {
        self.follower.clear();
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        let stop = || limits.stop.is_stopped();
        let best = self.find(position, history, &stop)?;
        Some(SearchResult {
            best,
            ponder: None,
            score: None,
        })
    }
}
