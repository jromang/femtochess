//! Hegener + Glaser's Mephisto machines of the third generation, with the two-line LCD: the
//! 16 and 32 bit modules for the modular boards (Almeria 1988, Portorose 1989, Lyon 1990,
//! Vancouver 1991, Genius 1993, and Richard Lang's London upgrade of 1996), the tournament
//! machines on a 68030 (TM Lyon, TM Vancouver, TM London…), and the Berlin and Berlin
//! Professional. The hardware follows MAME's drivers (`src/mame/hegenerglaser/modular.cpp`,
//! `modular_tm.cpp`, `berlin.cpp`, `mboard.cpp`, `mdisplay2.cpp`, and the HD44780 of
//! `src/devices/video/hd44780.cpp`; BSD-3-Clause, copyright Dirk Verwiebe, Cowering, Sandro
//! Ronco, hap):
//!
//! - a 68000 at 12.288 MHz (16 bit modules, Berlin), a 68020 at 12.288 MHz (32 bit modules), a
//!   68EC020 at 24.576 MHz (Berlin Professional), a 68EC030 at 33.333 or 66.666 MHz (Genius, 20 wait
//!   cycles on each read of its ROM), a 68030 at 36 MHz (the V tournament machines) or 50 MHz
//!   (the T ones, with 8 MB of RAM);
//! - a periodic interrupt held until acknowledged: 600 Hz at level 3 on the 16 bit modules,
//!   750 Hz on the 32 bit ones, 375 Hz on the Genius and the tournament machines, 750 Hz at
//!   level 2 on the Berlins. The accelerated 68020 modules and 68000 Berlins run at
//!   24.576 MHz with 1500 Hz interrupts, except Berlin London which retains 750 Hz;
//! - the magnet sensor board of the modular machines ([`crate::mephisto`]): ranks selected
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
//! Not here: the Almeria 32 Bit (`alm32`, version 0.12) and the Almeria 16 Bit version 0.121
//! (`alm16a`). Their program reads a frame of its own below the stack pointer, where the
//! interrupt's frame lands if the interrupt comes in those few instructions; it then stops on a
//! CPU error (`VECT ERROR`), in a game now and then. Version 0.13 (`alm16`) and the Portorose
//! reserve room for that frame.
//!
//! The ROMs come from MAME's sets (`engines/retro/van32.zip`…), never from this repository.

#[cfg(feature = "m68k-jit")]
mod profile;
#[cfg(all(test, feature = "m68k-jit"))]
pub(crate) use profile::BERLIN_PRO;
#[cfg(any(feature = "m68k-jit-check", all(test, feature = "m68k-jit")))]
pub(crate) use profile::{GENIUS, MODULE, TOURNAMENT};

use std::sync::{Arc, Mutex};
use std::time::Duration;

use m68k::{IackResponse, Processor, Size};
use shakmaty::{Bitboard, Rank};

use crate::bus68k::{Bus68k, Io68k, Pins};
pub use crate::follow::Halt;
use crate::run68k::{Leds, Timebase, ranks_of};

/// The machines of this family, by their ROM set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Alm16,
    Port32,
    Port32Oc,
    Port32a,
    Port32aOc,
    Port32b,
    Port32bOc,
    Port16,
    Lyon32,
    Lyon32Oc,
    Lyon16,
    Lyon16a,
    Van32,
    Van32Oc,
    Van16,
    Gen32,
    Gen32Oc,
    Gen32a,
    Gen32aOc,
    Gen32l,
    Gen32lOc,
    Lond32,
    Lond32Oc,
    Lond16,
    Port32t,
    Lyon32t,
    Lyon32t8,
    Van32t,
    Van32t8,
    Berl32t8p,
    Lond32t,
    Lond32t8,
    Berl16,
    Berl16Oc,
    Berl16a,
    Berl16aOc,
    Berl16l,
    Berl16lOc,
    Berlinp,
    Berlinpl,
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
    pub const ALL: [Model; 40] = [
        Model::Alm16,
        Model::Port32,
        Model::Port32Oc,
        Model::Port32a,
        Model::Port32aOc,
        Model::Port32b,
        Model::Port32bOc,
        Model::Port16,
        Model::Lyon32,
        Model::Lyon32Oc,
        Model::Lyon16,
        Model::Lyon16a,
        Model::Van32,
        Model::Van32Oc,
        Model::Van16,
        Model::Gen32,
        Model::Gen32Oc,
        Model::Gen32a,
        Model::Gen32aOc,
        Model::Gen32l,
        Model::Gen32lOc,
        Model::Lond32,
        Model::Lond32Oc,
        Model::Lond16,
        Model::Port32t,
        Model::Lyon32t,
        Model::Lyon32t8,
        Model::Van32t,
        Model::Van32t8,
        Model::Berl32t8p,
        Model::Lond32t,
        Model::Lond32t8,
        Model::Berl16,
        Model::Berl16Oc,
        Model::Berl16a,
        Model::Berl16aOc,
        Model::Berl16l,
        Model::Berl16lOc,
        Model::Berlinp,
        Model::Berlinpl,
    ];

    /// The ROM set, the name on the card (`van32.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Alm16 => "alm16",
            Model::Port32 => "port32",
            Model::Port32Oc => "port32_oc",
            Model::Port32a => "port32a",
            Model::Port32aOc => "port32a_oc",
            Model::Port32b => "port32b",
            Model::Port32bOc => "port32b_oc",
            Model::Port16 => "port16",
            Model::Lyon32 => "lyon32",
            Model::Lyon32Oc => "lyon32_oc",
            Model::Lyon16 => "lyon16",
            Model::Lyon16a => "lyon16a",
            Model::Van32 => "van32",
            Model::Van32Oc => "van32_oc",
            Model::Van16 => "van16",
            Model::Gen32 => "gen32",
            Model::Gen32Oc => "gen32_oc",
            Model::Gen32a => "gen32a",
            Model::Gen32aOc => "gen32a_oc",
            Model::Gen32l => "gen32l",
            Model::Gen32lOc => "gen32l_oc",
            Model::Lond32 => "lond32",
            Model::Lond32Oc => "lond32_oc",
            Model::Lond16 => "lond16",
            Model::Port32t => "port32t",
            Model::Lyon32t => "lyon32t",
            Model::Lyon32t8 => "lyon32t8",
            Model::Van32t => "van32t",
            Model::Van32t8 => "van32t8",
            Model::Berl32t8p => "berl32t8p",
            Model::Lond32t => "lond32t",
            Model::Lond32t8 => "lond32t8",
            Model::Berl16 => "berl16",
            Model::Berl16Oc => "berl16_oc",
            Model::Berl16a => "berl16a",
            Model::Berl16aOc => "berl16a_oc",
            Model::Berl16l => "berl16l",
            Model::Berl16lOc => "berl16l_oc",
            Model::Berlinp => "berlinp",
            Model::Berlinpl => "berlinpl",
        }
    }

    /// The machine's name for the screens: the program, its version or board when the set has
    /// several, and its year.
    pub fn name(self) -> &'static str {
        match self {
            Model::Alm16 => "Almeria 16 Bit 1988",
            Model::Port32 => "Portorose 32 Bit 1989",
            Model::Port32Oc => "Portorose 32 Bit (v1.04, 24 MHz) 1989",
            Model::Port32a => "Portorose 32 Bit (v1.03) 1989",
            Model::Port32aOc => "Portorose 32 Bit (v1.03, 24 MHz) 1989",
            Model::Port32b => "Portorose 32 Bit (v1.01) 1989",
            Model::Port32bOc => "Portorose 32 Bit (v1.01, 24 MHz) 1989",
            Model::Port16 => "Portorose 16 Bit 1989",
            Model::Lyon32 => "Lyon 32 Bit 1990",
            Model::Lyon32Oc => "Lyon 32 Bit (24 MHz) 1990",
            Model::Lyon16 => "Lyon 16 Bit 1990",
            Model::Lyon16a => "Lyon 16 Bit (v2.07) 1990",
            Model::Van32 => "Vancouver 32 Bit 1991",
            Model::Van32Oc => "Vancouver 32 Bit (24 MHz) 1991",
            Model::Van16 => "Vancouver 16 Bit 1991",
            Model::Gen32 => "Genius 68030 1993",
            Model::Gen32Oc => "Genius 68030 (v4.01, 66 MHz) 1993",
            Model::Gen32a => "Genius 68030 (v4.00) 1993",
            Model::Gen32aOc => "Genius 68030 (v4.00, 66 MHz) 1993",
            Model::Gen32l => "Genius 68030 (London) 1996",
            Model::Gen32lOc => "Genius 68030 (London, 66 MHz) 1996",
            Model::Lond32 => "London 32 Bit 1996",
            Model::Lond32Oc => "London 32 Bit (24 MHz) 1996",
            Model::Lond16 => "London 16 Bit 1996",
            Model::Port32t => "Portorose 68030 1989",
            Model::Lyon32t => "Lyon 68030 1990",
            Model::Lyon32t8 => "TM Lyon 1990",
            Model::Van32t => "Vancouver 68030 1991",
            Model::Van32t8 => "TM Vancouver 1991",
            Model::Berl32t8p => "TM Berlin (prototype) 1991",
            Model::Lond32t => "London 68030 1996",
            Model::Lond32t8 => "TM London 1996",
            Model::Berl16 => "Berlin 68000 1992",
            Model::Berl16Oc => "Berlin 68000 (v0.03, 24 MHz) 1992",
            Model::Berl16a => "Berlin 68000 (v0.02) 1992",
            Model::Berl16aOc => "Berlin 68000 (v0.02, 24 MHz) 1992",
            Model::Berl16l => "Berlin 68000 (London) 1996",
            Model::Berl16lOc => "Berlin 68000 (London, 24 MHz) 1996",
            Model::Berlinp => "Berlin Professional 1994",
            Model::Berlinpl => "Berlin Professional (London) 1996",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    fn board(self) -> Board {
        match self {
            Model::Alm16
            | Model::Port16
            | Model::Lyon16
            | Model::Lyon16a
            | Model::Van16
            | Model::Lond16 => Board::M16,
            Model::Port32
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
            Self::Port32Oc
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
    fn interrupt(self) -> (u64, u8) {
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
                crate::mephisto68k::interleave(even, odd)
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

// ---- The display ----

/// The HD44780 LCD controller, as far as the programs use it: its display RAM written in 8 bit
/// mode, the address counter moving after each write. What the program writes into the
/// character generator (the pieces' shapes) is not kept: the characters are read by number.
#[derive(Clone, Debug)]
struct Hd44780 {
    ddram: [u8; 0x80],
    /// The address counter.
    ac: u8,
    /// Writes go to the character generator's RAM.
    cgram_active: bool,
    /// The address counter goes down after a write.
    decrement: bool,
    two_lines: bool,
}

impl Hd44780 {
    fn new() -> Hd44780 {
        Hd44780 {
            ddram: [b' '; 0x80],
            ac: 0,
            cgram_active: false,
            decrement: false,
            two_lines: false,
        }
    }

    /// The address counter kept in the display RAM: two lines of 40 characters at `$00` and
    /// `$40`, or one of 80.
    fn correct_ac(&mut self, ac: i32) {
        self.ac = if self.cgram_active {
            (ac & 0x3f) as u8
        } else {
            let max = if self.two_lines { 0x67 } else { 0x4f };
            let ac = if ac > max {
                ac - (max + 1)
            } else if ac < 0 {
                max
            } else if self.two_lines && ac > 0x27 && ac < 0x40 {
                0x40 + (ac - 0x28)
            } else {
                ac
            };
            (ac & 0x7f) as u8
        };
    }

    fn step_ac(&mut self) {
        let ac = i32::from(self.ac);
        if !self.cgram_active && self.two_lines && self.decrement && ac == 0x40 {
            self.ac = 0x27;
        } else {
            self.correct_ac(if self.decrement { ac - 1 } else { ac + 1 });
        }
    }

    fn control(&mut self, data: u8) {
        if data & 0x80 != 0 {
            self.cgram_active = false;
            self.correct_ac(i32::from(data & 0x7f));
        } else if data & 0x40 != 0 {
            self.cgram_active = true;
            self.ac = data & 0x3f;
        } else if data & 0x20 != 0 {
            self.two_lines = data & 0x08 != 0;
            self.correct_ac(i32::from(self.ac));
        } else if data & 0x10 != 0 {
            // A cursor shift moves the address; a display shift only what is seen.
            if data & 0x08 == 0 {
                let ac = i32::from(self.ac);
                if !self.cgram_active && self.two_lines && data & 0x04 == 0 && ac == 0x40 {
                    self.ac = 0x27;
                } else {
                    self.correct_ac(if data & 0x04 != 0 { ac + 1 } else { ac - 1 });
                }
            }
        } else if data & 0x08 != 0 {
            // Display on or off, cursor, blinking: nothing to keep.
        } else if data & 0x04 != 0 {
            self.decrement = data & 0x02 == 0;
        } else if data & 0x02 != 0 {
            self.ac = 0;
            self.cgram_active = false;
            self.decrement = false;
        } else if data & 0x01 != 0 {
            self.ac = 0;
            self.cgram_active = false;
            self.decrement = false;
            self.ddram = [b' '; 0x80];
        }
    }

    fn data(&mut self, data: u8) {
        if !self.cgram_active {
            self.ddram[usize::from(self.ac & 0x7f)] = data;
        }
        self.step_ac();
    }

    /// A line's 16 characters as the display RAM holds them.
    fn line(&self, line: usize) -> [u8; 16] {
        let mut chars = [b' '; 16];
        let start = if line == 0 { 0 } else { 0x40 };
        chars.copy_from_slice(&self.ddram[start..start + 16]);
        chars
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
                crate::jit68k::Classic::attach_berlin(&mut bus, &self.rom.bytes);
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
    lit: Leds,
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
            if data & 0x01 != 0 {
                self.lcd.data(self.latch);
            } else {
                self.lcd.control(self.latch);
            }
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

impl Io68k for Io {
    #[cfg(feature = "m68k-jit")]
    fn jit_profile(&self) -> Option<&'static crate::jit68k::JitProfile> {
        Some(match self.board {
            Board::M32 => &profile::MODULE,
            Board::BerlinPro => &profile::BERLIN_PRO,
            Board::TmV | Board::TmT => &profile::TOURNAMENT,
            Board::Genius => &profile::GENIUS,
            Board::M16 | Board::Berlin => return None,
        })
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
        let lit = if self.leds == 0 {
            0
        } else {
            (u64::from(self.leds) * 0x0101_0101_0101_0101) & ranks_of(self.mux)
        };
        self.lit.sample(lit);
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

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("model", &self.model)
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

impl Machine {
    /// The machine switched on, its pieces in the starting position (`rom`: the bytes the CPU
    /// reads from address 0, [`Model::image`]).
    pub fn new(model: Model, rom: &[u8]) -> Machine {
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
        let start = Bitboard::from_rank(Rank::First)
            | Bitboard::from_rank(Rank::Second)
            | Bitboard::from_rank(Rank::Seventh)
            | Bitboard::from_rank(Rank::Eighth);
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
            nvram: Box::new([0; 0x2000]),
            lcd: Hd44780::new(),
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
            lit: Leds::default(),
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
        let table = self.mem.table.clone();
        let mut locked = table
            .as_ref()
            .map(|t| t.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        let bus = &mut self
            .mem
            .bus(&mut self.pins, &mut self.io, locked.as_deref_mut());
        self.time.run(&mut self.cpu, bus, seconds, stop)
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
    pub fn set_square(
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
    pub fn take_lit(&mut self) -> Bitboard {
        self.io.lit.take()
    }

    /// The display's two lines, as the display RAM holds them: ASCII, and the program's own
    /// characters below 16 (the pieces).
    pub fn lines(&self) -> [[u8; 16]; 2] {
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

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role, Square};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};
use crate::mephisto::Key;
use crate::pressure::{self, PressureBoard};
use crate::sensors::{self, SensorBoard};

/// How long a finger stays on a key (as Ronco's interface for the Berlins: a key pressed
/// for less is missed after another; held much longer, it repeats).
const FINGER: f64 = 0.6;
/// How long a finger presses a square of a board of buttons.
const PRESSED: f64 = 0.15;
/// How often the machine is looked at while it thinks.
const LOOK: f64 = 0.25;
/// A move shown for this many looks is the machine's.
const STEADY: u32 = 3;

/// The kinds of levels of the menu, as it names them: a kind and a number (`NORML 01`).
const KINDS: [&str; 7] = ["NORML", "TURN", "BLITZ", "ANFAN", "HANDC", "MATT", "TIEFE"];

/// A level as the menu shows it, `NORML 01`: its kind (`KINDS`) and its number.
fn parse_level(level: &str) -> Option<(&'static str, u32)> {
    let mut words = level.split_whitespace();
    let kind = words.next()?.to_ascii_uppercase();
    let number: u32 = words.next()?.parse().ok()?;
    if words.next().is_some() || number > 99 {
        return None;
    }
    KINDS.into_iter().find(|k| *k == kind).map(|k| (k, number))
}

impl Model {
    /// The level the program starts at, as the menu shows it.
    fn first_level(self) -> &'static str {
        match self {
            Model::Alm16
            | Model::Port32
            | Model::Port32a
            | Model::Port32b
            | Model::Port32Oc
            | Model::Port32aOc
            | Model::Port32bOc
            | Model::Port16
            | Model::Port32t => "TURN 01",
            _ => "NORML 01",
        }
    }
}

/// A move with its promotion forgotten: the piece the machine chose needs no key.
fn plain(m: Move) -> Move {
    match m {
        Move::Normal {
            role,
            from,
            capture,
            to,
            ..
        } => Move::Normal {
            role,
            from,
            capture,
            to,
            promotion: None,
        },
        other => other,
    }
}

impl Machine {
    /// The level the menu shows (`NORML 01`): its first line from the eighth character.
    fn shown_level(&self) -> Option<(&'static str, u32)> {
        let line = self.io.lcd.line(0);
        parse_level(std::str::from_utf8(&line[7..15]).ok()?)
    }

    /// Opens the level in the menu, as Sandro Ronco's interfaces do (BSD-3-Clause): CL CL,
    /// down, right twice (STUFE), ENT.
    fn open_level(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        for button in [
            Button::Cl,
            Button::Cl,
            Button::Down,
            Button::Right,
            Button::Right,
            Button::Ent,
        ] {
            self.press(button, FINGER, stop)?;
        }
        Ok(())
    }

    /// Sets `level` (`NORML 01`, `BLITZ 02`, `TURN 00`…) as Ronco's interfaces do: in the
    /// menu, ENT to change it, down to its kind, right to its number, ENT, CL. Whether the
    /// menu showed it.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        let Some(wanted) = parse_level(level) else {
            return Ok(false);
        };
        self.open_level(stop)?;
        self.press(Button::Ent, FINGER, stop)?;
        let mut tries = 0;
        while self.shown_level().map(|(kind, _)| kind) != Some(wanted.0) && tries < 10 {
            self.press(Button::Down, FINGER, stop)?;
            tries += 1;
        }
        tries = 0;
        while self.shown_level() != Some(wanted) && tries < 100 {
            self.press(Button::Right, FINGER, stop)?;
            tries += 1;
        }
        let taken = self.shown_level() == Some(wanted);
        self.press(Button::Ent, FINGER, stop)?;
        self.press(Button::Cl, FINGER, stop)?;
        Ok(taken)
    }

    /// The level the menu shows, as `NORML 01`.
    pub fn level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<String>, Halt> {
        self.open_level(stop)?;
        let level = self
            .shown_level()
            .map(|(kind, number)| format!("{kind} {number:02}"));
        self.press(Button::Cl, FINGER, stop)?;
        Ok(level)
    }

    /// Tells the piece of the player's promotion as Ronco's interfaces do: right once for each
    /// piece past the queen (rook, bishop, knight), ENT.
    fn tell_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let rights = match role {
            Role::Rook => 1,
            Role::Bishop => 2,
            Role::Knight => 3,
            _ => 0,
        };
        for _ in 0..rights {
            self.press(Button::Right, FINGER, stop)?;
        }
        self.press(Button::Ent, FINGER, stop)
    }

    /// The piece of the machine's promotion on its display, as Ronco's interfaces read it: the
    /// program's own character for it (1 to 4, or 9 to 12) in the second line's move, else in
    /// the first line's.
    fn shown_promotion(&self) -> Option<Role> {
        let [first, second] = self.lines();
        let piece = |chars: &[u8]| {
            chars.iter().find_map(|&c| match c & 0xf7 {
                1 => Some(Role::Queen),
                2 => Some(Role::Rook),
                3 => Some(Role::Bishop),
                4 => Some(Role::Knight),
                _ => None,
            })
        };
        piece(&second[3..9]).or_else(|| piece(&first[10..16]))
    }

    /// Two LEDs lit: a piece of the side to move, and where it goes (a castling shows the
    /// king's move), with a promotion's piece read on the display.
    fn led_move(&mut self, position: &Chess) -> Option<Move> {
        let lit = self.take_lit();
        let from = (lit & position.us()).single_square()?;
        let to = (lit & !Bitboard::from_square(from)).single_square()?;
        move_from_to(position, from, to, self.shown_promotion())
    }

    /// Presses a square of the board of buttons, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.set_square(square, true, PRESSED, stop)?;
        self.set_square(square, false, seconds - PRESSED, stop)
    }

    /// Runs the machine switched on until its program shows the game (a first line of dashes;
    /// the 8 MB tournament machines take two seconds to count their RAM), ten seconds at most,
    /// and a second more: the Berlins miss a key pressed sooner.
    pub fn wait_ready(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1.0, stop)?;
        for _ in 0..36 {
            if self.io.lcd.line(0) == [b'-'; 16] {
                break;
            }
            self.run(0.25, stop)?;
        }
        self.run(1.0, stop)
    }

    /// The program stopped on an error of the CPU: its display reads `VECT ERROR`.
    fn failed(&self) -> bool {
        self.io.lcd.line(0).starts_with(b"VECT ERROR")
    }

    /// Lets the machine think until its LEDs show the same move for a few looks (none if the
    /// program stops on an error, or shows no move within `longest` seconds of its time); the
    /// move is not made.
    fn steady_move(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let start = self.seconds();
        let mut steady = 0;
        let mut last = None;
        let mut since = start;
        self.led_move(position);
        while self.seconds() - start < longest {
            self.run(LOOK, stop).ok()?;
            if self.failed() {
                return None;
            }
            let shown = self.led_move(position);
            if shown.is_some() && shown == last {
                steady += 1;
            } else {
                steady = 0;
                since = self.seconds();
            }
            last = shown;
            if steady >= STEADY {
                return shown.map(|m| Shown { m, at: since });
            }
        }
        None
    }
}

impl SensorBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The display module has ENT and CL of the modular keys, no others.
    fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match key {
            Key::Ent => Machine::press(self, Button::Ent, seconds, stop),
            Key::Cl => Machine::press(self, Button::Cl, seconds, stop),
            _ => Machine::run(self, seconds, stop),
        }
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
        self.text()
    }

    /// No 7-segment digits.
    fn display(&self) -> [u8; 4] {
        [0; 4]
    }

    /// The promotion is told by [`Machine::tell_promotion`], not by one key.
    fn promotion_key(&self, _role: Role) -> Key {
        Key::Ent
    }

    /// The machine's promotion is read on the display with its move.
    fn promotion_pages(&self) -> Option<(&'static [Key], Key, Key)> {
        None
    }

    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        self.led_move(position)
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

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.tell_promotion(role, stop)
    }

    /// The one square lit (the piece the player pressed); the machine's move is read whole,
    /// by [`Machine::steady_move`].
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (self.take_lit().single_square(), None)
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
    /// The pieces moved on the magnet board, or their squares pressed on the board of
    /// buttons; a promotion's piece told on the display.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model.buttons() {
            return pressure::play(self, position, m, stop);
        }
        sensors::play(self, position, plain(m), stop)?;
        match m.promotion() {
            Some(role) => self.tell_promotion(role, stop),
            None => Ok(()),
        }
    }

    /// CL, ENT.
    fn hurry(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Button::Cl, FINGER, stop)?;
        self.press(Button::Ent, FINGER, stop)
    }

    /// CL CL, right (ZIEHT), ENT: the machine moves.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        for button in [Button::Cl, Button::Cl, Button::Right, Button::Ent] {
            self.press(button, FINGER, stop)?;
        }
        Ok(())
    }

    /// The move on the LEDs, made on the board: its pieces moved, or its squares pressed.
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let shown = self.steady_move(position, longest, stop)?;
        let m = shown.m;
        let made = if self.model.buttons() {
            pressure::play(self, position, plain(m), stop)
        } else {
            sensors::play(self, position, plain(m), stop)
        };
        made.ok()?;
        Some(shown)
    }
}

/// The machine switched on and set to `level`, at the starting position.
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    if let Some(table) = &m.mem.table {
        table
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .fill(0);
    }
    m.wait_ready(stop)?;
    if parse_level(level) != parse_level(m.model.first_level()) && !m.set_level(level, stop)? {
        return Err(Halt::Crashed);
    }
    Ok(m)
}

/// A Mephisto with the two-line display playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Modular {
    model: Model,
    fresh: Machine,
    /// As the menu shows it: `NORML 01`.
    level: String,
    follower: Follower<Machine>,
}

impl Modular {
    /// The machine from its MAME set's ROMs in order (`rom::load_set`, made into the CPU's
    /// bytes by [`Model::image`]), at `level` as the menu shows it (`NORML 01`, `BLITZ 02`).
    pub fn new(model: Model, set: &[u8], level: &str) -> Modular {
        Modular {
            model,
            fresh: Machine::new(model, &model.image(set)),
            // None given: the level the machine starts at.
            level: match level.trim() {
                "" => model.first_level().to_string(),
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

impl Engine for Modular {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: as the menu shows it, a kind and a number (`NORML 01`, `BLITZ 02`, `TURN 00`).
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        let value = value.trim();
        if name.eq_ignore_ascii_case("level")
            && parse_level(value).is_some()
            && parse_level(value) != parse_level(&self.level)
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
