//! Hegener + Glaser's Mephisto modular chess computers on a 68000 or a 68020: Richard Lang's
//! Amsterdam (1985), Dallas (1986) and Roma (1987), the latter two also on a 68020, and Thomas
//! Nitsche and Elmar Henne's Glasgow (1984). The hardware follows MAME's drivers
//! (`src/mame/hegenerglaser/amsterdam.cpp`, `glasgow.cpp`, `mboard.cpp`, `mdisplay1.cpp`;
//! BSD-3-Clause, copyright Dirk Verwiebe, Cowering, Sandro Ronco, hap). Amsterdam's:
//!
//! - a 68000 at 12 MHz, the program's two 32 KB ROMs interleaved (even and odd bytes) at 0,
//!   16 KB of RAM at `$FFC000`;
//! - a 50 Hz interrupt at level 5, held until acknowledged;
//! - the modular sensor board of the 6502 machines ([`crate::mephisto`]): ranks selected with a
//!   low bit, a low bit per occupied square, the LEDs through the same selection;
//! - the 4-digit LCD module, whose common (an address bit of the LED write) also chooses which
//!   of the two banks of keys is read.
//!
//! The 68020 machines: a 68020 at 14 MHz, the program's 64 KB ROM whole, 64 KB of RAM at
//! `$10000`, the interrupt at level 4. The Glasgow: four 16 KB ROMs, the I/O at `$10000` and
//! 16 KB of RAM at `$1C000` in a 128 KB space; the keys read two at a time through a mux, the
//! interrupt held until the keys are read; a wait state on each access, 20 µs more on each of
//! the I/O's (about 9.5 MHz in all).
//!
//! The ROMs come from MAME's sets (`engines/retro/amsterd.zip`…), never from this repository.

use std::sync::Arc;
use std::time::Duration;

use m68k::{IackResponse, Processor, Size};
use shakmaty::{Bitboard, File, Rank, Square};

use crate::bus68k::{self, Bus68k, Io68k, Pins};
pub use crate::follow::Halt;
use crate::mephisto::{Key, segment_char};

/// Cycles a Glasgow's access to its I/O waits: 20 µs at 12 MHz.
const EXTERNAL_WAIT: u32 = 240;

/// The machines of this family, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Glasgow,
    /// Lang's programs on the Glasgow's board.
    AmsterdamG,
    DallasG,
    RomaG,
    Amsterdam,
    Dallas,
    Roma,
    Dallas32,
    /// Another dump of the Dallas 68020's ROM.
    Dallas32b,
    Roma32,
}

/// The boards the machines are built on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Board {
    /// Amsterdam's: a 68000, I/O at `$800000`, RAM at `$FFC000`.
    Amsterdam,
    /// The 68020's: the same I/O, RAM at `$10000`.
    M68020,
    Glasgow,
}

impl Model {
    pub const ALL: [Model; 10] = [
        Model::Glasgow,
        Model::AmsterdamG,
        Model::DallasG,
        Model::RomaG,
        Model::Amsterdam,
        Model::Dallas,
        Model::Roma,
        Model::Dallas32,
        Model::Dallas32b,
        Model::Roma32,
    ];

    /// The MAME set, the name on the card (`amsterd.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Glasgow => "glasgow",
            Model::AmsterdamG => "amsterdg",
            Model::DallasG => "dallas16g",
            Model::RomaG => "roma16g",
            Model::Dallas32b => "dallas32a",
            Model::Amsterdam => "amsterd",
            Model::Dallas => "dallas16",
            Model::Roma => "roma16",
            Model::Dallas32 => "dallas32",
            Model::Roma32 => "roma32",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Glasgow => "Glasgow 1984",
            Model::AmsterdamG => "Amsterdam (Glasgow) 1985",
            Model::DallasG => "Dallas (Glasgow) 1986",
            Model::RomaG => "Roma (Glasgow) 1987",
            Model::Dallas32b => "Dallas 68020 (2) 1986",
            Model::Amsterdam => "Amsterdam 1985",
            Model::Dallas => "Dallas 1986",
            Model::Roma => "Roma 1987",
            Model::Dallas32 => "Dallas 68020 1986",
            Model::Roma32 => "Roma 68020 1987",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    fn board(self) -> Board {
        match self {
            Model::Glasgow | Model::AmsterdamG | Model::DallasG | Model::RomaG => Board::Glasgow,
            Model::Dallas32 | Model::Dallas32b | Model::Roma32 => Board::M68020,
            _ => Board::Amsterdam,
        }
    }

    /// The CPU clock.
    pub fn clock(self) -> u64 {
        match self.board() {
            Board::M68020 => 14_000_000,
            _ => 12_000_000,
        }
    }

    /// The interrupt's level.
    fn irq_level(self) -> u8 {
        match self.board() {
            Board::M68020 => 4,
            _ => 5,
        }
    }

    /// The 64 KB the CPU reads, from the set's ROMs in order (`rom::load_set`): the 68000's two
    /// interleaved (even bytes, then odd), the Glasgow's four (even and odd of the first 32 KB,
    /// then of the second), the 68020's one.
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        match self.board() {
            Board::M68020 => set.to_vec(),
            Board::Glasgow => {
                let quarter = set.len() / 4;
                let q = |i: usize| &set[i * quarter..(i + 1) * quarter];
                let mut image = interleave(q(0), q(1));
                image.extend(interleave(q(2), q(3)));
                image
            }
            Board::Amsterdam => {
                let (even, odd) = set.split_at(set.len() / 2);
                interleave(even, odd)
            }
        }
    }
}

/// The keys, as MAME's `KEY.0` and `KEY.1` ports: (bank, bit).
fn bank_bit(board: Board, key: Key) -> (usize, u8) {
    if board == Board::Glasgow {
        return match key {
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
        };
    }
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

/// The memories: the 64 KB the program's addresses read (both ROMs, interleaved), the RAM.
#[derive(Clone)]
struct Memory {
    rom: Arc<[u8; 0x1_0000]>,
    ram: Vec<u8>,
}

impl Memory {
    /// The CPU's bus: the ROM at 0, the RAM, the I/O; the Glasgow's address lines and its wait
    /// state on each access.
    fn bus<'a>(&'a mut self, board: Board, pins: &'a mut Pins, io: &'a mut Io) -> Bus68k<'a> {
        let (mask, wait) = match board {
            Board::Glasgow => (0x1_ffff, 1),
            _ => (0xff_ffff, 0),
        };
        Bus68k::new(mask, pins, io).rom(0, &self.rom[..], wait).ram(
            board.ram_start(),
            &mut self.ram,
            wait,
        )
    }
}

impl Board {
    /// The RAM's first address.
    fn ram_start(self) -> u32 {
        match self {
            Board::Amsterdam => 0xff_c000,
            Board::M68020 => 0x01_0000,
            Board::Glasgow => 0x01_c000,
        }
    }
}

/// The I/O.
#[derive(Clone)]
struct Io {
    board: Board,
    /// The Glasgow's keys' mux (a high bit selects).
    key_mux: u8,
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

    /// The Glasgow's keys: the two banks' keys of the selected columns, low when held; reading
    /// them also clears the interrupt.
    fn glasgow_keys(&mut self, pins: &mut Pins) -> u8 {
        let mut data = 0;
        for (bank, keys) in self.keys.iter().enumerate() {
            if self.key_mux & keys != 0 {
                data |= 1 << bank;
            }
        }
        pins.ipl = 0;
        !data
    }

    /// A byte of the I/O (the ROM and the RAM are the bus's); 0 where nothing answers.
    fn read8(&mut self, pins: &mut Pins, address: u32) -> u8 {
        if self.board == Board::Glasgow {
            let address = address & 0x1_ffff;
            return match address {
                0x1_0000..=0x1_7fff => match address & 0xf {
                    2 => self.glasgow_keys(pins),
                    6 => self.sensors(),
                    _ => 0xff,
                },
                _ => 0,
            };
        }
        match address {
            0x80_0020 => self.sensors(),
            0x80_0040 => self.keys[usize::from(self.common)],
            _ => 0,
        }
    }

    fn write8(&mut self, address: u32, value: u8) {
        if self.board == Board::Glasgow {
            let address = address & 0x1_ffff;
            if let 0x1_0000..=0x1_7fff = address {
                match address & 0xf {
                    0 => self.lcd = (self.lcd >> 8) | (u32::from(value) << 24),
                    2 => self.key_mux = !value,
                    4 => self.common = value & 0x80 != 0,
                    6 => {
                        self.leds = value;
                        self.note_leds();
                    }
                    8 => {
                        self.mux = value;
                        self.note_leds();
                    }
                    _ => {}
                }
            }
            return;
        }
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
            _ => {}
        }
    }

    /// The Glasgow's wait states for an access to its I/O: the bus cycle's (those of its ROM and
    /// RAM are the bus's), and 20 µs more on its I/O.
    fn wait(&mut self, pins: &mut Pins, address: u32, size: Size) {
        if self.board != Board::Glasgow {
            return;
        }
        pins.waits += if size == Size::Long { 2 } else { 1 };
        if (0x1_0000..=0x1_7fff).contains(&(address & 0x1_ffff)) {
            pins.waits += EXTERNAL_WAIT;
        }
    }
}

impl Io68k for Io {
    fn read(&mut self, pins: &mut Pins, address: u32, size: Size) -> u32 {
        self.wait(pins, address, size);
        let mut byte = |a: u32| u32::from(self.read8(pins, a & 0xff_ffff));
        match size {
            Size::Byte => byte(address),
            Size::Word => byte(address) << 8 | byte(address + 1),
            Size::Long => {
                byte(address) << 24
                    | byte(address + 1) << 16
                    | byte(address + 2) << 8
                    | byte(address + 3)
            }
        }
    }

    fn write(&mut self, pins: &mut Pins, address: u32, size: Size, value: u32) {
        self.wait(pins, address, size);
        let count = size.bytes();
        for i in 0..count {
            let shift = 8 * (count - 1 - i);
            self.write8((address + i) & 0xff_ffff, (value >> shift) as u8);
        }
    }

    /// The interrupt is acknowledged: the line drops (MAME's `irq5_line_hold`), except the
    /// Glasgow's, which reading the keys clears.
    fn iack(&mut self, pins: &mut Pins, _level: u8) -> IackResponse {
        if self.board != Board::Glasgow {
            pins.ipl = 0;
        }
        IackResponse::Autovector
    }
}

/// A 68000 Mephisto, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Processor,
    mem: Memory,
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

impl Machine {
    /// The machine switched on, its pieces in the starting position (`rom`: the 64 KB the CPU
    /// reads, [`Model::image`]).
    pub fn new(model: Model, rom: &[u8]) -> Machine {
        let board = model.board();
        let mut mem = Memory {
            rom: bus68k::rom(rom, 0),
            ram: vec![
                0;
                if board == Board::M68020 {
                    0x1_0000
                } else {
                    0x4000
                }
            ],
        };
        let mut pins = Pins::default();
        let mut io = Io {
            board,
            key_mux: 0,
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
        };
        let mut cpu = Processor::new(if board == Board::M68020 {
            m68k::Model::M68020
        } else {
            m68k::Model::M68000
        });
        cpu.reset(&mut mem.bus(board, &mut pins, &mut io));
        Machine {
            model,
            cpu,
            mem,
            pins,
            io,
            cycles: 0,
            next_tick: model.clock() / 50,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cycles as f64 / self.model.clock() as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let clock = self.model.clock();
        let (tick, level) = (clock / 50, self.model.irq_level());
        let end = self.cycles + (seconds * clock as f64) as u64;
        let mut count = 0u32;
        let bus = &mut self
            .mem
            .bus(self.model.board(), &mut self.pins, &mut self.io);
        while self.cycles < end {
            if self.cycles >= self.next_tick {
                self.next_tick += tick;
                bus.pins.ipl = level;
            }
            // A step takes at least four clocks. Keep the original stop
            // check at exactly 50,000 instructions even across a long tick.
            let budget = ((end.min(self.next_tick) - self.cycles) as u32).min(4 * (50_000 - count));
            let (done, steps) = bus68k::run_cycles(&mut self.cpu, bus, budget);
            self.cycles += u64::from(done);
            if bus68k::halted(&self.cpu) {
                return Err(Halt::Crashed);
            }
            count += steps;
            if count == 50_000 {
                count = 0;
                if stop() {
                    return Err(Halt::Stopped);
                }
            }
        }
        Ok(())
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (bank, bit) = bank_bit(self.io.board, key);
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

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};
use crate::sensors::{self, FINGER, SensorBoard};

/// How long a finger stays on a key when typing a level.
const TYPING: f64 = 0.5;

impl Model {
    /// The level the machine starts at, as typed after LEV.
    pub(crate) fn first_level(self) -> &'static str {
        match self {
            Model::Roma | Model::Roma32 | Model::RomaG => "02",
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

    /// INFO, 1, then 0 to the next page, CL to close (Ronco's interface for Amsterdam); INFO
    /// twice on the Glasgow.
    fn promotion_pages(&self) -> Option<(&'static [Key], Key, Key)> {
        Some(if self.model.board() == Board::Glasgow {
            (&[Key::Info, Key::Info, Key::A1], Key::White, Key::Cl)
        } else {
            (&[Key::Info, Key::A1], Key::White, Key::Cl)
        })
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

    /// ENT.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Ent, FINGER, stop)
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
    /// The machine from its MAME set's ROMs in order (`rom::load_set`, made into the CPU's 64 KB
    /// by [`Model::image`]), at `level` as typed after LEV.
    pub fn new(model: Model, set: &[u8], level: &str) -> Mephisto68k {
        Mephisto68k {
            model,
            fresh: Machine::new(model, &model.image(set)),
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

impl Engine for Mephisto68k {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: as typed after LEV, digits with spaces, colons and slashes.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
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
