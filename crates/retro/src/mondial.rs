//! Hegener + Glaser's Mephisto machines with a pressure board and LEDs beside it: Frans Morsch's
//! Mondial (1985), Mondial II (1987), Super Mondial (1986) and Modena (1992), Ed Schröder's
//! Mega IV (1988) and Super Mondial II (1989). The hardware follows MAME's drivers
//! (`src/mame/hegenerglaser/mondial.cpp`, `mondial2.cpp`, `smondial.cpp`, `modena.cpp`,
//! `mdisplay1.cpp`; BSD-3-Clause, copyright Sandro Ronco, hap, thanks to yoyo_chessboard):
//!
//! - a 65C02: Mondial and Mondial II a G65SC02 at 2 MHz with 2 KB of RAM, the Super Mondials a
//!   G65SC02 at 4 MHz, Mega IV an R65C02 at 4.9152 MHz, Modena a W65C02 at 4.19 MHz, the later
//!   ones with 8 KB of RAM; the program's ROM at the top of memory;
//! - a tick every 0x1000 cycles (Mondial: an IRQ acknowledged by a read; Mondial II: an NMI) or
//!   0x2000 cycles (the Super Mondials: an NMI the program switches on, or an IRQ acknowledged
//!   by a write on the first Super Mondial; Modena: an NMI);
//! - a pressure board: a pressed square reads as pressed for a moment (250 ms, Modena 150 ms);
//!   the program selects ranks and reads a bit per pressed square;
//! - keys read through the same selection or their own;
//! - LEDs multiplexed: a row of eight beside the board for the ranks, one below it for the
//!   files, and the status LEDs (Modena: its three rows chosen by the I/O byte);
//! - the Super Mondials' two 4-digit LCDs, each fed a bit at a time by a PCF2112, and
//!   Modena's 4-digit LCD module.
//!
//! The ROMs are the user's own (`engines/retro/mondial2.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory};
use shakmaty::{File, Rank, Square};

use crate::cmos65::{Chip, Core, blank_image, put};
pub use crate::follow::Halt;
use crate::pcf2112::Pcf2112;

/// Cycles between two looks at the LEDs: not a divisor of the ticks, so that the looks fall at
/// every point of the program's multiplexing.
const SAMPLE: u64 = 0x7f1;

/// The machines of this family, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Mondial,
    Mondial2,
    /// Super Mondial, versions A, AB and B.
    Smondial,
    SmondialAb,
    SmondialB,
    Smondial2,
    /// Mega IV, sets 1 and 2.
    Mega4,
    Mega4a,
    /// Modena, sets 1 to 3.
    Modena,
    ModenaA,
    ModenaB,
}

/// The boards the machines are built on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Board {
    Mondial,
    Mondial2,
    /// The first Super Mondial's: its outputs through latches, an IRQ.
    SmondialA,
    /// The later Super Mondial's (and Mega IV's): an NMI.
    SmondialB,
    Modena,
}

impl Model {
    pub const ALL: [Model; 11] = [
        Model::Mondial,
        Model::Mondial2,
        Model::Smondial,
        Model::SmondialAb,
        Model::SmondialB,
        Model::Smondial2,
        Model::Mega4,
        Model::Mega4a,
        Model::Modena,
        Model::ModenaA,
        Model::ModenaB,
    ];

    /// The MAME set, the name on the card (`mondial2.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Mondial => "mondial",
            Model::Mondial2 => "mondial2",
            Model::Smondial => "smondial",
            Model::SmondialAb => "smondialab",
            Model::SmondialB => "smondialb",
            Model::Smondial2 => "smondial2",
            Model::Mega4 => "mega4",
            Model::Mega4a => "mega4a",
            Model::Modena => "modena",
            Model::ModenaA => "modenaa",
            Model::ModenaB => "modenab",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Mondial => "Mondial 1985",
            Model::Mondial2 => "Mondial II 1987",
            Model::Smondial => "Super Mondial 1986",
            Model::SmondialAb => "Super Mondial (AB) 1986",
            Model::SmondialB => "Super Mondial (B) 1986",
            Model::Smondial2 => "Super Mondial II 1989",
            Model::Mega4 => "Mega IV 1988",
            Model::Mega4a => "Mega IV (set 2) 1988",
            Model::Modena => "Modena 1992",
            Model::ModenaA => "Modena (set 2) 1992",
            Model::ModenaB => "Modena (set 3) 1992",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    fn board(self) -> Board {
        match self {
            Model::Mondial => Board::Mondial,
            Model::Mondial2 => Board::Mondial2,
            Model::Smondial | Model::SmondialAb => Board::SmondialA,
            Model::SmondialB | Model::Smondial2 | Model::Mega4 | Model::Mega4a => Board::SmondialB,
            Model::Modena | Model::ModenaA | Model::ModenaB => Board::Modena,
        }
    }

    fn chip(self) -> Chip {
        match self.board() {
            Board::Modena => Chip::W65c02,
            _ if matches!(self, Model::Mega4 | Model::Mega4a) => Chip::R65c02,
            _ => Chip::G65sc02,
        }
    }

    /// The CPU clock.
    pub fn clock(self) -> u64 {
        match self.board() {
            Board::Mondial | Board::Mondial2 => 2_000_000,
            Board::Modena => 4_194_304,
            _ if matches!(self, Model::Mega4 | Model::Mega4a) => 4_915_200,
            _ => 4_000_000,
        }
    }

    /// Cycles between two ticks.
    fn tick(self) -> u64 {
        match self.board() {
            Board::Mondial | Board::Mondial2 => 0x1000,
            _ => 0x2000,
        }
    }

    /// How long a pressed square reads pressed (MAME's sensor board delay), in cycles.
    fn pressed(self) -> u64 {
        let ms = if self.board() == Board::Modena {
            150
        } else {
            250
        };
        self.clock() * ms / 1000
    }

    /// The 64 KB the CPU's addresses read, from the set's ROMs in order (`rom::load_set`): the
    /// program at the top of memory, `$FF` elsewhere (Super Mondial II's empty slot).
    pub fn image(self, set: &[u8]) -> Box<[u8; 0x10000]> {
        let mut image = blank_image(0xff);
        put(&mut image, 0x10000 - set.len().min(0x10000), set);
        image
    }
}

/// The keys, by what they do; each machine has its own (MAME's `KEY` ports).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Pawn, 1 (Modena: Book).
    Pawn,
    /// Knight, 2 (Modena: Info).
    Knight,
    /// Bishop, 3 (Modena: Memory).
    Bishop,
    /// Rook, 4 (Modena: Position).
    Rook,
    /// Queen, 5 (Modena: Level).
    Queen,
    /// King, 6 (Modena: Function).
    King,
    /// Black, 7.
    Black,
    /// White, 8.
    White,
    /// BOOK or HELP, 9.
    Book,
    Play,
    Pos,
    Mem,
    Info,
    Cl,
    Lev,
    Ent,
    Res,
}

impl Key {
    /// The key's port and bit on `board` (Super Mondial II's keys: `second`), if it has it.
    fn port_bit(self, board: Board, second: bool) -> Option<(usize, u8)> {
        Some(match board {
            Board::Mondial => match self {
                Key::Pawn => (0, 0x01),
                Key::Knight => (0, 0x02),
                Key::Bishop => (0, 0x04),
                Key::Rook => (0, 0x08),
                Key::Queen => (0, 0x10),
                Key::King => (0, 0x20),
                Key::Black => (0, 0x40),
                Key::White => (0, 0x80),
                Key::Play => (1, 0x01),
                Key::Pos => (1, 0x02),
                Key::Mem => (1, 0x04),
                Key::Info => (1, 0x08),
                Key::Cl => (1, 0x10),
                Key::Lev => (1, 0x20),
                Key::Ent => (1, 0x40),
                Key::Res => (1, 0x80),
                Key::Book => return None,
            },
            Board::Mondial2 => match self {
                Key::Pawn => (0, 0x01),
                Key::Knight => (0, 0x02),
                Key::Bishop => (0, 0x04),
                Key::Rook => (0, 0x08),
                Key::Queen => (1, 0x01),
                Key::King => (1, 0x02),
                Key::Black => (1, 0x04),
                Key::White => (1, 0x08),
                Key::Play => (2, 0x01),
                Key::Pos => (2, 0x02),
                Key::Mem => (2, 0x04),
                Key::Info => (2, 0x08),
                Key::Cl => (3, 0x01),
                Key::Lev => (3, 0x02),
                Key::Ent => (3, 0x04),
                Key::Res => (3, 0x08),
                Key::Book => return None,
            },
            Board::SmondialA | Board::SmondialB => match self {
                Key::Pawn => (0, 0x01),
                Key::Queen => (0, 0x02),
                Key::Book => (0, 0x04),
                Key::Knight => (1, 0x01),
                Key::King => (1, 0x02),
                Key::Bishop => (2, 0x01),
                Key::Black => (2, 0x02),
                Key::Ent => (2, 0x08),
                Key::Rook => (3, 0x01),
                Key::White => (3, 0x02),
                Key::Res => (3, 0x08),
                Key::Cl if second => (1, 0x08),
                Key::Cl => (0, 0x08),
                Key::Lev if second => (0, 0x08),
                Key::Lev => (1, 0x08),
                Key::Info if second => (1, 0x04),
                Key::Info => (3, 0x04),
                Key::Pos if second => (2, 0x04),
                Key::Pos => (1, 0x04),
                Key::Mem if second => (3, 0x04),
                Key::Mem => (2, 0x04),
                Key::Play => return None,
            },
            Board::Modena => match self {
                Key::Pawn | Key::Book => (0, 0x01),
                Key::Knight | Key::Info => (0, 0x02),
                Key::Bishop | Key::Mem => (0, 0x04),
                Key::Rook | Key::Pos => (0, 0x08),
                Key::Queen | Key::Lev => (0, 0x10),
                Key::King => (0, 0x20),
                Key::Ent => (0, 0x40),
                Key::Cl => (0, 0x80),
                _ => return None,
            },
        })
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    board: Board,
    /// The RAM's address mask: 2 or 8 KB.
    ram_mask: u16,
    /// The ranks selected (a high bit each; Mondial: the mux's number, 8 and 9 the keys).
    mux: u8,
    /// The LED byte (Modena: the I/O byte: keys, LED rows, LCD common, beeper).
    leds: u8,
    /// Mondial II's keypad selection (a high bit each).
    keypad: u8,
    /// The Super Mondials' LCD latch: keypad rows (a low bit each) and the PCF2112s' lines.
    lcd_latch: u8,
    /// The first Super Mondial's LED and board latches.
    led_latch: u8,
    board_latch: u8,
    lcds: [Pcf2112; 2],
    /// Modena's LCD shift register.
    lcd: u32,
    /// The square pressed now.
    pressed: Option<Square>,
    /// Keys held down, by port.
    keys: [u8; 4],
    /// How many looks found each LED lit (row × 8 + column), and the looks.
    samples: [u16; 64],
    sampled: u16,
}

impl Io {
    /// The pressed square's bit in its rank's byte, if its rank is `rank`.
    #[inline]
    fn rank_bits(&self, rank: u32) -> u8 {
        match self.pressed {
            Some(square) if u32::from(square.rank()) == rank => 1 << u32::from(square.file()),
            _ => 0,
        }
    }

    /// The pressed square's bit in the byte of the selected ranks (`mux`, a high bit each).
    #[inline]
    fn selected_bits(&self, mux: u8) -> u8 {
        match self.pressed {
            Some(square) if mux & (1 << u32::from(square.rank())) != 0 => {
                1 << u32::from(square.file())
            }
            _ => 0,
        }
    }

    /// The Super Mondials' input: the selected keypad rows' keys (two bits each) and the
    /// selected ranks, bit `offset` of each, in bit 7, low when pressed.
    #[inline]
    fn smondial_input(&self, offset: u16) -> u8 {
        let mut data = 0;
        for i in 0..4 {
            if self.lcd_latch & (1 << i) == 0 {
                data |= (self.keys[i] >> (offset & 3)) & 1;
            }
        }
        data |= (self.selected_bits(self.mux) >> (offset & 7)) & 1;
        !(data << 7)
    }

    /// The LED rows and columns on now.
    #[inline]
    fn led_lines(&self) -> (u8, u8) {
        match self.board {
            Board::Mondial => {
                let rows = if self.mux < 8 { 1 << self.mux } else { 0 };
                (rows, !self.leds >> 4 & 7)
            }
            Board::Mondial2 => (self.mux, self.leds),
            Board::SmondialA | Board::SmondialB => (self.mux, self.leds & 0x3f),
            Board::Modena => (self.leds >> 1 & 7, self.mux),
        }
    }

    /// Counts the LEDs on now.
    fn sample(&mut self) {
        self.sampled = self.sampled.saturating_add(1);
        let (rows, columns) = self.led_lines();
        if rows == 0 || columns == 0 {
            return;
        }
        for row in 0..8 {
            if rows & (1 << row) != 0 {
                for column in 0..8 {
                    if columns & (1 << column) != 0 {
                        let at = row * 8 + column;
                        self.samples[at] = self.samples[at].saturating_add(1);
                    }
                }
            }
        }
    }

    /// The Super Mondials' LCD latch: one output at a time, the PCF2112s' lines among them.
    fn set_lcd_latch(&mut self, address: u16, value: u8) {
        let bit = 1u8 << (address & 7);
        self.lcd_latch = if value & 0x80 != 0 {
            self.lcd_latch | bit
        } else {
            self.lcd_latch & !bit
        };
        let on = value & 0x80 != 0;
        match address & 7 {
            4 => {
                self.lcds[0].set_data(on);
                self.lcds[1].set_data(on);
            }
            5 => self.lcds[1].set_dlen(on),
            6 => {
                self.lcds[0].set_clb(on);
                self.lcds[1].set_clb(on);
            }
            7 => self.lcds[0].set_dlen(on),
            _ => {}
        }
    }

    /// A bit of a 74259 latch.
    #[inline]
    fn latched(latch: u8, address: u16, value: u8) -> u8 {
        let bit = 1u8 << (address & 7);
        if value & 0x80 != 0 {
            latch | bit
        } else {
            latch & !bit
        }
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        if address <= self.ram_mask {
            return mem.ram[usize::from(address & 0x1fff)];
        }
        if address >= 0x8000 {
            return mem.rom[usize::from(address)];
        }
        match self.board {
            Board::Mondial => match address {
                0x1800..=0x1807 => {
                    let data = if self.mux < 8 {
                        self.rank_bits(u32::from(self.mux))
                    } else {
                        self.keys[usize::from(self.mux & 1)]
                    };
                    !((data >> (address & 7) & 1) << 7)
                }
                0x2000 => {
                    mem.pins.set_irq(false);
                    0
                }
                _ => 0xff,
            },
            Board::Mondial2 => match address {
                0x3000..=0x3007 => {
                    let mut data = (self.selected_bits(self.mux) >> (address & 7)) & 1;
                    for i in 0..4 {
                        if self.keypad & (1 << i) != 0 {
                            data |= (self.keys[i] >> (address & 3)) & 1;
                        }
                    }
                    !(data << 7)
                }
                _ => 0xff,
            },
            Board::SmondialA => match address {
                0x4000..=0x4007 => self.smondial_input(address),
                _ => 0xff,
            },
            Board::SmondialB => match address {
                0x3000..=0x3007 => self.smondial_input(address),
                0x4000..=0x7fff => mem.rom[usize::from(address)],
                _ => 0xff,
            },
            Board::Modena => match address {
                0x7000 => {
                    let keys = if self.leds & 1 == 0 { self.keys[0] } else { 0 };
                    keys | self.selected_bits(self.mux)
                }
                _ => 0xff,
            },
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        if address <= self.ram_mask {
            mem.ram[usize::from(address & 0x1fff)] = value;
            return;
        }
        match self.board {
            Board::Mondial => {
                if address == 0x1000 {
                    self.mux = value & 0x0f;
                    self.leds = value;
                }
            }
            Board::Mondial2 => match address {
                0x2000 => {
                    self.keypad = !value & 0x0f;
                    self.leds = value >> 4 & 7;
                }
                0x2800 => self.mux = !value,
                _ => {}
            },
            Board::SmondialA => match address {
                0x6000 => mem.pins.set_irq(false),
                0x6400..=0x6407 => {
                    self.led_latch = Io::latched(self.led_latch, address, value);
                    // The rows and columns are wired the other way round (MAME's bitswap).
                    let d = !self.led_latch;
                    self.leds = (d & 0xc3) | (d >> 2 & 0x0c) | (d << 2 & 0x30);
                }
                0x6800..=0x6807 => {
                    self.board_latch = Io::latched(self.board_latch, address, value);
                    self.mux = self.board_latch;
                }
                0x6c00..=0x6c07 => self.set_lcd_latch(address, value),
                _ => {}
            },
            Board::SmondialB => match address {
                0x2400 => self.leds = value,
                0x2800 => self.mux = !value,
                0x2c00..=0x2c07 => self.set_lcd_latch(address, value),
                _ => {}
            },
            Board::Modena => match address {
                0x4000 => self.lcd = (self.lcd >> 8) | (u32::from(value) << 24),
                0x5000 => self.mux = !value,
                0x6000 => self.leds = value,
                _ => {}
            },
        }
    }
}

/// A machine of this family, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Core<Io>,
    next_tick: u64,
    next_sample: u64,
    pressed_until: u64,
    /// The board turned round: the machine plays White from the top (its PLAY or ENT at the
    /// start, as Ronco's interfaces have it).
    turned: bool,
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
    /// The machine switched on for the first time (its memory blank), from its set's ROMs in
    /// order (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let board = model.board();
        let ram_mask = if matches!(board, Board::Mondial | Board::Mondial2) {
            0x07ff
        } else {
            0x1fff
        };
        let rom: Arc<[u8]> = Arc::<[u8; 0x10000]>::from(model.image(set));
        let mut mem = Memory::new(rom, 0x2000);
        mem.map.ram(0x0000, ram_mask, usize::from);
        mem.map.rom(0x8000, 0xffff, usize::from);
        if board == Board::SmondialB {
            mem.map.rom(0x4000, 0x7fff, usize::from);
        }
        // The NMI a pulse: the tick's.
        mem.pins.nmi_pulse = true;
        let io = Io {
            board,
            ram_mask,
            mux: 0,
            leds: 0,
            keypad: 0,
            lcd_latch: 0,
            led_latch: 0,
            board_latch: 0,
            lcds: [Pcf2112::default(); 2],
            lcd: 0,
            pressed: None,
            keys: [0; 4],
            samples: [0; 64],
            sampled: 0,
        };
        Machine {
            model,
            cpu: Core::new(model.chip(), mem, io),
            next_tick: model.tick(),
            next_sample: SAMPLE,
            pressed_until: 0,
            turned: false,
        }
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
        let tick = self.model.tick();
        loop {
            let now = self.cpu.cycles();
            if now >= self.next_tick {
                self.next_tick += tick;
                let nmi = self.cpu.bus_ref().leds & 0x40 != 0;
                let pins = &mut self.cpu.mem().pins;
                match self.model.board() {
                    Board::Mondial | Board::SmondialA => pins.set_irq(true),
                    Board::SmondialB => pins.set_nmi(nmi),
                    Board::Mondial2 | Board::Modena => pins.set_nmi(true),
                }
                if stop() {
                    return Err(Halt::Stopped);
                }
            }
            if now >= self.next_sample {
                self.next_sample += SAMPLE;
                self.cpu.bus().sample();
            }
            let mut deadline = end.min(self.next_tick).min(self.next_sample);
            if self.cpu.bus_ref().pressed.is_some() {
                if now >= self.pressed_until {
                    self.cpu.bus().pressed = None;
                } else {
                    deadline = deadline.min(self.pressed_until);
                }
            }
            if now >= end {
                return Ok(());
            }
            if !self.cpu.run_until(deadline) {
                return Err(Halt::Crashed);
            }
        }
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest (a key the
    /// machine does not have: nothing pressed).
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let second = self.model == Model::Smondial2;
        let Some((port, bit)) = key.port_bit(self.model.board(), second) else {
            return self.run(seconds, stop);
        };
        self.cpu.bus().keys[port] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.cpu.bus().keys[port] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// The square as the machine sees it: turned round if it plays from the top.
    fn seen(&self, square: Square) -> Square {
        if self.turned {
            square.flip_vertical().flip_horizontal()
        } else {
            square
        }
    }

    /// Presses a piece down on `square`, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let seen = self.seen(square);
        self.cpu.bus().pressed = Some(seen);
        self.pressed_until = self.cpu.cycles() + self.model.pressed();
        self.run(seconds, stop)
    }

    /// The LEDs since the last call: how many looks found each lit (row × 8 + column), and
    /// the looks.
    pub fn take_samples(&mut self) -> ([u16; 64], u16) {
        let io = self.cpu.bus();
        (
            std::mem::replace(&mut io.samples, [0; 64]),
            std::mem::take(&mut io.sampled),
        )
    }

    /// The displays' digits as 7-segment patterns, as MAME's outputs `digit0` to `digit7`: the
    /// Super Mondials' upper display, then the lower; Modena's four, its rightmost first.
    pub fn digits(&self) -> [u8; 8] {
        let io = self.cpu.bus_ref();
        match io.board {
            Board::SmondialA | Board::SmondialB => {
                let (a, b) = (io.lcds[0].digits(), io.lcds[1].digits());
                [a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3]]
            }
            Board::Modena => {
                let data = if io.leds & 0x10 != 0 { !io.lcd } else { io.lcd };
                let d = data.to_le_bytes();
                [d[0], d[1], d[2], d[3], 0, 0, 0, 0]
            }
            _ => [0; 8],
        }
    }

    /// The digits as text, `?` for a pattern that is no letter or digit.
    pub fn display_text(&self) -> String {
        self.digits()
            .iter()
            .map(|&d| crate::mephisto::segment_char(d & 0x7f))
            .collect()
    }
}

/// The LEDs lit in one look of sixteen or more: the files below the board, the ranks beside
/// it, the status LEDs, a bit each (as the machine sees the board).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lines {
    pub files: u8,
    pub ranks: u8,
    pub status: u8,
}

impl Lines {
    /// The square shown: one file and one rank lit.
    pub fn square(&self) -> Option<Square> {
        (self.files.count_ones() == 1 && self.ranks.count_ones() == 1).then(|| {
            Square::from_coords(
                File::new(self.files.trailing_zeros()),
                Rank::new(self.ranks.trailing_zeros()),
            )
        })
    }
}

impl Machine {
    /// The LEDs since the last call.
    pub fn lines(&mut self) -> Lines {
        let (samples, n) = self.take_samples();
        let lit = |row: usize, column: usize| n > 0 && samples[row * 8 + column] > n / 16;
        let mut lines = Lines::default();
        for i in 0..8 {
            let (file, rank, status) = match self.model.board() {
                Board::Mondial | Board::Mondial2 => (lit(i, 1), lit(i, 2), lit(i, 0)),
                Board::SmondialA | Board::SmondialB => (
                    lit(i, 4) || lit(i, 5),
                    lit(i, 2) || lit(i, 3),
                    lit(i, 0) || lit(i, 1),
                ),
                Board::Modena => (lit(1, i), lit(2, i), lit(0, i)),
            };
            lines.files |= u8::from(file) << i;
            lines.ranks |= u8::from(rank) << i;
            lines.status |= u8::from(status) << i;
        }
        lines
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Role};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, FINGER, PressureBoard};

/// A level: a number (Mondial and Mondial II: 1 to 16), or the square pressed after LEV (the
/// others: `a2`, `c5`…).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Number(u8),
    Square(Square),
}

impl Model {
    /// The level as Ronco's interfaces write it: a number or a square (a file the machine
    /// offers).
    pub fn level(self, text: &str) -> Option<Level> {
        let text = text.trim().to_ascii_lowercase();
        match self.board() {
            Board::Mondial | Board::Mondial2 => text
                .parse::<u8>()
                .ok()
                .filter(|n| (1..=16).contains(n))
                .map(Level::Number),
            _ => {
                let square: Square = text.parse().ok()?;
                let files = if matches!(self, Model::Smondial2 | Model::Mega4 | Model::Mega4a) {
                    6
                } else {
                    5
                };
                (u32::from(square.file()) < files).then_some(Level::Square(square))
            }
        }
    }

    /// The level a new game starts at (Ronco's interfaces).
    fn first_level(self) -> Level {
        match self.board() {
            Board::Mondial | Board::Mondial2 => Level::Number(2),
            Board::SmondialA => Level::Square(Square::C2),
            Board::SmondialB if self == Model::SmondialB => Level::Square(Square::C2),
            _ => Level::Square(Square::A2),
        }
    }

    /// It plays White from the top of the board (its PLAY or ENT at the start): Mondial II and
    /// the first Super Mondials (Ronco's interfaces).
    fn turns(self) -> bool {
        matches!(
            self,
            Model::Mondial2 | Model::Smondial | Model::SmondialAb | Model::SmondialB
        )
    }
}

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

impl Machine {
    /// Waits for the machine to show something after it is switched on (the later Super
    /// Mondial takes some seconds), then starts a new game as Ronco's interfaces do: RES, or
    /// Modena's CL and ENT together.
    fn start_game(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1.5, stop)?;
        if self.model.board() == Board::SmondialB {
            for _ in 0..16 {
                if self.digits() != [0; 8] {
                    break;
                }
                self.run(0.5, stop)?;
            }
            self.run(0.5, stop)?;
        }
        if self.model.board() == Board::Modena {
            let io = self.cpu.bus();
            io.keys[0] |= 0xc0;
            self.run(0.5, stop)?;
            self.cpu.bus().keys[0] &= !0xc0;
            return self.run(2.0, stop);
        }
        self.press(Key::Res, FINGER, stop)?;
        self.run(1.0, stop)
    }

    /// Sets the level as Ronco's interfaces do: LEV, then the number's key (LEV again to the
    /// page of levels 1 to 8 or 9 to 16) and ENT, or the level's square and CL.
    pub fn set_level(&mut self, level: Level, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Lev, FINGER, stop)?;
        match level {
            Level::Number(n) => {
                self.run(1.0, stop)?;
                let lines = self.lines();
                // The page shows the levels on the ranks (1 to 8) or on the files (9 to 16).
                if (n <= 8 && lines.files & 1 != 0) || (n > 8 && lines.ranks & 1 != 0) {
                    self.press(Key::Lev, FINGER, stop)?;
                    self.run(0.5, stop)?;
                }
                let keys = [
                    Key::Pawn,
                    Key::Knight,
                    Key::Bishop,
                    Key::Rook,
                    Key::Queen,
                    Key::King,
                    Key::Black,
                    Key::White,
                ];
                self.press(keys[usize::from((n - 1) % 8)], FINGER, stop)?;
                self.run(1.0, stop)?;
                self.press(Key::Ent, FINGER, stop)
            }
            Level::Square(square) => {
                self.run(0.5, stop)?;
                self.press_square(square, FINGER, stop)?;
                self.run(0.5, stop)?;
                self.press(Key::Cl, FINGER, stop)
            }
        }
    }

    /// The level LEV shows (and CL to leave it): the ranks lit up to the level (Mondial, Mondial
    /// II, levels 1 to 8), or the level's square.
    pub fn shown_level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<Level>, Halt> {
        self.press(Key::Lev, FINGER, stop)?;
        self.lines();
        self.run(0.5, stop)?;
        let lines = self.lines();
        let shown = match self.model.board() {
            Board::Mondial | Board::Mondial2 => (lines.files == 0
                && (u16::from(lines.ranks) + 1).is_power_of_two())
            .then(|| Level::Number(lines.ranks.count_ones() as u8)),
            _ => lines.square().map(Level::Square),
        };
        let leave = match self.model.board() {
            Board::Mondial | Board::Mondial2 => Key::Ent,
            _ => Key::Cl,
        };
        self.press(leave, FINGER, stop)?;
        Ok(shown)
    }

    /// The promotion the machine shows: the status LEDs of Mondial and Mondial II, `Pr` and the
    /// piece on a display.
    fn shown_promotion(&self, lines: Lines) -> Option<Role> {
        let d = self.digits();
        let pr = |p: u8, r: u8| p & 0x7f == 0x73 && matches!(r & 0x7f, 0x50 | 0x33);
        match self.model.board() {
            Board::Mondial | Board::Mondial2 => [
                (4, Role::Queen),
                (3, Role::Rook),
                (2, Role::Bishop),
                (1, Role::Knight),
            ]
            .into_iter()
            .find(|&(i, _)| lines.status & (1 << i) != 0)
            .map(|(_, role)| role),
            Board::SmondialA | Board::SmondialB => {
                if pr(d[0], d[1]) {
                    promotion_letter(d[3])
                } else if pr(d[4], d[5]) {
                    promotion_letter(d[7])
                } else {
                    None
                }
            }
            Board::Modena => pr(d[3], d[2]).then(|| promotion_letter(d[0])).flatten(),
        }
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
        let key = match role {
            Role::Rook => Key::Rook,
            Role::Bishop => Key::Bishop,
            Role::Knight => Key::Knight,
            _ => Key::Queen,
        };
        self.press(key, FINGER, stop)
    }

    /// One file and one rank lit: the square shown (turned round if the board is); none while
    /// both displays show their dot (the Super Mondials' clocks, Ronco's interfaces).
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let lines = self.lines();
        let promotion = self.shown_promotion(lines);
        let d = self.digits();
        let clocks = matches!(self.model.board(), Board::SmondialA | Board::SmondialB)
            && d[1] & 0x80 != 0
            && d[5] & 0x80 != 0;
        if clocks {
            return (None, promotion);
        }
        (lines.square().map(|s| self.seen(s)), promotion)
    }

    /// The square of its own promotion pressed again (Ronco's interfaces); not on the Mondial
    /// and the Mega IV, which stop if it is (Ronco's interface for the Mega IV presses nothing).
    fn own_promotion(
        &mut self,
        to: Square,
        _role: Role,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        if self.model.board() == Board::Mondial
            || matches!(self.model, Model::Mega4 | Model::Mega4a)
        {
            return Ok(());
        }
        self.run(0.5, stop)?;
        Machine::press_square(self, to, FINGER, stop)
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

    /// PLAY (Mondial, Mondial II) or ENT; the board turned round for those that play White from
    /// the top.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.turned = self.model.turns();
        let key = match self.model.board() {
            Board::Mondial | Board::Mondial2 => Key::Play,
            _ => Key::Ent,
        };
        self.press(key, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        pressure::answer(self, position, longest, stop)
    }
}

/// The machine switched on, a new game started and set to `level`.
fn switched_on(fresh: &Machine, level: Level, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.start_game(stop)?;
    if level != m.model.first_level() {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A machine of this family playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Mondial {
    model: Model,
    fresh: Machine,
    level: Level,
    follower: Follower<Machine>,
}

impl Mondial {
    pub(crate) fn with_module(mut self, data: &[u8]) -> Self {
        self.fresh.cpu.mem().cartridge(0x4000, data);
        self
    }

    /// The machine from its set's ROMs in order (`rom::load_set`), at `level` as Ronco's
    /// interfaces write it ([`Model::level`]; the level it starts at if it is not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> Mondial {
        Mondial {
            model,
            fresh: Machine::new(model, set),
            level: model.level(level).unwrap_or(model.first_level()),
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

impl Engine for Mondial {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: a number (Mondial, Mondial II) or a square (`a2`…).
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = self.model.level(value)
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
