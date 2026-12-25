//! Hegener + Glaser's Mephisto modular chess computers on a 65C02: Ulf Rathsman's MM II (1985)
//! and his Blitz- und Problemlösungs-Modul (B&P, 1985), Frans Morsch's Nona on the MM II's board
//! (1985), and Ed Schröder's Rebel 5.0 (1986), MM IV (1987), MM V (1990) and the Polgar program
//! on an MM IV (1989). The hardware follows MAME's driver (`src/mame/hegenerglaser/mm2.cpp`,
//! `mboard.cpp`, `mdisplay1.cpp`; BSD-3-Clause, copyright Dirk Verwiebe, Cowering, Sandro Ronco,
//! hap):
//!
//! - an R65C02 at 4.9152 MHz (B&P and MM II: 3.6864 MHz; the B&P prototype 2.097 MHz; MM IV's
//!   TurboKit 18 MHz), 8 KB of RAM (B&P and MM II: 4 KB), the program's ROM at `$8000` (MM IV
//!   Rebel: from `$4000`);
//! - a tick 600 times a second (B&P and MM II: 450, the prototype 512): an IRQ, acknowledged by
//!   writing to the LCD, on the B&P, MM II and Rebel 5.0; an NMI on MM IV and MM V;
//! - the sensor board: the program selects ranks (a low bit each) and reads a low bit for each
//!   occupied square; it lights the board's LEDs through the same selection and an LED byte;
//! - two banks of eight keys read one at a time, the bank chosen by the output latch's bit 7,
//!   which also drives the LCD's common;
//! - a 4-digit LCD fed through a 32-bit shift register;
//! - on MM II, MM IV and MM V, a slot at `$4000` for an opening library module (HG 240,
//!   HG 440 and HG 550 respectively).
//!
//! The ROMs are the user's own (`engines/retro/` on the card), never in this repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{self, Io65, Mem, Memory};
use crate::cpu::m65::{Cpu, R65c02};
use shakmaty::{Bitboard, Rank, Square};

use crate::cmos65::{blank_image, put};
pub use crate::follow::Halt;
use crate::follow::{Clocked, Follower, Hands, Shown, Time};

/// The crystal of Rebel 5.0, MM IV and MM V: 4.9152 MHz.
pub const CLOCK: u64 = 4_915_200;

/// The machines of this family, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Rebel5,
    Mm4,
    Mm5,
    /// Blitz- und Problemlösungs-Modul (sets 1 to 3, the prototype, Lars Hjorth's 2025
    /// version 25.2).
    Bup,
    BupA,
    BupB,
    BupP,
    Bup25,
    /// MM II (v4.00, v3.00, v2.00, sets 4 to 7).
    Mm2,
    Mm2a,
    Mm2b,
    Mm2c,
    Mm2d,
    Mm2e,
    Mm2f,
    /// MM II with Frans Morsch's Nona (DOCCC 1985 Leiden).
    Mm2Nona,
    /// Rebel 5.0 (sets 2 and 3).
    Rebel5a,
    Rebel5b,
    /// MM IV v7.00 and v6.00.
    Mm4a,
    Mm4b,
    /// MM IV on SteveUK's TurboKit hack, 18 MHz.
    Mm4Tk,
    /// MM IV with the Polgar program (WMCCC 1989 Portorose).
    Mm4Rebel,
    /// MM V v5.0.
    Mm5a,
}

/// The boards the machines are built on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Board {
    /// The B&P's and MM II's: 4 KB of RAM, the I/O from `$1000`, an IRQ.
    Mm2,
    /// Rebel 5.0's: the I/O from `$2000`, an IRQ.
    Rebel5,
    /// MM IV's and MM V's: the I/O from `$2000`, an NMI.
    Mm4,
}

impl Model {
    pub const ALL: [Model; 23] = [
        Model::Bup,
        Model::BupA,
        Model::BupB,
        Model::BupP,
        Model::Bup25,
        Model::Mm2,
        Model::Mm2a,
        Model::Mm2b,
        Model::Mm2c,
        Model::Mm2d,
        Model::Mm2e,
        Model::Mm2f,
        Model::Mm2Nona,
        Model::Rebel5,
        Model::Rebel5a,
        Model::Rebel5b,
        Model::Mm4,
        Model::Mm4a,
        Model::Mm4b,
        Model::Mm4Tk,
        Model::Mm4Rebel,
        Model::Mm5,
        Model::Mm5a,
    ];

    /// The MAME set, the name on the card (`rebel5.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Rebel5 => "rebel5",
            Model::Mm4 => "mm4",
            Model::Mm5 => "mm5",
            Model::Bup => "bup",
            Model::BupA => "bupa",
            Model::BupB => "bupb",
            Model::BupP => "bupp",
            Model::Bup25 => "bup25",
            Model::Mm2 => "mm2",
            Model::Mm2a => "mm2a",
            Model::Mm2b => "mm2b",
            Model::Mm2c => "mm2c",
            Model::Mm2d => "mm2d",
            Model::Mm2e => "mm2e",
            Model::Mm2f => "mm2f",
            Model::Mm2Nona => "mm2nona",
            Model::Rebel5a => "rebel5a",
            Model::Rebel5b => "rebel5b",
            Model::Mm4a => "mm4a",
            Model::Mm4b => "mm4b",
            Model::Mm4Tk => "mm4tk",
            Model::Mm4Rebel => "mm4rebel",
            Model::Mm5a => "mm5a",
        }
    }

    /// The opening library loaded automatically if installed: HG 440 for MM IV,
    /// HG 550 for MM V (MAME's set).
    pub fn module(self) -> Option<&'static str> {
        match self {
            Model::Mm4 | Model::Mm4a | Model::Mm4b | Model::Mm4Tk => Some("hg440"),
            Model::Mm5 | Model::Mm5a => Some("hg550"),
            _ => None,
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The name in MAME and on the card (`rebel5.zip`…), and the program's (first) ROM: its
    /// file in MAME's set and its CRC-32 ([`crate::rom::KNOWN`]).
    pub fn rom(self) -> (&'static str, &'static str, u32) {
        let set = self.set();
        let known = crate::rom::KNOWN.iter().find(|k| k.set == set);
        known.map_or((set, "", 0), |k| (k.set, k.file, k.crc32))
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Rebel5 => "Rebel 5.0 1986",
            Model::Mm4 => "MM IV 1987",
            Model::Mm5 => "MM V 1990",
            Model::Bup => "B&P 1985",
            Model::BupA => "B&P (set 2) 1985",
            Model::BupB => "B&P (set 3) 1985",
            Model::BupP => "B&P (prototype) 1985",
            Model::Bup25 => "B&P 25.2 2025",
            Model::Mm2 => "MM II 1985",
            Model::Mm2a => "MM II v3.00 1985",
            Model::Mm2b => "MM II v2.00 1985",
            Model::Mm2c => "MM II (set 4) 1985",
            Model::Mm2d => "MM II (set 5) 1985",
            Model::Mm2e => "MM II (set 6) 1985",
            Model::Mm2f => "MM II (set 7) 1985",
            Model::Mm2Nona => "Nona (MM II) 1985",
            Model::Rebel5a => "Rebel 5.0 (set 2) 1986",
            Model::Rebel5b => "Rebel 5.0 (set 3) 1986",
            Model::Mm4a => "MM IV v7.00 1987",
            Model::Mm4b => "MM IV v6.00 1987",
            Model::Mm4Tk => "MM IV TurboKit 1987",
            Model::Mm4Rebel => "Rebel (MM IV) 1989",
            Model::Mm5a => "MM V v5.0 1990",
        }
    }

    fn board(self) -> Board {
        match self {
            Model::Rebel5 | Model::Rebel5a | Model::Rebel5b => Board::Rebel5,
            Model::Mm4
            | Model::Mm4a
            | Model::Mm4b
            | Model::Mm4Tk
            | Model::Mm4Rebel
            | Model::Mm5
            | Model::Mm5a => Board::Mm4,
            _ => Board::Mm2,
        }
    }

    /// The B&P's keyboard: digits 1 to 6 and the colours on one bank, the functions on the
    /// other.
    fn bup_keys(self) -> bool {
        matches!(
            self,
            Model::Bup | Model::BupA | Model::BupB | Model::BupP | Model::Bup25
        )
    }

    /// MM II's program (Ulf Rathsman's, not the B&P).
    fn mm2(self) -> bool {
        matches!(
            self,
            Model::Mm2
                | Model::Mm2a
                | Model::Mm2b
                | Model::Mm2c
                | Model::Mm2d
                | Model::Mm2e
                | Model::Mm2f
        )
    }

    /// It shows its move on the display, the piece's square alone lit (B&P, MM II).
    fn move_on_display(self) -> bool {
        self.bup_keys() || self.mm2()
    }

    /// The CPU clock.
    pub fn clock(self) -> u64 {
        match self {
            Model::BupP => 2_097_152,
            Model::Mm4Tk => 18_000_000,
            _ if self.board() == Board::Mm2 => 3_686_400,
            _ => CLOCK,
        }
    }

    /// Cycles between two ticks: 0x2000 cycles of the machine's crystal (the TurboKit keeps
    /// MM IV's 600 Hz).
    fn tick(self) -> u64 {
        match self {
            Model::BupP => 0x1000,
            Model::Mm4Tk => 18_000_000 / 600,
            _ => 0x2000,
        }
    }

    /// The 64 KB the CPU's addresses read, from the set's ROMs in order (`rom::load_set`): its
    /// program at the top of memory, `$FF` elsewhere (an empty slot).
    pub fn image(self, set: &[u8]) -> Box<[u8; 0x10000]> {
        let mut image = blank_image(0xff);
        put(&mut image, 0x10000 - set.len().min(0x10000), set);
        image
    }
}

/// The keys, as MAME's `KEY.0` and `KEY.1` ports of the modular machines; the B&P's are the
/// same keys elsewhere ([`Key::bank_bit`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Cl,
    Pos,
    Mem,
    Info,
    Lev,
    Ent,
    /// Right, White, 0.
    White,
    /// Left, Black, 9.
    Black,
    /// E, 5, Queen.
    E5,
    /// F, 6, King.
    F6,
    /// G, 7 (the B&P's BEST).
    G7,
    /// A, 1, Pawn.
    A1,
    /// H, 8 (the B&P's MON).
    H8,
    /// B, 2, Knight.
    B2,
    /// C, 3, Bishop.
    C3,
    /// D, 4, Rook.
    D4,
}

impl Key {
    /// The key's bank and bit, on the modular keyboard or the B&P's (`bup`).
    fn bank_bit(self, bup: bool) -> (usize, u8) {
        if bup {
            return match self {
                Key::A1 => (0, 0x01),
                Key::B2 => (0, 0x02),
                Key::C3 => (0, 0x04),
                Key::D4 => (0, 0x08),
                Key::E5 => (0, 0x10),
                Key::F6 => (0, 0x20),
                Key::White => (0, 0x40),
                Key::Black => (0, 0x80),
                Key::Cl => (1, 0x01),
                Key::Ent => (1, 0x02),
                Key::G7 => (1, 0x04),
                Key::Info => (1, 0x08),
                Key::H8 => (1, 0x10),
                Key::Pos => (1, 0x20),
                Key::Lev => (1, 0x40),
                Key::Mem => (1, 0x80),
            };
        }
        match self {
            Key::Cl => (0, 0x01),
            Key::Pos => (0, 0x02),
            Key::Mem => (0, 0x04),
            Key::Info => (0, 0x08),
            Key::Lev => (0, 0x10),
            Key::Ent => (0, 0x20),
            Key::White => (0, 0x40),
            Key::Black => (0, 0x80),
            Key::E5 => (1, 0x01),
            Key::F6 => (1, 0x02),
            Key::G7 => (1, 0x04),
            Key::A1 => (1, 0x08),
            Key::H8 => (1, 0x10),
            Key::B2 => (1, 0x20),
            Key::C3 => (1, 0x40),
            Key::D4 => (1, 0x80),
        }
    }

    /// The key of a digit, 0 to 9.
    pub fn digit(n: u8) -> Key {
        [
            Key::White,
            Key::A1,
            Key::B2,
            Key::C3,
            Key::D4,
            Key::E5,
            Key::F6,
            Key::G7,
            Key::H8,
            Key::Black,
        ][usize::from(n.min(9))]
    }
}

/// Everything the CPU sees: memory and the I/O chips.
#[derive(Clone)]
struct Io {
    board: Board,
    /// The 74HC259 output latch: status LEDs, buzzer, keypad bank and LCD common (bit 7).
    latch: u8,
    /// The board's rank selection (a low bit selects).
    mux: u8,
    /// The board LEDs' byte.
    leds: u8,
    /// The LCD's shift register.
    lcd: u32,
    /// The occupied squares, as the sensors see them.
    occupied: Bitboard,
    /// Keys held down, by bank.
    keys: [u8; 2],
    /// Board LEDs seen lit since the last look.
    lit: u64,
    /// How many samples found each board LED lit since the last look, and the samples.
    samples: [u16; 64],
    sampled: u16,
}

impl Io {
    /// The board's sensors for the selected ranks: a low bit per occupied square.
    #[inline]
    fn sensors(&self) -> u8 {
        let mut data = 0xff;
        let selected = !self.mux;
        for rank in 0..8 {
            if selected & (1 << rank) != 0 {
                data &= !((self.occupied.0 >> (8 * rank)) as u8);
            }
        }
        data
    }

    /// A key read: the selected bank's key `bit` pulls bit 7 low.
    #[inline]
    fn key(&self, offset: u16) -> u8 {
        let bank = usize::from(self.latch >> 7);
        if self.keys[bank] & (1 << (offset & 7)) != 0 {
            0x7f
        } else {
            0xff
        }
    }

    /// The board LEDs lit now: a selected rank (`mux`, as for the sensors) and a set bit of the
    /// LED byte for the file.
    #[inline]
    fn note_leds(&mut self) {
        let selected = !self.mux;
        for rank in 0..8 {
            if selected & (1 << rank) != 0 {
                self.lit |= u64::from(self.leds) << (8 * rank);
            }
        }
    }

    /// Counts the board LEDs on now.
    fn sample(&mut self) {
        self.sampled = self.sampled.saturating_add(1);
        if self.leds == 0 {
            return;
        }
        let selected = !self.mux;
        for rank in 0..8 {
            if selected & (1 << rank) != 0 {
                for file in 0..8 {
                    if self.leds & (1 << file) != 0 {
                        let at = rank * 8 + file;
                        self.samples[at] = self.samples[at].saturating_add(1);
                    }
                }
            }
        }
    }

    #[inline]
    fn set_latch(&mut self, address: u16, value: u8) {
        let bit = 1 << (address & 7);
        if value & 0x80 != 0 {
            self.latch |= bit;
        } else {
            self.latch &= !bit;
        }
    }

    #[inline]
    fn shift_lcd(&mut self, value: u8) {
        self.lcd = (self.lcd >> 8) | (u32::from(value) << 24);
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        match self.board {
            Board::Mm2 => match address {
                0x0000..=0x0fff => mem.ram[usize::from(address & 0x0fff)],
                0x4000..=0xffff => mem.rom[usize::from(address)],
                0x1800..=0x1807 => self.key(address),
                0x2000 => self.sensors(),
                _ => 0xff,
            },
            Board::Rebel5 => match address {
                0x0000..=0x1fff => mem.ram[usize::from(address & 0x1fff)],
                0x8000..=0xffff => mem.rom[usize::from(address)],
                0x3000..=0x3007 => self.key(address),
                0x4000 => self.sensors(),
                _ => 0xff,
            },
            Board::Mm4 => match address {
                0x0000..=0x1fff => mem.ram[usize::from(address & 0x1fff)],
                0x4000..=0xffff => mem.rom[usize::from(address)],
                0x2c00..=0x2fff => self.key(address),
                0x3000..=0x33ff => self.sensors(),
                _ => 0xff,
            },
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        match self.board {
            Board::Mm2 => match address {
                0x0000..=0x0fff => mem.ram[usize::from(address & 0x0fff)] = value,
                0x1000..=0x1007 => self.set_latch(address, value),
                0x2800 => {
                    self.shift_lcd(value);
                    mem.pins.set_irq(false);
                }
                0x3000 => {
                    self.leds = value;
                    self.note_leds();
                }
                0x3800 => {
                    self.mux = value;
                    self.note_leds();
                }
                _ => {}
            },
            Board::Rebel5 => match address {
                0x0000..=0x1fff => mem.ram[usize::from(address & 0x1fff)] = value,
                0x2000..=0x2007 => self.set_latch(address, value),
                0x5000 => {
                    self.shift_lcd(value);
                    mem.pins.set_irq(false);
                }
                0x6000 => {
                    self.leds = value;
                    self.note_leds();
                }
                0x7000 => {
                    self.mux = value;
                    self.note_leds();
                }
                _ => {}
            },
            Board::Mm4 => match address {
                0x0000..=0x1fff => mem.ram[usize::from(address & 0x1fff)] = value,
                0x2000..=0x23ff => self.shift_lcd(value),
                0x2400..=0x27ff => {
                    self.leds = value;
                    self.note_leds();
                }
                0x2800..=0x2bff => {
                    self.mux = value;
                    self.note_leds();
                }
                0x3400..=0x37ff => self.set_latch(address, value),
                _ => {}
            },
        }
    }
}

/// A Mephisto modular chess computer, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    /// A Rockwell R65C02.
    cpu: Cpu<R65c02>,
    /// The RAM, and the 64 KB the program's addresses read: its ROM, the module in the slot.
    mem: Memory,
    io: Io,
    next_tick: u64,
    next_sample: u64,
    /// The B&P's and MM II's piece lit alone, its move not on the display, and for how many
    /// looks.
    alone: Option<(Square, u32)>,
    /// That piece, lifted to see where it goes.
    lifted: Option<Square>,
}

/// Cycles between two looks at the board's LEDs: not a divisor of the ticks, so that the
/// looks fall at every point of the program's multiplexing.
const SAMPLE: u64 = 0x7f1;

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("model", &self.model)
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

impl Machine {
    /// The machine switched on, its pieces in the starting position, from its set's ROMs in
    /// order (`rom::load_set`; Rebel 5.0, MM IV and MM V: the program's 32 KB).
    pub fn new(model: Model, rom: &[u8]) -> Machine {
        let mut mem = Memory::new(Arc::<[u8; 0x10000]>::from(model.image(rom)), 0x2000);
        match model.board() {
            Board::Mm2 => {
                mem.map.ram(0x0000, 0x0fff, usize::from);
                mem.map.rom(0x4000, 0xffff, usize::from);
            }
            Board::Rebel5 => {
                mem.map.ram(0x0000, 0x1fff, usize::from);
                mem.map.rom(0x8000, 0xffff, usize::from);
            }
            Board::Mm4 => {
                mem.map.ram(0x0000, 0x1fff, usize::from);
                mem.map.rom(0x4000, 0xffff, usize::from);
            }
        }
        // MM IV's NMI a pulse, the tick's.
        mem.pins.nmi_pulse = true;
        let io = Io {
            board: model.board(),
            latch: 0,
            mux: 0xff,
            leds: 0,
            lcd: 0,
            occupied: Bitboard::from_rank(Rank::First)
                | Bitboard::from_rank(Rank::Second)
                | Bitboard::from_rank(Rank::Seventh)
                | Bitboard::from_rank(Rank::Eighth),
            keys: [0; 2],
            lit: 0,
            samples: [0; 64],
            sampled: 0,
        };
        let mut io = io;
        let mut cpu = Cpu::new();
        cpu.reset(&mut mem.bus(&mut io));
        Machine {
            model,
            cpu,
            mem,
            io,
            next_tick: model.tick(),
            next_sample: SAMPLE,
            alone: None,
            lifted: None,
        }
    }

    /// The machine with an opening library module in its slot (MM II, MM IV and MM V: 16 KB
    /// at `$4000`).
    #[must_use]
    pub fn with_module(mut self, module: &[u8]) -> Machine {
        if self.model.board() == Board::Rebel5 || self.model == Model::Mm4Rebel {
            return self;
        }
        let mut image = blank_image(0xff);
        image.copy_from_slice(&self.mem.rom[..]);
        put(&mut image, 0x4000, &module[..module.len().min(0x4000)]);
        self.mem.rom = Arc::<[u8; 0x10000]>::from(image);
        self
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cpu.cycles() as f64 / self.model.clock() as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at every tick.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles() + (seconds * self.model.clock() as f64) as u64;
        let (tick, nmi) = (self.model.tick(), self.model.board() == Board::Mm4);
        loop {
            if self.cpu.cycles() >= self.next_tick {
                self.next_tick += tick;
                if nmi {
                    self.mem.pins.set_nmi(true);
                } else {
                    self.mem.pins.set_irq(true);
                }
                if stop() {
                    return Err(Halt::Stopped);
                }
            }
            if self.cpu.cycles() >= self.next_sample {
                self.next_sample += SAMPLE;
                self.io.sample();
            }
            if self.cpu.cycles() >= end {
                return Ok(());
            }
            // A CPU that waits (WAI) steps a cycle at a time.
            self.mem.pins.deadline = end.min(self.next_tick).min(self.next_sample);
            let bus = &mut self.mem.bus(&mut self.io);
            let running = if nmi {
                bus65::run_flat::<_, 0x4000, false>(&mut self.cpu, bus)
            } else {
                bus65::run(&mut self.cpu, bus)
            };
            if !running {
                return Err(Halt::Crashed);
            }
        }
    }

    /// Switches the machine off and on (its memory kept: the B&P's and MM II's RES keys).
    pub fn reset(&mut self) {
        self.mem.pins.set_irq(false);
        self.cpu.reset(&mut self.mem.bus(&mut self.io));
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (bank, bit) = key.bank_bit(self.model.bup_keys());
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
    /// The board LEDs on in one sample of sixteen or more since the last call (the
    /// multiplexing's passing glimmers left out).
    pub fn take_steady(&mut self) -> Bitboard {
        let io = &mut self.io;
        let samples = std::mem::replace(&mut io.samples, [0; 64]);
        let n = std::mem::take(&mut io.sampled);
        let mut lit = Bitboard::EMPTY;
        for (i, &count) in samples.iter().enumerate() {
            if n > 0 && count > n / 16 {
                lit.add(Square::new(i as u32));
            }
        }
        lit
    }

    pub fn take_lit(&mut self) -> Bitboard {
        Bitboard(std::mem::take(&mut self.io.lit))
    }

    /// The output latch's status LEDs (bits 0 to 5).
    pub fn status_leds(&self) -> u8 {
        self.io.latch & 0x3f
    }

    /// The LCD's four digits, left to right, as 7-segment patterns (bit 0: segment a … bit 6:
    /// g, bit 7: the dot).
    pub fn display(&self) -> [u8; 4] {
        let io = &self.io;
        let data = if io.latch & 0x80 != 0 {
            !io.lcd
        } else {
            io.lcd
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

    /// The occupied squares, as the sensors see them.
    pub fn occupied(&self) -> Bitboard {
        self.io.occupied
    }
}

/// A 7-segment pattern as a character.
pub(crate) fn segment_char(pattern: u8) -> char {
    match pattern {
        0x00 => ' ',
        0x3f => '0',
        0x06 => '1',
        0x5b => '2',
        0x4f => '3',
        0x66 => '4',
        0x6d => '5',
        0x7d => '6',
        0x07 => '7',
        0x7f => '8',
        0x6f => '9',
        0x77 => 'A',
        0x7c => 'b',
        0x39 => 'C',
        0x5e => 'd',
        0x79 => 'E',
        0x71 => 'F',
        0x3d => 'G',
        0x76 => 'H',
        0x38 => 'L',
        0x54 => 'n',
        0x5c => 'o',
        0x73 => 'P',
        0x6e => 'y',
        0x50 => 'r',
        0x31 => 'T',
        0x30 => 'I',
        0x40 => '-',
        0x08 => '_',
        _ => '?',
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role};

use crate::sensors::{self, FINGER, SensorBoard};

/// A level as the machine's keys set it: `LEV`, then for the blitz levels of MM IV and MM V
/// `LEV` again, a digit, `ENT`. The B&P steps LEV through its blitz and tournament levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Levels 0 to 9: 0 the quickest; the higher ones are for analysis.
    Normal(u8),
    /// MM IV and MM V's blitz levels, 1 to 8; the B&P's (`bl`), 1 to 6.
    Blitz(u8),
    /// The B&P's tournament levels (`pl`), 1 to 6.
    Play(u8),
    /// MM IV Rebel's level 8: so many seconds a move, 1 to 999.
    Seconds(u16),
}

impl Default for Level {
    fn default() -> Self {
        Level::Normal(1)
    }
}

impl Level {
    /// A level as Ronco's interfaces write it: `3` or `le 3`, `bl 2`, `pl 4`, `8 030` (level 8
    /// and its seconds).
    pub fn parse(text: &str) -> Option<Level> {
        let value = text.trim().to_ascii_lowercase();
        let digit = |text: &str| text.trim().parse::<u8>().ok();
        if let Some(n) = value.strip_prefix("bl") {
            return digit(n).filter(|n| (1..=8).contains(n)).map(Level::Blitz);
        }
        if let Some(n) = value.strip_prefix("pl") {
            return digit(n).filter(|n| (1..=6).contains(n)).map(Level::Play);
        }
        if let Some(n) = value.strip_prefix("le") {
            return digit(n).filter(|&n| n <= 9).map(Level::Normal);
        }
        if let Some(seconds) = value.strip_prefix('8')
            && let Some(seconds) = seconds.strip_prefix([' ', '-', ',', ';', ':', '/', '.'])
        {
            return seconds
                .trim()
                .parse::<u16>()
                .ok()
                .filter(|s| (1..=999).contains(s))
                .map(Level::Seconds);
        }
        digit(&value).filter(|&n| n <= 9).map(Level::Normal)
    }
}

impl std::str::FromStr for Level {
    type Err = ();

    fn from_str(text: &str) -> Result<Level, ()> {
        Level::parse(text).ok_or(())
    }
}

/// A machine playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Mephisto {
    model: Model,
    fresh: Machine,
    level: Level,
    follower: Follower<Machine>,
}

impl Mephisto {
    /// The machine from its set's ROMs in order (`rom::load_set`), at `level`.
    pub fn new(model: Model, rom: &[u8], level: Level) -> Mephisto {
        Mephisto {
            model,
            fresh: Machine::new(model, rom),
            level,
            follower: Follower::default(),
        }
    }

    /// The machine with an opening library module in its slot (HG 240, MM V's HG 550).
    #[must_use]
    pub fn with_module(mut self, module: &[u8]) -> Mephisto {
        self.fresh = self.fresh.clone().with_module(module);
        self
    }

    /// The wall clock the machine keeps in step with in real time (the host's by default; a
    /// test's).
    pub fn set_time(&mut self, time: Arc<dyn Time>) {
        self.follower.set_time(time);
    }

    /// The machine switched on during the player's turn: its time (seconds), if it is live.
    pub fn live_seconds(&self) -> Option<f64> {
        self.follower.live_seconds()
    }

    /// The machine's move in `position` after the game `history`, or `None` if it cannot follow
    /// the game (it did not start from the starting position, or its own move was replaced),
    /// or was stopped.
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

/// The display's first three digits read `bl_` or `pl_`, the B&P's level pages.
fn bup_page(display: [u8; 4], play: bool) -> bool {
    let first = if play { 0x73 } else { 0x7c };
    display[0] & 0x7f == first && display[1] & 0x7f == 0x38 && display[2] & 0x7f == 0x08
}

impl Machine {
    /// Sets the level after LEV, as Ronco's interfaces do.
    pub fn set_level(&mut self, level: Level, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model.bup_keys() {
            // LEV until the page is shown, then the digit, ENT.
            let (play, n) = match level {
                Level::Play(n) => (true, n),
                Level::Normal(n) | Level::Blitz(n) => (false, n),
                Level::Seconds(_) => (false, 2),
            };
            for _ in 0..12 {
                self.press(Key::Lev, 0.5, stop)?;
                if bup_page(self.display(), play) {
                    break;
                }
            }
            self.press(Key::digit(n.clamp(1, 6)), FINGER, stop)?;
            return self.press(Key::Ent, FINGER, stop);
        }
        self.press(Key::Lev, FINGER, stop)?;
        match level {
            Level::Normal(n) => self.press(Key::digit(n), FINGER, stop)?,
            Level::Blitz(n) | Level::Play(n) => {
                self.press(Key::Lev, FINGER, stop)?;
                self.press(Key::digit(n), FINGER, stop)?;
            }
            Level::Seconds(seconds) => {
                self.press(Key::digit(8), FINGER, stop)?;
                for d in [seconds / 100, seconds / 10 % 10, seconds % 10] {
                    self.press(Key::digit(d as u8), FINGER, stop)?;
                }
                self.press(Key::Ent, FINGER, stop)?;
                return self.press(Key::Cl, FINGER, stop);
            }
        }
        self.press(Key::Ent, FINGER, stop)
    }
}

/// The machine switched on and set to `level`, at the starting position.
fn switched_on(fresh: &Machine, level: Level, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    if m.model.bup_keys() {
        // Reset until the White LED is lit (Ronco's interface), then CL.
        for _ in 0..5 {
            if m.status_leds() & 0x02 != 0 {
                break;
            }
            m.reset();
            m.run(1.0, stop)?;
        }
        m.press(Key::Cl, FINGER, stop)?;
        m.run(1.0, stop)?;
        if level != Level::Blitz(2) {
            m.set_level(level, stop)?;
        }
        return Ok(m);
    }
    if m.model.mm2() {
        // Reset until it shows `P` and its LED 5 (Ronco's interface).
        for _ in 0..5 {
            if m.status_leds() & 0x20 != 0 && m.display()[0] & 0x7f == 0x73 {
                break;
            }
            m.reset();
            m.run(1.0, stop)?;
        }
        if level != Level::Normal(1) {
            m.set_level(level, stop)?;
        }
        return Ok(m);
    }
    m.set_level(level, stop)?;
    Ok(m)
}

/// Looks a piece of the B&P or MM II stays lit alone, its move not on the display, before it
/// is lifted.
const ALONE: u32 = 5;

/// The piece a Mephisto's display names: D(ame), T(urm), L(äufer), S(pringer).
fn promotion_letter(segments: u8) -> Option<Role> {
    match segments & 0x7f {
        0x5e => Some(Role::Queen),
        0x31 => Some(Role::Rook),
        0x38 => Some(Role::Bishop),
        0x6d => Some(Role::Knight),
        _ => None,
    }
}

/// The square two digits of the display name: a file's letter, a rank's digit.
fn display_square(file: u8, rank: u8) -> Option<Square> {
    const FILES: [u8; 8] = [0x77, 0x7c, 0x39, 0x5e, 0x79, 0x71, 0x3d, 0x76];
    const RANKS: [u8; 8] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f];
    let file = FILES.iter().position(|&f| f == file & 0x7f)?;
    let rank = RANKS.iter().position(|&r| r == rank & 0x7f)?;
    Some(Square::from_coords(
        shakmaty::File::new(file as u32),
        Rank::new(rank as u32),
    ))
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

    /// INFO, 1, then 0 to the next page, INFO to close (Ronco's interface for MM IV, Rebel 5);
    /// the B&P and MM II show their promotion unasked.
    fn promotion_pages(&self) -> Option<(&'static [Key], Key, Key)> {
        if self.model.move_on_display() {
            return None;
        }
        Some((&[Key::Info, Key::A1], Key::White, Key::Info))
    }

    fn promotion_key(&self, role: Role) -> Key {
        match role {
            Role::Rook => Key::D4,
            Role::Bishop => Key::C3,
            Role::Knight => Key::B2,
            _ => Key::E5,
        }
    }

    /// Two LEDs lit: a piece of the side to move, and where it goes (a castling shows the
    /// king's move; a promotion's piece is asked once the move is shown). The B&P and MM II
    /// light the piece's square alone and show the move on the display (`E7E5`), as Ronco's
    /// interfaces read it; their promotion lights both squares and shows its piece (`Pr d`); a
    /// move that mates may light both squares, the display left as it was; an announcement
    /// (`MAT`, ` M 1`) lights the piece's square alone, and the piece is lifted.
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        // The first machines here read every LED seen lit; the others, those lit for a while.
        let (seen, steady) = (self.take_lit(), self.take_steady());
        let lit = if matches!(self.model, Model::Rebel5 | Model::Mm4 | Model::Mm5) {
            seen
        } else {
            steady
        };
        if self.model.move_on_display() {
            // The piece lifted: the square it goes to lights.
            if let Some(from) = self.lifted {
                let to = (lit & !Bitboard::from_square(from)).single_square()?;
                return crate::follow::move_from_to(position, from, to, None);
            }
            let digits = self.display();
            let shown = (
                display_square(digits[0], digits[1]),
                display_square(digits[2], digits[3]),
            );
            // A piece lit alone, no move on the display: an announcement (`MAT`, ` M 1`), the
            // piece lifted after a while ([`SensorBoard::between_looks`]).
            let alone = (shown.0.is_none() && lit.count() == 1)
                .then(|| (lit & position.us()).single_square())
                .flatten();
            self.alone = match (alone, self.alone) {
                (Some(square), Some((before, looks))) if square == before => {
                    Some((square, looks + 1))
                }
                (alone, _) => alone.map(|square| (square, 1)),
            };
            if digits[0] & 0x7f == 0x73 && digits[1] & 0x7f == 0x50 {
                let from = (lit & position.us()).single_square()?;
                let to = (lit & !Bitboard::from_square(from)).single_square()?;
                let m =
                    crate::follow::move_from_to(position, from, to, promotion_letter(digits[3]))?;
                return m.is_promotion().then_some(m);
            }
            if let (Some(from), Some(to)) = shown {
                if !lit.contains(from) || !position.us().contains(from) {
                    return None;
                }
                return crate::follow::move_from_to(position, from, to, None);
            }
            // A move that mates may light its two squares, the display left as it was.
        }
        let from = (lit & position.us()).single_square()?;
        let to = (lit & !Bitboard::from_square(from)).single_square()?;
        crate::follow::move_from_to(position, from, to, None)
    }

    /// The B&P's or MM II's piece lit alone for a while, its move not on the display, is lifted
    /// as a player would: the square it goes to lights.
    fn between_looks(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.lifted.is_none()
            && let Some((from, looks)) = self.alone
            && looks >= ALONE
        {
            self.lifted = Some(from);
            self.alone = None;
            self.set_square(from, false, sensors::HAND, stop)?;
        }
        Ok(())
    }

    /// The B&P and MM II take the piece's key alone (Ronco's interfaces).
    fn promotion_entered(&self) -> bool {
        self.promotion_pages().is_some()
    }

    /// The B&P and MM II wait for their own promotion's piece on its key, `Pr` and the piece
    /// shown until then (Ronco's interfaces).
    fn own_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if !self.model.move_on_display() {
            return Ok(());
        }
        self.run(0.5, stop)?;
        let key = self.promotion_key(role);
        self.press(key, FINGER, stop)
    }

    /// A second, as Ronco's plugin waits once a move shows (MM IV Rebel, like the Polgar,
    /// misses a capture made at once); none for the first machines here, as they were.
    fn settle(&self) -> f64 {
        if matches!(self.model, Model::Rebel5 | Model::Mm4 | Model::Mm5) {
            0.0
        } else {
            1.0
        }
    }

    /// The B&P and MM II flash their promotion's square: longer looks.
    fn look(&self) -> f64 {
        if self.model.move_on_display() {
            0.6
        } else {
            sensors::LOOK
        }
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

    /// ENT; on the B&P, the colour of its LED first (Ronco's interface).
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model.bup_keys() {
            let status = self.status_leds();
            if status & 0x01 != 0 {
                self.press(Key::Black, FINGER, stop)?;
            } else if status & 0x02 != 0 {
                self.press(Key::White, FINGER, stop)?;
            }
        }
        self.press(Key::Ent, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        (self.alone, self.lifted) = (None, None);
        let shown = sensors::answer(self, position, longest, stop);
        (self.alone, self.lifted) = (None, None);
        shown
    }
}

impl Engine for Mephisto {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: as Ronco's interfaces write it ([`Level::parse`]).
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = Level::parse(value)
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
