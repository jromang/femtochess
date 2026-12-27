//! Hegener + Glaser's Mephisto machines of the third generation, with the two-line LCD: the
//! 16 and 32 bit modules for the modular boards (Almeria 1988, Portorose 1989, Lyon 1990,
//! Vancouver 1991, Genius 1993, and Richard Lang's London upgrade of 1996), the tournament
//! machines on a 68030 (TM Lyon, TM Vancouver, TM London…), and the Berlin and Berlin
//! Professional. The hardware follows MAME's drivers (`src/mame/hegenerglaser/modular.cpp`,
//! `modular_tm.cpp`, `berlin.cpp`, `mboard.cpp`, `mdisplay2.cpp`; BSD-3-Clause, copyright Dirk
//! Verwiebe, Cowering, Sandro Ronco, hap):
//!
//! - a 68000 at 12.288 MHz (16 bit modules, Berlin), a 68020 at 12.288 MHz (32 bit modules), a
//!   68EC020 at 24.576 MHz (Berlin Professional), a 68EC030 at 33.333 or 66.666 MHz (Genius, 20 wait
//!   cycles on each read of its ROM), a 68030 at 36 MHz (the V tournament machines) or 50 MHz
//!   (the T ones, with 8 MB of RAM);
//! - a periodic interrupt held until acknowledged: 600 Hz at level 3 on the 16 bit modules,
//!   750 Hz on the 32 bit ones, 375 Hz on the Genius and the tournament machines, 750 Hz at
//!   level 2 on the Berlins. The accelerated 68020 modules and 68000 Berlins run at
//!   24.576 MHz with 1500 Hz interrupts, except Berlin London which retains 750 Hz;
//! - the magnet sensor board of the modular machines ([`crate::machines::mephisto::mm2`]): ranks selected
//!   with a low bit, a low bit per occupied square, the LEDs through the same selection; the
//!   Berlins' board of buttons instead, a high bit per square pressed, read with the keys;
//! - the display module: an HD44780 with two lines of 16 characters (the pieces are its own
//!   characters 1 to 4), written through a latch, and 8 KB of battery-backed RAM;
//! - six keys: ENT, CL and four arrows that move in the menus.
//!
//! The tournament machines copy their ROM into the RAM at 0 after the reset, and run from it.
//! The programs are all Richard Lang's. Each one shows its move on the board's LEDs (its piece's
//! square and where it goes) and on the display, with the piece of a promotion.
//!
//! Almeria 32 Bit (`alm32`, version 0.12) and Almeria 16 Bit version 0.121
//! (`alm16a`) read a frame of their own below the stack pointer, where the
//! interrupt's frame lands if the interrupt comes in those few instructions; it then stops on a
//! CPU error (`VECT ERROR`), in a game now and then. Version 0.13 (`alm16`) and the Portorose
//! reserve room for that frame. See [`reserve_frame`] for the equivalent adjustment at load time.
//!
//! The ROMs come from MAME's sets (`engines/retro/van32.zip`…), never from this repository.

mod play;

use std::sync::{Arc, Mutex};

use m68k::{IackResponse, Processor, Size};
use shakmaty::Bitboard;

use crate::cpu::bus68k::{Bus68k, Io68k, Pins};
use crate::cpu::run::run68k::{Timebase, ranks_of};
use crate::devices::board::START;
use crate::devices::hd44780::Hd44780;
use crate::devices::led_sampler::{BOARD_SHARE, LedSampler};
use crate::follow::Clocked;
pub use crate::follow::Halt;
use crate::rom::VerifiedSet;

models! {
    /// The machines of this family, by their ROM set.
    pub enum Model {
        Alm16 = "alm16",
        Alm16a = "alm16a",
        Alm32 = "alm32",
        Alm32Oc = "alm32_oc",
        Alm32OcAlt = "alm32_oc_alt",
        Port32 = "port32",
        Port32Oc = "port32_oc",
        Port32a = "port32a",
        Port32aOc = "port32a_oc",
        Port32b = "port32b",
        Port32bOc = "port32b_oc",
        Port16 = "port16",
        Lyon32 = "lyon32",
        Lyon32Oc = "lyon32_oc",
        Lyon16 = "lyon16",
        Lyon16a = "lyon16a",
        Van32 = "van32",
        Van32Oc = "van32_oc",
        Van16 = "van16",
        Gen32 = "gen32",
        Gen32Oc = "gen32_oc",
        Gen32a = "gen32a",
        Gen32aOc = "gen32a_oc",
        Gen32l = "gen32l",
        Gen32lOc = "gen32l_oc",
        Lond32 = "lond32",
        Lond32Oc = "lond32_oc",
        Lond16 = "lond16",
        Port32t = "port32t",
        Lyon32t = "lyon32t",
        Lyon32t8 = "lyon32t8",
        Van32t = "van32t",
        Van32t8 = "van32t8",
        Berl32t8p = "berl32t8p",
        Lond32t = "lond32t",
        Lond32t8 = "lond32t8",
        Berl16 = "berl16",
        Berl16Oc = "berl16_oc",
        Berl16a = "berl16a",
        Berl16aOc = "berl16a_oc",
        Berl16l = "berl16l",
        Berl16lOc = "berl16l_oc",
        Berlinp = "berlinp",
        Berlinpl = "berlinpl",
    }
}

/// The boards the programs run on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Board {
    /// A 16 bit module: a 68000 at 12.288 MHz, I/O at `$800000` and up.
    M16,
    /// A 32 bit module: a 68020 at 12.288 MHz, I/O at `$80000000` and up.
    M32,
    /// The Genius module with a 68EC030.
    Genius,
    /// A tournament machine for sale: a 68030 at 36 MHz, 2 MB of RAM.
    TmV,
    /// A tournament machine: a 68030 at 50 MHz, 8 MB of RAM.
    TmT,
    /// The Berlin 68000: a 68000 at 12.288 or 24.576 MHz, a board of buttons.
    Berlin,
    /// The Berlin Professional: a 68EC020 at 24.576 MHz, a board of buttons.
    BerlinPro,
}

impl Model {
    fn is_almeria32(self) -> bool {
        matches!(self, Self::Alm32 | Self::Alm32Oc | Self::Alm32OcAlt)
    }

    fn board(self) -> Board {
        match self {
            Model::Alm16
            | Model::Alm16a
            | Model::Port16
            | Model::Lyon16
            | Model::Lyon16a
            | Model::Van16
            | Model::Lond16 => Board::M16,
            Model::Alm32
            | Model::Alm32Oc
            | Model::Alm32OcAlt
            | Model::Port32
            | Model::Port32a
            | Model::Port32b
            | Model::Lyon32
            | Model::Van32
            | Model::Lond32
            | Model::Port32Oc
            | Model::Port32aOc
            | Model::Port32bOc
            | Model::Lyon32Oc
            | Model::Van32Oc
            | Model::Lond32Oc => Board::M32,
            Model::Gen32
            | Model::Gen32a
            | Model::Gen32l
            | Model::Gen32Oc
            | Model::Gen32aOc
            | Model::Gen32lOc => Board::Genius,
            Model::Port32t | Model::Lyon32t | Model::Van32t | Model::Lond32t => Board::TmV,
            Model::Lyon32t8 | Model::Van32t8 | Model::Berl32t8p | Model::Lond32t8 => Board::TmT,
            Model::Berl16
            | Model::Berl16a
            | Model::Berl16l
            | Model::Berl16Oc
            | Model::Berl16aOc
            | Model::Berl16lOc => Board::Berlin,
            Model::Berlinp | Model::Berlinpl => Board::BerlinPro,
        }
    }

    fn accelerated_module(self) -> bool {
        matches!(
            self,
            Self::Alm32Oc
                | Self::Alm32OcAlt
                | Self::Port32Oc
                | Self::Port32aOc
                | Self::Port32bOc
                | Self::Lyon32Oc
                | Self::Van32Oc
                | Self::Lond32Oc
        )
    }

    /// The CPU clock. Model the CB-Emu 24 and 66 MHz profiles at twice the
    /// standard crystal rate.
    pub fn clock(self) -> u64 {
        if self.accelerated_module()
            || matches!(self, Self::Berl16Oc | Self::Berl16aOc | Self::Berl16lOc)
        {
            return 24_576_000;
        }
        match self.board() {
            Board::M16 | Board::M32 | Board::Berlin => 12_288_000,
            Board::BerlinPro => 24_576_000,
            Board::Genius if matches!(self, Self::Gen32Oc | Self::Gen32aOc | Self::Gen32lOc) => {
                66_666_000
            }
            Board::Genius => 33_333_000,
            Board::TmV => 36_000_000,
            Board::TmT => 50_000_000,
        }
    }

    /// The periodic interrupt: its frequency and its level.
    fn interrupt(self) -> (u32, u8) {
        // The modified 68020 modules and 1992 Berlin ROMs double their
        // timer divisors. With the original interrupt rate their chess
        // clocks run at half speed. Berlin London keeps its original ROM.
        if matches!(self, Self::Berl16Oc | Self::Berl16aOc) {
            return (1500, 2);
        }
        match self.board() {
            Board::M16 => (600, 3),
            Board::M32 if self.accelerated_module() => (1500, 3),
            Board::M32 => (750, 3),
            Board::Genius | Board::TmV | Board::TmT => (375, 3),
            Board::Berlin | Board::BerlinPro => (750, 2),
        }
    }

    /// The 68000 machines' two ROMs are interleaved (even bytes, then odd), the others' one ROM
    /// is whole: the bytes the CPU reads from address 0 (`set`: the set's ROMs in order,
    /// `rom::load_set`).
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        match self.board() {
            Board::M16 | Board::Berlin => {
                let (even, odd) = set.split_at(set.len() / 2);
                crate::image::interleave(even, odd)
            }
            _ => set.to_vec(),
        }
    }

    /// The program shows its own move only on the LCD (the board of buttons does not follow
    /// the pieces).
    fn buttons(self) -> bool {
        matches!(self.board(), Board::Berlin | Board::BerlinPro)
    }
}

/// The keys of the display module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Ent,
    Cl,
    Up,
    Down,
    Left,
    Right,
}

/// Where a board reads its keys: the port (0 to 2, MAME's `KEY1` to `KEY3`) and the bit in its
/// byte that the program reads.
fn port_bit(board: Board, button: Button) -> (usize, u8) {
    match board {
        Board::M16 => match button {
            Button::Left => (0, 0x01),
            Button::Ent => (0, 0x02),
            Button::Right => (1, 0x01),
            Button::Up => (1, 0x02),
            Button::Down => (2, 0x01),
            Button::Cl => (2, 0x02),
        },
        Board::M32 => match button {
            Button::Right => (0, 0x40),
            Button::Cl => (0, 0x80),
            Button::Down => (1, 0x40),
            Button::Up => (1, 0x80),
            Button::Left => (2, 0x40),
            Button::Ent => (2, 0x80),
        },
        Board::Genius => match button {
            Button::Ent => (0, 0x01),
            Button::Left => (0, 0x02),
            Button::Up => (1, 0x01),
            Button::Down => (1, 0x02),
            Button::Cl => (2, 0x01),
            Button::Right => (2, 0x02),
        },
        Board::TmV | Board::TmT => match button {
            Button::Left => (0, 0x01),
            Button::Ent => (0, 0x02),
            Button::Right => (1, 0x01),
            Button::Up => (1, 0x02),
            Button::Down => (2, 0x01),
            Button::Cl => (2, 0x02),
        },
        Board::Berlin | Board::BerlinPro => match button {
            Button::Ent => (0, 0x01),
            Button::Cl => (0, 0x02),
            Button::Up => (0, 0x04),
            Button::Down => (0, 0x08),
            Button::Left => (0, 0x10),
            Button::Right => (0, 0x20),
        },
    }
}

// ---- The memory and the I/O ----

/// A region of memory: its first address and its bytes.
#[derive(Clone)]
struct Region<T> {
    base: u32,
    bytes: T,
}

/// The memories.
#[derive(Clone)]
struct Memory {
    /// The address lines: 24 on the 68000 and 68EC020, 32 on the others.
    address_mask: u32,
    rom: Region<Arc<[u8]>>,
    /// Wait cycles of a read of the ROM (the Genius's).
    rom_wait: u32,
    /// The program's RAM (the tournament machines' at 0: the ROM is read there until the CPU
    /// has its reset vectors).
    ram: Region<Vec<u8>>,
    /// The Genius's second RAM is private to each snapshot.
    ram2: Region<Vec<u8>>,
    /// The tournament machines' 2 or 8 MiB search table at $80000000.
    /// Like the Fidelity hash RAM, keep the current table on takeback.
    /// Cloning the 8 MiB bank per ply exhausts the board's PSRAM.
    table: Option<Arc<Mutex<Vec<u8>>>>,
}

impl Memory {
    /// The CPU's bus: the ROM, the RAMs, the I/O.
    fn bus<'a>(
        &'a mut self,
        pins: &'a mut Pins,
        io: &'a mut Io,
        table: Option<&'a mut Vec<u8>>,
    ) -> Bus68k<'a> {
        let bank = table.unwrap_or(&mut self.ram2.bytes);
        // The tournament hash RAM and high ROM are disjoint. Give the
        // RAM the first extra slot so the JIT can borrow it directly.
        #[cfg(feature = "m68k-jit")]
        let berlin = io.board == Board::Berlin;
        let bus = Bus68k::new(self.address_mask, pins, io)
            .ram(self.ram.base, &mut self.ram.bytes, 0)
            .ram(self.ram2.base, bank, 0)
            .rom(self.rom.base, &self.rom.bytes, self.rom_wait);
        #[cfg(feature = "m68k-jit")]
        let bus = {
            let mut bus = bus;
            if berlin {
                crate::cpu::jit68k::Classic::attach_berlin(&mut bus, &self.rom.bytes);
            }
            bus
        };
        bus
    }
}

/// The I/O.
#[derive(Clone)]
struct Io {
    board: Board,
    #[cfg(feature = "m68k-jit")]
    profile: Option<&'static crate::cpu::jit68k::JitProfile>,
    /// The display module's battery-backed RAM.
    nvram: Box<[u8; 0x2000]>,
    lcd: Hd44780,
    /// The display module's data latch and control lines (bit 1 strobes the LCD, bit 0 tells
    /// data from instructions; bit 7 deselects the Berlins' keys).
    latch: u8,
    control: u8,
    /// The board's rank selection (a low bit selects).
    mux: u8,
    /// The board LEDs' byte.
    leds: u8,
    /// The occupied squares as the sensors see them, or the squares pressed on a board of
    /// buttons.
    squares: Bitboard,
    /// Keys held down, by port (bits as the program reads them).
    keys: [u8; 3],
    /// Board LEDs seen at the looks.
    lit: LedSampler<8, 64>,
}

impl Io {
    /// The magnet board's sensors for the selected ranks: a low bit per occupied square.
    fn sensors(&self) -> u8 {
        let mut data = 0xff;
        let selected = self.squares.0 & ranks_of(self.mux);
        for rank in 0..8 {
            data &= !((selected >> (8 * rank)) as u8);
        }
        data
    }

    /// The Berlins' input: a high bit per square pressed on the selected ranks, and the keys
    /// unless the display's control deselects them.
    fn berlin_input(&self) -> u8 {
        let keys = if self.control & 0x80 == 0 {
            self.keys[0]
        } else {
            0
        };
        !self.sensors() | keys
    }

    /// A key port's byte as the program reads it: active high, except the 32 bit modules'.
    fn key_port(&self, port: usize) -> u8 {
        if self.board == Board::M32 {
            !self.keys[port] & 0xc0
        } else {
            self.keys[port]
        }
    }

    fn display_latch(&mut self, data: u8) {
        self.latch = data;
    }

    fn display_control(&mut self, data: u8) {
        if data & 0x02 != 0 && self.control & 0x02 == 0 {
            self.lcd.write(data & 0x01 != 0, self.latch);
        }
        self.control = data;
    }

    fn mux_w(&mut self, data: u8) {
        self.mux = data;
    }

    fn led_w(&mut self, data: u8) {
        self.leds = data;
    }

    /// A byte of the I/O (what is not ROM or RAM); 0 where nothing answers.
    fn read_io(&mut self, a: u32) -> u8 {
        match self.board {
            Board::M16 => match a {
                0x80_0000..=0x80_3fff if a & 1 == 0 => self.nvram[((a >> 1) & 0x1fff) as usize],
                0xc0_0000 => self.sensors(),
                0xf0_0000..=0xf0_000b if a & 1 == 0 => self.key_port(((a >> 2) & 3) as usize),
                _ => 0,
            },
            Board::M32 => match a {
                0x8000_00ec..=0x8000_00ef if a & 3 == 2 => self.key_port(0),
                0x8000_00f4..=0x8000_00f7 if a & 3 == 2 => self.key_port(1),
                0x8000_00f8..=0x8000_00fb if a & 3 == 2 => self.key_port(2),
                0x8000_00fc => self.sensors(),
                0xa800_0000..=0xa800_7fff if a & 3 == 0 => self.nvram[((a >> 2) & 0x1fff) as usize],
                _ => 0,
            },
            Board::Genius => match a {
                0xc000_0000 => self.sensors(),
                0xe800_0000..=0xe800_7fff if a & 3 == 0 => self.nvram[((a >> 2) & 0x1fff) as usize],
                0xf000_0004 => self.key_port(0),
                0xf000_0008 => self.key_port(1),
                0xf000_0010 => self.key_port(2),
                _ => 0,
            },
            Board::TmV | Board::TmT => match a {
                0xfc00_0000..=0xfc00_1fff => self.nvram[(a & 0x1fff) as usize],
                0xfc02_0004 => self.key_port(0),
                0xfc02_0008 => self.key_port(1),
                0xfc02_0010 => self.key_port(2),
                0xfc0c_0000 => self.sensors(),
                _ => 0,
            },
            Board::Berlin => match a {
                0x90_0000..=0x90_3fff if a & 1 == 0 => self.nvram[((a >> 1) & 0x1fff) as usize],
                0xa0_0000 => self.berlin_input(),
                _ => 0,
            },
            Board::BerlinPro => match a {
                0x80_0000 => self.berlin_input(),
                0xd0_0000..=0xd0_7fff if a & 3 == 0 => self.nvram[((a >> 2) & 0x1fff) as usize],
                _ => 0,
            },
        }
    }

    fn write_io(&mut self, a: u32, data: u8) {
        match self.board {
            Board::M16 => match a {
                0x80_0000..=0x80_3fff if a & 1 == 0 => {
                    self.nvram[((a >> 1) & 0x1fff) as usize] = data;
                }
                0xc8_0000 => self.mux_w(data),
                0xd0_0000 => self.led_w(data),
                0xd8_0000 => self.display_latch(data),
                0xd8_0008 => self.display_control(data),
                _ => {}
            },
            Board::M32 => match a {
                0x8800_0000 | 0x8800_0004 => self.mux_w(data),
                0x9000_0000 | 0x9000_0004 => self.led_w(data),
                0xa000_0000 => self.display_latch(data),
                0xa000_0010 => self.display_control(data),
                0xa800_0000..=0xa800_7fff if a & 3 == 0 => {
                    self.nvram[((a >> 2) & 0x1fff) as usize] = data;
                }
                _ => {}
            },
            Board::Genius => match a {
                0xc800_0004 => self.mux_w(data),
                0xd000_0004 => self.led_w(data),
                0xe000_0000 => self.display_latch(data),
                0xe000_0010 => self.display_control(data),
                0xe800_0000..=0xe800_7fff if a & 3 == 0 => {
                    self.nvram[((a >> 2) & 0x1fff) as usize] = data;
                }
                _ => {}
            },
            Board::TmV | Board::TmT => match a {
                0xfc00_0000..=0xfc00_1fff => self.nvram[(a & 0x1fff) as usize] = data,
                0xfc04_0000 => self.display_latch(data),
                0xfc06_0000 => self.display_control(data),
                0xfc08_0000 => self.mux_w(data),
                0xfc0a_0000 => self.led_w(data),
                _ => {}
            },
            Board::Berlin => match a {
                0x90_0000..=0x90_3fff if a & 1 == 0 => {
                    self.nvram[((a >> 1) & 0x1fff) as usize] = data;
                }
                0xb0_0000 => self.mux_w(data),
                0xc0_0000 => self.display_latch(data),
                0xd0_0008 => self.display_control(data),
                0xe0_0000 => self.led_w(data),
                _ => {}
            },
            Board::BerlinPro => match a {
                0x90_0000 => self.mux_w(data),
                0xa0_0000 => self.led_w(data),
                0xb0_0000 => self.display_control(data),
                0xc0_0000 => self.display_latch(data),
                0xd0_0000..=0xd0_7fff if a & 3 == 0 => {
                    self.nvram[((a >> 2) & 0x1fff) as usize] = data;
                }
                _ => {}
            },
        }
    }
}

impl Model {
    #[cfg(feature = "m68k-jit")]
    fn jit_profile(&self) -> Option<&'static crate::cpu::jit68k::JitProfile> {
        Some(match self.board() {
            Board::M32 if self.is_almeria32() => &crate::cpu::jit68k::ALMERIA,
            Board::M32 => &crate::cpu::jit68k::MODULE,
            Board::BerlinPro => &crate::cpu::jit68k::BERLIN_PRO,
            Board::TmV | Board::TmT => &crate::cpu::jit68k::TOURNAMENT,
            Board::Genius => &crate::cpu::jit68k::GENIUS,
            Board::M16 | Board::Berlin => return None,
        })
    }
}

impl Io68k for Io {
    #[cfg(feature = "m68k-jit")]
    fn jit_profile(&self) -> Option<&'static crate::cpu::jit68k::JitProfile> {
        self.profile
    }

    fn read(&mut self, _pins: &mut Pins, a: u32, size: Size) -> u32 {
        match size {
            Size::Byte => u32::from(self.read_io(a)),
            Size::Word => u32::from(self.read_io(a)) << 8 | u32::from(self.read_io(a + 1)),
            Size::Long => {
                u32::from(self.read_io(a)) << 24
                    | u32::from(self.read_io(a + 1)) << 16
                    | u32::from(self.read_io(a + 2)) << 8
                    | u32::from(self.read_io(a + 3))
            }
        }
    }

    fn write(&mut self, _pins: &mut Pins, a: u32, size: Size, value: u32) {
        let count = size.bytes();
        for i in 0..count {
            let shift = 8 * (count - 1 - i);
            self.write_io(a.wrapping_add(i), (value >> shift) as u8);
        }
    }

    /// The interrupt is acknowledged: the line drops (MAME's `irq3_line_hold`).
    fn iack(&mut self, pins: &mut Pins, _level: u8) -> IackResponse {
        pins.ipl = 0;
        IackResponse::Autovector
    }

    /// The board LEDs lit now: a selected rank and a set bit of the LED byte for the file.
    fn sample(&mut self) {
        self.lit.sample(u32::from(!self.mux), u32::from(self.leds));
    }
}

// ---- The machine ----

/// A Mephisto with the two-line display, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Processor,
    mem: Memory,
    pins: Pins,
    io: Io,
    time: Timebase,
}

debug_by_time!(Machine);

/// Almeria saves SP in A5, then uses the eight bytes below it as scratch
/// space. IRQ3 can overwrite them. Reserve those bytes as v0.13 does.
/// The routine already restores SP from A5 at its exit. Keeping the fix in
/// the private image lets the original CPU, interrupt timer and JIT agree.
fn reserve_frame(model: Model, image: &mut [u8]) {
    let (entry, base) = if model.is_almeria32() {
        // The 68020 copies its code into the last 128 KiB of RAM at reset.
        // Resume there so subsequent PC-relative calls stay in the copy.
        (0x36ac, 0x400e_0000)
    } else if model == Model::Alm16a {
        (0x35ca, 0)
    } else {
        return;
    };
    // The verified programs end in unused, erased space. Relocate the
    // prologue there so no branch into the body has to move.
    const STUB: usize = 0x1fff4;
    let Some((code, tail)) = image.split_at_mut_checked(STUB) else {
        return;
    };
    let Some(stub) = tail.first_chunk_mut::<12>() else {
        return;
    };
    let prologue = &mut code[entry..entry + 6];
    if prologue != [0x2a, 0x4f, 0x78, 0xff, 0x60, 0x3c] || *stub != [0xff; 12] {
        return;
    }
    let target = base + entry + 6 + usize::from(prologue[5]);
    stub[..4].copy_from_slice(&prologue[..4]);
    stub[4..6].copy_from_slice(&0x518f_u16.to_be_bytes()); // SUBQ.L #8,SP
    for (jump, address) in [(&mut stub[6..], target), (prologue, STUB)] {
        jump[..2].copy_from_slice(&0x4ef9_u16.to_be_bytes()); // JMP absolute long
        jump[2..].copy_from_slice(&(address as u32).to_be_bytes());
    }
}

impl Machine {
    /// The machine switched on, its pieces in the starting position (`rom`: the bytes the CPU
    /// reads from address 0, [`Model::image`]).
    pub fn new(model: Model, set: &VerifiedSet) -> Machine {
        let mut image = model.image(set.bytes());
        reserve_frame(model, &mut image);
        let rom = &image[..];
        let board = model.board();
        let region = |base: u32, size: usize| Region {
            base,
            bytes: vec![0; size],
        };
        let none = || Region {
            base: 0,
            bytes: Vec::new(),
        };
        let (ram, mut ram2) = match board {
            Board::M16 => (region(0x40_0000, 0x8_0000), none()),
            Board::M32 => (region(0x4000_0000, 0x10_0000), none()),
            Board::Genius => (region(0x8000_0000, 0x4_0000), region(0x4000_0000, 0x8_0000)),
            Board::TmV => (region(0, 0x4_0000), region(0x8000_0000, 0x20_0000)),
            Board::TmT => (region(0, 0x4_0000), region(0x8000_0000, 0x80_0000)),
            Board::Berlin => (region(0x80_0000, 0x8_0000), none()),
            Board::BerlinPro => (region(0x40_0000, 0x10_0000), none()),
        };
        let rom_base = if matches!(board, Board::TmV | Board::TmT) {
            0xf000_0000
        } else {
            0
        };
        let start = START;
        let table = matches!(board, Board::TmV | Board::TmT)
            .then(|| Arc::new(Mutex::new(std::mem::take(&mut ram2.bytes))));
        let mut mem = Memory {
            table,
            address_mask: match board {
                Board::M16 | Board::Berlin | Board::BerlinPro => 0xff_ffff,
                _ => 0xffff_ffff,
            },
            rom: Region {
                base: rom_base,
                bytes: Arc::from(rom),
            },
            rom_wait: if board == Board::Genius { 20 } else { 0 },
            ram,
            ram2,
        };
        let mut pins = Pins::default();
        let mut io = Io {
            board,
            #[cfg(feature = "m68k-jit")]
            profile: model.jit_profile(),
            nvram: Box::new([0; 0x2000]),
            lcd: Hd44780::default(),
            latch: 0,
            control: 0,
            mux: 0xff,
            leds: 0,
            squares: if model.buttons() {
                Bitboard::EMPTY
            } else {
                start
            },
            keys: [0; 3],
            lit: LedSampler::default(),
        };
        let mut cpu = Processor::new(match board {
            Board::M16 | Board::Berlin => m68k::Model::M68000,
            Board::M32 | Board::BerlinPro => m68k::Model::M68020,
            Board::Genius | Board::TmV | Board::TmT => m68k::Model::M68030,
        });
        if let Processor::M68k(cpu) = &mut cpu
            && board == Board::BerlinPro
        {
            cpu.address_mask = 0xff_ffff;
        }
        // The tournament machines read their reset vectors from the ROM, seen at 0 until then.
        let rom_base = mem.rom.base;
        mem.rom.base = 0;
        // Reset only fetches the two vectors from ROM.
        cpu.reset(&mut mem.bus(&mut pins, &mut io, None));
        mem.rom.base = rom_base;
        let (rate, level) = model.interrupt();
        Machine {
            model,
            cpu,
            mem,
            pins,
            io,
            time: Timebase::new(model.clock(), rate, level),
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The CPU's instructions since the machine was switched on.
    pub fn instructions(&self) -> u64 {
        self.time.instructions()
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(
        &mut self,
        button: Button,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let (port, bit) = port_bit(self.io.board, button);
        self.io.keys[port] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io.keys[port] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Lifts the piece on `square` (or puts one there), then waits `seconds`; on a board of
    /// buttons, presses the square (or lets it go).
    pub(crate) fn set_square(
        &mut self,
        square: shakmaty::Square,
        on: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.io.squares.set(square, on);
        self.run(seconds, stop)
    }

    /// The board LEDs seen lit since the last call.
    pub(crate) fn take_lit(&mut self) -> Bitboard {
        self.io.lit.take(BOARD_SHARE).squares()
    }

    /// The display's two lines, as the display RAM holds them: ASCII, and the program's own
    /// characters below 16 (the pieces).
    pub(crate) fn lines(&self) -> [[u8; 16]; 2] {
        [self.io.lcd.line(0), self.io.lcd.line(1)]
    }

    /// The display's two lines as text: the program's own characters as `?`.
    pub fn text(&self) -> String {
        let line = |l: [u8; 16]| -> String {
            l.iter()
                .map(|&c| {
                    if (0x20..0x7f).contains(&c) {
                        char::from(c)
                    } else {
                        '?'
                    }
                })
                .collect()
        };
        let [l0, l1] = self.lines();
        format!("{}|{}", line(l0), line(l1))
    }
}
