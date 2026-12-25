//! Novag's Super Expert (1987–1990) and Super Forte (1987–1990), David Kittinger's programs
//! (Intelligent Heuristic Programming) on a 65C02. The hardware follows MAME's driver
//! (`src/mame/novag/sexpert.cpp`, BSD-3-Clause, copyright hap, thanks to Berger):
//!
//! - a W65C02 (or an R65C02, which the program also ran on: emulated as one) at 5 MHz
//!   (version A) or 6 MHz (versions B and C), 8 KB of RAM; three 32 KB ROMs, the first at
//!   `$2000`–`$7FFF`, the other two banked at `$8000`;
//! - an IRQ 256 times a second (32.768 kHz / 128), held 21.5 µs (10 µs on the Super Forte);
//! - a 16-character LCD on an HD44780, which only the levels and the promotions are read on;
//! - the Super Expert: a magnet board (it sees where pieces stand) and a LED on each square,
//!   the ranks selected through a 74145 and their LEDs and sensors read together; the Super
//!   Forte: a button board and a LED beside each rank and below each file, the 74145 driven
//!   through the LCD's data lines;
//! - 24 keys, three per line of the 74145;
//! - a 6551 ACIA for a printer or a computer, here with nothing on it.
//!
//! The ROMs are the user's own (`engines/retro/sexpertc.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{Io65, Map, Mem, Memory, Pins};
use shakmaty::{Bitboard, File, Rank, Role, Square};

pub use crate::follow::Halt;
use crate::r65c02::{Board, Core, Lamps, Leds, Press, Ticker};

/// The machines of this family, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    SuperExpertA,
    SuperExpertA2,
    SuperExpertA3,
    SuperExpertB,
    SuperExpertC,
    SuperExpertC30,
    SuperExpertC12,
    SuperForteA,
    SuperForteA2,
    SuperForteA3,
    SuperForteB,
    SuperForteC,
    SuperForteC12,
}

impl Model {
    pub const ALL: [Model; 13] = [
        Model::SuperExpertA,
        Model::SuperExpertA2,
        Model::SuperExpertA3,
        Model::SuperExpertB,
        Model::SuperExpertC,
        Model::SuperExpertC30,
        Model::SuperExpertC12,
        Model::SuperForteA,
        Model::SuperForteA2,
        Model::SuperForteA3,
        Model::SuperForteB,
        Model::SuperForteC,
        Model::SuperForteC12,
    ];

    /// The MAME set, the name on the card (`sexpertc.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::SuperExpertA => "sexperta",
            Model::SuperExpertA2 => "sexperta1",
            Model::SuperExpertA3 => "sexperta2",
            Model::SuperExpertB => "sexpertb",
            Model::SuperExpertC => "sexpertc",
            Model::SuperExpertC30 => "sexpertc1",
            Model::SuperExpertC12 => "sexpertc2",
            Model::SuperForteA => "sfortea",
            Model::SuperForteA2 => "sfortea1",
            Model::SuperForteA3 => "sfortea2",
            Model::SuperForteB => "sforteb",
            Model::SuperForteC => "sfortec",
            Model::SuperForteC12 => "sfortec1",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::SuperExpertA => "Super Expert A 1988",
            Model::SuperExpertA2 => "Super Expert A2 1987",
            Model::SuperExpertA3 => "Super Expert A3 1987",
            Model::SuperExpertB => "Super Expert B 1988",
            Model::SuperExpertC => "Super Expert C 3.6 1990",
            Model::SuperExpertC30 => "Super Expert C 3.0 1990",
            Model::SuperExpertC12 => "Super Expert C 1.2 1990",
            Model::SuperForteA => "Super Forte A 1987",
            Model::SuperForteA2 => "Super Forte A2 1987",
            Model::SuperForteA3 => "Super Forte A3 1987",
            Model::SuperForteB => "Super Forte B 1988",
            Model::SuperForteC => "Super Forte C 3.6 1990",
            Model::SuperForteC12 => "Super Forte C 1.2 1990",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The Super Forte: a button board, LEDs beside the board.
    pub fn forte(self) -> bool {
        matches!(
            self,
            Model::SuperForteA
                | Model::SuperForteA2
                | Model::SuperForteA3
                | Model::SuperForteB
                | Model::SuperForteC
                | Model::SuperForteC12
        )
    }

    /// The CPU clock: 5 MHz for the A versions, 6 MHz for B and C.
    pub fn clock(self) -> u64 {
        match self {
            Model::SuperExpertA
            | Model::SuperExpertA2
            | Model::SuperExpertA3
            | Model::SuperForteA
            | Model::SuperForteA2
            | Model::SuperForteA3 => 5_000_000,
            _ => 6_000_000,
        }
    }

    /// Cycles the IRQ line is held: 21.5 µs, or 10 µs on the Super Forte.
    fn pulse(self) -> u64 {
        let nanoseconds = if self.forte() { 10_000 } else { 21_500 };
        self.clock() * nanoseconds / 1_000_000_000
    }

    /// How long a pressed square reads pressed (MAME's sensor board delay: 200 ms), in
    /// cycles.
    fn delay(self) -> u64 {
        self.clock() / 5
    }

    /// The ROMs as MAME's region holds them, from the set's files in order (`rom::load_set`):
    /// the low ROM, then the two banked ones.
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x20000]> {
        crate::r65c02::image(&[(0, set)])
    }
}

/// The keys, as MAME's `IN.0` to `IN.7` ports: (port, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Go,
    /// Take Back, Analyze Games.
    TakeBack,
    Right,
    SetLevel,
    /// Flip Display, Time Control.
    FlipDisplay,
    Left,
    /// Hint, Next Best.
    Hint,
    /// Priority, Tournament Book, Pawn.
    Pawn,
    /// Yes, Start, Start of Game.
    Yes,
    /// Trace Forward, AutoPlay.
    TraceForward,
    /// Pro-Op, Restore Game, Rook.
    Rook,
    /// No, End, End of Game.
    No,
    /// Clear Board, Delete Pro-Op.
    ClearBoard,
    /// Best Move, Random, Review, Knight.
    Knight,
    /// Print Book, Store Game.
    PrintBook,
    ChangeColor,
    /// Sound, Info, Bishop.
    Bishop,
    /// Print Moves, Print Evaluations.
    PrintMoves,
    /// Verify, Set Up, Pro-Op Book, Both Books.
    Verify,
    /// Solve Mate, Infinite, Queen.
    Queen,
    /// Print List, Acc. Time.
    PrintList,
    NewGame,
    /// Player/Player, Gambit Book, King.
    King,
    /// Print Board, Interface.
    PrintBoard,
}

impl Key {
    fn port_bit(self) -> (usize, u8) {
        match self {
            Key::Go => (0, 1),
            Key::TakeBack => (0, 2),
            Key::Right => (0, 4),
            Key::SetLevel => (1, 1),
            Key::FlipDisplay => (1, 2),
            Key::Left => (1, 4),
            Key::Hint => (2, 1),
            Key::Pawn => (2, 2),
            Key::Yes => (2, 4),
            Key::TraceForward => (3, 1),
            Key::Rook => (3, 2),
            Key::No => (3, 4),
            Key::ClearBoard => (4, 1),
            Key::Knight => (4, 2),
            Key::PrintBook => (4, 4),
            Key::ChangeColor => (5, 1),
            Key::Bishop => (5, 2),
            Key::PrintMoves => (5, 4),
            Key::Verify => (6, 1),
            Key::Queen => (6, 2),
            Key::PrintList => (6, 4),
            Key::NewGame => (7, 1),
            Key::King => (7, 2),
            Key::PrintBoard => (7, 4),
        }
    }
}

/// The HD44780 LCD controller, as far as its display RAM goes (after MAME's
/// `src/devices/video/hd44780.cpp`, BSD-3-Clause, copyright Sandro Ronco): what the program
/// writes, where its address counter puts it.
#[derive(Clone, Debug)]
struct Hd44780 {
    ddram: [u8; 0x80],
    cgram: [u8; 0x40],
    ac: u8,
    cgram_active: bool,
    increment: bool,
    eight_bits: bool,
    two_lines: bool,
    tall: bool,
    first_command: bool,
    /// The 4-bit interface: the first half of a byte received, for the register `rs`.
    nibble: bool,
    rs: bool,
    ir: u8,
    dr: u8,
}

impl Default for Hd44780 {
    fn default() -> Self {
        Hd44780 {
            ddram: [0x20; 0x80],
            cgram: [0; 0x40],
            ac: 0,
            cgram_active: false,
            increment: true,
            eight_bits: true,
            two_lines: false,
            tall: false,
            first_command: true,
            nibble: false,
            rs: false,
            ir: 0,
            dr: 0,
        }
    }
}

impl Hd44780 {
    fn correct_ac(&mut self) {
        if self.cgram_active {
            self.ac &= 0x3f;
            return;
        }
        let max = if self.two_lines { 0x67 } else { 0x4f };
        if self.ac > max && self.ac < 0x80 {
            self.ac -= max + 1;
        } else if self.ac >= 0x80 {
            // Below zero (a decrement from 0).
            self.ac = max;
        } else if self.two_lines && self.ac > 0x27 && self.ac < 0x40 {
            self.ac = 0x40 + (self.ac - 0x28);
        }
    }

    fn step_ac(&mut self, forward: bool) {
        if !self.cgram_active && self.two_lines && !forward && self.ac == 0x40 {
            self.ac = 0x27;
        } else if forward {
            self.ac = self.ac.wrapping_add(1);
        } else {
            self.ac = self.ac.wrapping_sub(1);
        }
        self.correct_ac();
    }

    /// A write to the instruction register (`rs` low) or the data register.
    fn write(&mut self, rs: bool, data: u8) {
        if !self.eight_bits {
            if self.rs != rs {
                self.rs = rs;
                self.nibble = false;
            }
            self.nibble = !self.nibble;
        }
        if rs {
            self.data_write(data);
        } else {
            self.control_write(data);
        }
    }

    fn control_write(&mut self, data: u8) {
        if self.eight_bits {
            self.ir = data;
        } else if self.nibble {
            self.ir = data & 0xf0;
            return;
        } else {
            self.ir |= data >> 4;
        }
        let ir = self.ir;
        if ir & 0x80 != 0 {
            self.cgram_active = false;
            self.ac = ir & 0x7f;
            self.correct_ac();
            return;
        }
        if ir & 0x40 != 0 {
            self.cgram_active = true;
            self.ac = ir & 0x3f;
            return;
        }
        if ir & 0x20 != 0 {
            let eight = ir & 0x10 != 0;
            let two = ir & 0x08 != 0;
            let tall = !two && ir & 0x04 != 0;
            // Once other instructions came, only a change of interface width is taken.
            if !self.first_command
                && self.eight_bits == eight
                && (self.tall != tall || self.two_lines != two)
            {
                return;
            }
            self.first_command = true;
            self.tall = tall;
            self.eight_bits = eight;
            self.two_lines = two;
            self.correct_ac();
            return;
        }
        if ir & 0x10 != 0 {
            // A cursor shift moves the address counter; a display shift is not followed.
            if ir & 0x08 == 0 {
                self.step_ac(ir & 0x04 != 0);
            }
        } else if ir & 0x08 != 0 {
            // Display on/off: not followed.
        } else if ir & 0x04 != 0 {
            self.increment = ir & 0x02 != 0;
        } else if ir & 0x02 != 0 {
            self.ac = 0;
            self.cgram_active = false;
            self.increment = true;
        } else if ir & 0x01 != 0 {
            self.ac = 0;
            self.cgram_active = false;
            self.increment = true;
            self.ddram = [0x20; 0x80];
            return;
        }
        self.first_command = false;
    }

    fn data_write(&mut self, data: u8) {
        if self.eight_bits {
            self.dr = data;
        } else if self.nibble {
            self.dr = data & 0xf0;
            return;
        } else {
            self.dr |= data >> 4;
        }
        if self.cgram_active {
            self.cgram[usize::from(self.ac & 0x3f)] = self.dr;
        } else {
            self.ddram[usize::from(self.ac & 0x7f)] = self.dr;
        }
        self.step_ac(self.increment);
    }
}

/// The 6551 ACIA with nothing on its port: the registers read back, the transmitter always
/// ready once enabled, nothing received, no interrupt.
#[derive(Clone, Copy, Debug, Default)]
struct Acia {
    command: u8,
    control: u8,
}

impl Acia {
    fn read(&self, offset: u16) -> u8 {
        match offset & 3 {
            // DCD and DSR high (inactive) with nothing on the port; TDRE seen once RTS (tied
            // to CTS) is driven by the transmitter's control bits.
            1 => 0x60 | if self.command & 0x0c != 0 { 0x10 } else { 0 },
            2 => self.command,
            3 => self.control,
            _ => 0,
        }
    }

    fn write(&mut self, offset: u16, data: u8) {
        match offset & 3 {
            1 => self.command &= !0x1f,
            2 => self.command = data,
            3 => self.control = data,
            _ => {}
        }
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    forte: bool,
    /// The bank at `$8000`: the region's offset, `0x8000` or `0x10000`.
    bank: usize,
    /// The 74145's selected line: 0 to 7, or more for none.
    line: u8,
    /// The board LEDs' byte (Super Expert).
    leds: u8,
    lcd: Hd44780,
    lcd_control: u8,
    lcd_data: u8,
    acia: Acia,
    /// Keys held down, by line.
    keys: [u8; 8],
    /// The pieces the magnets see (Super Expert).
    occupied: Bitboard,
    /// The square pressed now (Super Forte).
    pressed: Press,
    lamps: Lamps,
    now: u64,
}

impl Io {
    /// The board's squares on the selected rank: file a in bit 7, a high bit for a piece seen
    /// or a square pressed; inverted on the bus.
    #[inline]
    fn board(&self) -> u8 {
        let rank = u32::from(self.line);
        if rank > 7 {
            return 0xff;
        }
        let squares = if self.forte {
            self.pressed.rank(rank)
        } else {
            (self.occupied.0 >> (8 * rank)) as u8
        };
        !squares.reverse_bits()
    }

    /// The keys of the selected line, in bits 5 to 7, low when held.
    #[inline]
    fn panel(&self) -> u8 {
        let keys = if self.line > 7 {
            0
        } else {
            self.keys[usize::from(self.line & 7)]
        };
        !(keys << 5) & 0xe0
    }

    /// The LED rows the selected line drives.
    #[inline]
    fn select(&self) -> u16 {
        if self.line > 7 { 0 } else { 1 << self.line }
    }

    /// The LCD's control lines: a write on E's falling edge with R/W low.
    fn lcd_control_w(&mut self, data: u8) {
        if self.lcd_control & !data & 4 != 0 && data & 2 == 0 {
            let rs = self.lcd_control & 1 != 0;
            self.lcd.write(rs, self.lcd_data);
        }
        self.lcd_control = data & 7;
        if self.forte {
            self.bank = if data & 8 != 0 { 0x10000 } else { 0x8000 };
            self.forte_lines(self.lcd_data);
        }
    }

    /// The Super Forte's 74145 (its D input from the LCD's E) and LEDs, on the LCD's data
    /// lines.
    fn forte_lines(&mut self, data: u8) {
        self.line = ((self.lcd_control << 1) & 8) | (data & 7);
        self.lamps.drive(self.now, self.select(), !data >> 5 & 3);
    }

    fn lcd_data_w(&mut self, data: u8) {
        if self.forte {
            self.forte_lines(data);
        }
        self.lcd_data = data;
    }

    #[inline]
    fn rom(&self, rom: &[u8], address: u16) -> u8 {
        let a = usize::from(address);
        if address < 0x8000 {
            rom[a & 0x7fff]
        } else {
            rom[(self.bank | (a & 0x7fff)) & 0x1ffff]
        }
    }

    /// The bank at `$8000` in the page table: the region's offset `bank`.
    fn map_bank(map: &mut Map, bank: usize) {
        map.rom(0x8000, 0xffff, |a| {
            (bank | usize::from(a & 0x7fff)) & 0x1ffff
        });
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        if address >= 0x2000 {
            return self.rom(mem.rom, address);
        }
        if address < 0x1ff0 {
            return mem.ram[usize::from(address) & 0x1fff];
        }
        match address {
            0x1ff0 => self.board(),
            0x1ff1 => self.panel(),
            0x1ffc..=0x1fff => self.acia.read(address),
            _ => 0,
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        let bank = self.bank;
        match address {
            0x0000..=0x1fef => mem.ram[usize::from(address) & 0x1fff] = value,
            0x1ff4 if !self.forte => {
                self.leds = value;
                self.lamps.drive(self.now, self.select(), value);
            }
            0x1ff5 if !self.forte => {
                self.bank = if value & 1 != 0 { 0x10000 } else { 0x8000 };
                self.line = value >> 4;
                self.lamps.drive(self.now, self.select(), self.leds);
            }
            0x1ff6 => self.lcd_control_w(value),
            0x1ff7 => self.lcd_data_w(value),
            0x1ffc..=0x1fff => self.acia.write(address, value),
            _ => {}
        }
        if self.bank != bank {
            Io::map_bank(mem.map, self.bank);
        }
    }
}

impl Board for Io {
    fn set_now(&mut self, now: u64) {
        self.now = now;
    }

    fn set_interrupt(&mut self, pins: &mut Pins, on: bool) {
        pins.set_irq(on);
    }

    fn next_event(&self) -> u64 {
        self.pressed.next_event()
    }

    fn service(&mut self, now: u64) {
        self.pressed.service(now);
    }
}

/// A Super Expert or Super Forte, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
    /// When the LEDs were last looked at.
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
    /// The machine switched on for the first time (its memory blank), its pieces in the
    /// starting position, from its set's ROMs in order (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let mut mem = Memory::new(model.image(set), 0x2000);
        // All ones at power-on (MAME's NVRAM default).
        mem.ram.fill(0xff);
        // The RAM's last page shares its page with the I/O.
        mem.map.ram(0x0000, 0x1eff, usize::from);
        mem.map.rom(0x2000, 0x7fff, |a| usize::from(a & 0x7fff));
        Io::map_bank(&mut mem.map, 0x8000);
        let io = Io {
            forte: model.forte(),
            bank: 0x8000,
            line: 0,
            leds: 0,
            lcd: Hd44780::default(),
            lcd_control: 0,
            lcd_data: 0,
            acia: Acia::default(),
            keys: [0; 8],
            occupied: Bitboard::from_rank(Rank::First)
                | Bitboard::from_rank(Rank::Second)
                | Bitboard::from_rank(Rank::Seventh)
                | Bitboard::from_rank(Rank::Eighth),
            pressed: Press::default(),
            lamps: Lamps::default(),
            now: 0,
        };
        let clock = model.clock();
        Machine {
            model,
            core: Core::new(mem, io, clock, Ticker::new(clock, 256, model.pulse())),
            looked: 0,
        }
    }

    pub fn model(&self) -> Model {
        self.model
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
        let (line, bit) = key.port_bit();
        self.core.board().keys[line] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board().keys[line] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Presses `square`, then waits for the rest of `seconds`: on the Super Forte a button
    /// pressed for a moment; on the Super Expert the square's sensor turned over for two thirds
    /// of the time (a piece lifted and put back, or one put and taken away), as MAME's sensor
    /// board does when it is told to.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        if self.model.forte() {
            let until = self.core.cycles() + self.model.delay();
            self.core.board().pressed = Press {
                square: Some(square),
                until,
            };
            return self.run(seconds, stop);
        }
        self.core.board().occupied.toggle(square);
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board().occupied.toggle(square);
        self.run(seconds / 3.0, stop)
    }

    /// Lifts the piece on `square` (or puts one there), then waits `seconds` (Super Expert).
    pub fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.core.board().occupied.set(square, occupied);
        self.run(seconds, stop)
    }

    /// The LEDs since the last look: on the Super Expert a row a rank (from the first), a
    /// column a file (bit 7 the a-file); on the Super Forte a row a line of the 74145, column 0
    /// its rank's LED, column 1 its file's (h for line 0).
    pub fn leds(&mut self) -> Leds {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        self.core.board().lamps.take(since, now)
    }

    /// The LCD's 16 characters as the HD44780 holds them (two lines of eight).
    pub fn lcd(&mut self) -> [u8; 16] {
        let ddram = &self.core.board().lcd.ddram;
        std::array::from_fn(|i| ddram[if i < 8 { i } else { 0x40 + i - 8 }])
    }

    /// The LCD as text, its custom characters as `?`.
    pub fn lcd_text(&mut self) -> String {
        self.lcd()
            .iter()
            .map(|&c| {
                if (0x20..0x7f).contains(&c) {
                    c as char
                } else {
                    '?'
                }
            })
            .collect()
    }

    /// The piece the program has on `square`, in its board in RAM (`$0300`, 16 bytes a rank
    /// from the eighth; the low three bits 2 a knight, 3 a rook, 4 a bishop, 5 a queen), as
    /// Ronco's interface reads a promotion; only those four pieces are told.
    pub fn program_piece(&mut self, square: Square) -> Option<Role> {
        let address = 0x0300 + 16 * (7 - usize::from(square.rank())) + usize::from(square.file());
        match self.core.mem().ram[address & 0x1fff] & 7 {
            5 => Some(Role::Queen),
            3 => Some(Role::Rook),
            4 => Some(Role::Bishop),
            2 => Some(Role::Knight),
            _ => None,
        }
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::r65c02::{self, FINGER, Sensory};

/// An LED on for this share of a look is lit: eight rows share the time.
const LIT: f32 = 0.03;

/// The level the machine starts at, as a square pressed after Set Level.
const FIRST_LEVEL: &str = "a1";

/// A level: the square pressed after Set Level (`a1` to `h8`).
fn level_square(level: &str) -> Option<Square> {
    let level = level.trim();
    if level.len() != 2 {
        return None;
    }
    let mut chars = level.chars();
    let file = File::from_char(chars.next()?.to_ascii_lowercase())?;
    let rank = Rank::from_char(chars.next()?)?;
    Some(Square::from_coords(file, rank))
}

impl Machine {
    /// Sets the level as Ronco's interface does: Sound (off), Set Level, the level's square,
    /// Go; Sound (on), Set Level and Go again.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(square) = level_square(level) else {
            return Ok(());
        };
        self.press(Key::Bishop, 0.6, stop)?;
        self.press(Key::SetLevel, 0.6, stop)?;
        self.press_square(square, 0.6, stop)?;
        self.press(Key::Go, 0.6, stop)?;
        self.press(Key::Bishop, 0.6, stop)?;
        self.press(Key::SetLevel, 0.6, stop)?;
        self.press(Key::Go, 0.6, stop)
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
        !self.model.forte()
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
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::set_square(self, square, occupied, seconds, stop)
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

    fn look(&mut self) -> Bitboard {
        let leds = self.leds();
        let mut lit = Bitboard::EMPTY;
        if self.model.forte() {
            let rank = |r: usize| leds.duty(r, 0) > LIT;
            let file = |f: usize| leds.duty(7 - f, 1) > LIT;
            for r in (0..8).filter(|&r| rank(r)) {
                for f in (0..8).filter(|&f| file(f)) {
                    lit.add(Square::from_coords(
                        File::new(f as u32),
                        Rank::new(r as u32),
                    ));
                }
            }
        } else {
            for r in 0..8 {
                for f in 0..8 {
                    if leds.duty(r, 7 - f) > LIT {
                        lit.add(Square::from_coords(
                            File::new(f as u32),
                            Rank::new(r as u32),
                        ));
                    }
                }
            }
        }
        lit
    }

    /// The piece on the promotion square in the program's board (Ronco's interface).
    fn promotion(&mut self, to: Square) -> Option<Role> {
        self.program_piece(to)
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

    /// Go: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Go, FINGER, stop)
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

/// The machine switched on, New Game pressed and set to `level` (Ronco's interface).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(5.0, stop)?;
    m.press(Key::NewGame, 0.6, stop)?;
    m.run(1.0, stop)?;
    if level_square(level) != level_square(FIRST_LEVEL) {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A Super Expert or Super Forte playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct SuperExpert {
    model: Model,
    fresh: Machine,
    /// The square pressed after Set Level (`a1` to `h8`).
    level: String,
    follower: Follower<Machine>,
}

impl SuperExpert {
    /// The machine from its set's ROMs in order (`rom::load_set`), at `level`: the square
    /// pressed after Set Level (`d2` plays 5 s a move).
    pub fn new(model: Model, set: &[u8], level: &str) -> SuperExpert {
        let level = if level_square(level).is_some() {
            level.trim().to_ascii_lowercase()
        } else {
            FIRST_LEVEL.to_string()
        };
        SuperExpert {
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

impl Engine for SuperExpert {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: the square pressed after Set Level, `a1` to `h8`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") || level_square(value).is_none() {
            return;
        }
        let value = value.trim().to_ascii_lowercase();
        if value != self.level {
            self.level = value;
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
