//! Novag's Diablo 68000 and Scorpio 68000 (1991), David Kittinger's program on a 68000. The
//! hardware follows MAME's driver (`src/mame/novag/diablo.cpp`, BSD-3-Clause, copyright hap,
//! thanks to yoyo_chessboard and Berger):
//!
//! - a 68000 at 16 MHz, 64 KB of program ROM at 0 and 32 KB more (an opening book, its even
//!   bytes) at `$200000`, 64 KB of RAM for the hash table, 16 KB of battery-backed RAM;
//! - an interrupt 256 times a second at level 2, a pulse of 1.38 µs;
//! - a control byte: its bits 4 to 6 select a rank of the board, a column of LEDs and a pair of
//!   keys; bits 0 and 1 the HD44780 LCD controller's E and RS lines (its 16 characters show
//!   the levels, the moves, the pieces);
//! - the Diablo: a magnet board, an LED on each square; the Scorpio: a pressure-sensory board,
//!   an LED beside each rank and below each file (written with the control byte);
//! - 24 keys, three per line of the control byte;
//! - an R65C51 ACIA for the Novag Super System, idle here.
//!
//! The ROMs are the user's own (`engines/retro/diablo68.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use m68k::{Bus, BusFault, FunctionCode, IackResponse, Processor, Size};
use shakmaty::{Bitboard, File, Rank, Square};

use crate::bus68k::{self, Lines, Matrix, Shared};
pub use crate::follow::Halt;

/// The hash table's RAM (MAME's `hashtable` RAM): a cache of the program's searches, shared
/// by a machine's snapshots.
const HASH: usize = 0x1_0000;

/// The machines of the driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Diablo,
    DiabloB,
    DiabloC,
    DiabloD,
    Scorpio,
}

impl Model {
    pub const ALL: [Model; 5] = [
        Model::Diablo,
        Model::DiabloB,
        Model::DiabloC,
        Model::DiabloD,
        Model::Scorpio,
    ];

    /// The MAME set, the name on the card (`diablo68.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Diablo => "diablo68",
            Model::DiabloB => "diablo68a",
            Model::DiabloC => "diablo68b",
            Model::DiabloD => "diablo68c",
            Model::Scorpio => "scorpio68",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Diablo => "Diablo 68000 1991",
            Model::DiabloB => "Diablo 68000 (2) 1991",
            Model::DiabloC => "Diablo 68000 (3) 1991",
            Model::DiabloD => "Diablo 68000 (4) 1991",
            Model::Scorpio => "Scorpio 68000 1991",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The CPU clock.
    pub fn clock(self) -> u64 {
        16_000_000
    }

    /// The Scorpio's pressure sensors and side LEDs (else the Diablo's magnets and square LEDs).
    fn scorpio(self) -> bool {
        self == Model::Scorpio
    }

    /// The 128 KB the CPU reads (at 0, and from `$10000` at `$200000`), from the set's ROMs in
    /// order (`rom::load_set`): the program's even and odd bytes, then the book's even bytes.
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        let third = set.len() / 3;
        let mut image = crate::mephisto68k::interleave(&set[..third], &set[third..2 * third]);
        image.resize(0x1_0000, 0);
        for &b in &set[2 * third..] {
            image.extend([b, 0]);
        }
        image
    }
}

/// The keys, as MAME's `IN.0` to `IN.7` ports: (port, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Go,
    TakeBack,
    Right,
    SetLevel,
    FlipDisplay,
    Left,
    Hint,
    /// Priority, Tournament Book, a pawn.
    Pawn,
    /// Yes, Start.
    Yes,
    TraceForward,
    /// Pro-Op, Restore Game, a rook.
    Rook,
    /// No, End.
    No,
    ClearBoard,
    /// Best Move, Random, Review, a knight.
    Knight,
    PrintBook,
    ChangeColor,
    /// Sound, Info, a bishop.
    Bishop,
    PrintMoves,
    /// Verify, Set Up.
    Verify,
    /// Solve Mate, Infinite, a queen.
    Queen,
    PrintList,
    NewGame,
    /// Player/Player, Gambit Book, a king.
    King,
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

/// An HD44780 LCD controller, as far as its display RAM goes.
#[derive(Clone, Debug)]
struct Hd44780 {
    ddram: [u8; 128],
    /// The address counter, and whether it counts up.
    ac: u8,
    up: bool,
    /// Two lines, an 8-bit interface (else 4-bit, a nibble at a time).
    two_lines: bool,
    eight_bits: bool,
    /// The first nibble of a 4-bit transfer.
    nibble: Option<u8>,
    /// Writes go to the character RAM (else the display RAM).
    cgram: bool,
}

impl Hd44780 {
    fn new() -> Self {
        Hd44780 {
            ddram: [0x20; 128],
            ac: 0,
            up: true,
            two_lines: false,
            eight_bits: true,
            nibble: None,
            cgram: false,
        }
    }

    /// The address counter moved one step.
    fn step(&mut self) {
        let mask = if self.cgram { 0x3f } else { 0x7f };
        let mut ac = if self.up {
            self.ac.wrapping_add(1)
        } else {
            self.ac.wrapping_sub(1)
        } & mask;
        if !self.cgram && self.two_lines {
            ac = match (self.up, ac) {
                (true, 0x28) => 0x40,
                (true, 0x68) => 0x00,
                (false, 0x3f) => 0x27,
                (false, 0x7f) => 0x67,
                _ => ac,
            };
        }
        self.ac = ac;
    }

    /// A write: an instruction (`rs` low) or data.
    fn write(&mut self, rs: bool, data: u8) {
        let data = if self.eight_bits {
            data
        } else {
            match self.nibble.take() {
                None => {
                    self.nibble = Some(data & 0xf0);
                    return;
                }
                Some(high) => high | data >> 4,
            }
        };
        if rs {
            if !self.cgram {
                self.ddram[usize::from(self.ac & 0x7f)] = data;
            }
            self.step();
            return;
        }
        match data {
            0x01 => {
                self.ddram = [0x20; 128];
                self.ac = 0;
                self.up = true;
                self.cgram = false;
            }
            0x02..=0x03 => {
                self.ac = 0;
                self.cgram = false;
            }
            0x04..=0x07 => self.up = data & 2 != 0,
            0x10..=0x1f if data & 8 == 0 => {
                let up = self.up;
                self.up = data & 4 != 0;
                self.step();
                self.up = up;
            }
            0x20..=0x3f => {
                self.eight_bits = data & 0x10 != 0;
                self.two_lines = data & 0x08 != 0;
            }
            0x40..=0x7f => {
                self.ac = data & 0x3f;
                self.cgram = true;
            }
            0x80..=0xff => {
                self.ac = data & 0x7f;
                self.cgram = false;
            }
            _ => {}
        }
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    scorpio: bool,
    rom: Arc<[u8; 0x2_0000]>,
    nvram: Box<[u8; 0x4000]>,
    /// The line selected (rank, LEDs, keys).
    mux: u8,
    /// The LCD's E and RS lines as last written, its data byte.
    lcd_control: u8,
    lcd_data: u8,
    lcd: Hd44780,
    /// The LEDs' byte: the Diablo's files (file a in bit 7), the Scorpio's two side LEDs.
    leds: u8,
    keys: [u8; 8],
    occupied: Bitboard,
    pressed: Option<Square>,
    matrix: Matrix,
    irq: bool,
    base: u64,
    elapsed: u32,
}

impl Io {
    fn settle(&mut self) {
        let now = self.base + u64::from(self.elapsed);
        self.matrix.settle(now, 1 << self.mux, self.leds, 0);
    }

    /// MAME's `control_w`: the LCD's lines, the beeper, the line selected.
    fn control(&mut self, data: u8) {
        if self.lcd_control & !data & 1 != 0 {
            let rs = self.lcd_control & 2 != 0;
            self.lcd.write(rs, self.lcd_data);
        }
        self.lcd_control = data & 3;
        self.settle();
        self.mux = data >> 4 & 7;
    }

    /// The selected rank, a low bit per piece (file a in bit 7).
    fn board(&self) -> u8 {
        let rank = u32::from(self.mux);
        let data = if self.scorpio {
            self.pressed.map_or(0, |square| {
                if u32::from(square.rank()) == rank {
                    0x80 >> u32::from(square.file())
                } else {
                    0
                }
            })
        } else {
            ((self.occupied.0 >> (8 * rank)) as u8).reverse_bits()
        };
        !data
    }

    fn read_io(&mut self, a: u32) -> u8 {
        match a {
            // The ACIA's status: ready to send, no carrier, no data set.
            0x30_0002 => 0x70,
            0x3c_0000 => !self.keys[usize::from(self.mux)] & 7,
            0x3e_0000 => self.board(),
            _ => 0,
        }
    }

    fn write_io(&mut self, a: u32, value: u8) {
        match a {
            0x38_0000 if self.scorpio => {
                self.control(value);
                self.settle();
                self.leds = !value >> 2 & 3;
            }
            0x38_0000 => {
                self.settle();
                self.leds = value;
            }
            0x3a_0000 => self.lcd_data = value,
            0x3c_0000 if !self.scorpio => self.control(value),
            _ => {}
        }
    }
}

/// The CPU's bus: the I/O and the hash table.
struct Board<'a> {
    io: &'a mut Io,
    hash: &'a mut [u8; HASH],
}

impl Bus for Board<'_> {
    #[inline]
    fn read(&mut self, addr: u32, size: Size, _fc: FunctionCode) -> Result<u32, BusFault> {
        let a = addr & 0xff_ffff;
        let io = &mut *self.io;
        if a < 0x1_0000 {
            return Ok(bus68k::read(&io.rom, a, size));
        }
        if a.wrapping_sub(0x28_0000) < 0x1_0000 {
            return Ok(bus68k::read(self.hash, a, size));
        }
        if a.wrapping_sub(0xff_8000) < 0x4000 {
            return Ok(bus68k::read(&io.nvram, a, size));
        }
        if a.wrapping_sub(0x20_0000) < 0x1_0000 {
            return Ok(bus68k::read(&io.rom, a - 0x1f_0000, size));
        }
        let mut value = 0;
        for k in 0..size.bytes() {
            value = value << 8 | u32::from(io.read_io(a.wrapping_add(k)));
        }
        Ok(value)
    }

    #[inline]
    fn write(
        &mut self,
        addr: u32,
        size: Size,
        value: u32,
        _fc: FunctionCode,
    ) -> Result<(), BusFault> {
        let a = addr & 0xff_ffff;
        let io = &mut *self.io;
        if a.wrapping_sub(0x28_0000) < 0x1_0000 {
            bus68k::write(self.hash, a, size, value);
            return Ok(());
        }
        if a.wrapping_sub(0xff_8000) < 0x4000 {
            bus68k::write(&mut io.nvram, a, size, value);
            return Ok(());
        }
        let n = size.bytes();
        for k in 0..n {
            io.write_io(a.wrapping_add(k), (value >> (8 * (n - 1 - k))) as u8);
        }
        Ok(())
    }

    fn iack(&mut self, _level: u8) -> IackResponse {
        IackResponse::Autovector
    }
}

impl Lines for Board<'_> {
    #[inline(always)]
    fn ipl(&self) -> u8 {
        u8::from(self.io.irq) << 1
    }

    #[inline(always)]
    fn set_elapsed(&mut self, cycles: u32) {
        self.io.elapsed = cycles;
    }
}

/// A Diablo or Scorpio, its time counted in its CPU's cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Processor,
    io: Io,
    /// The hash table's 64 KB, which the machine's snapshots share ([`Shared`]).
    hash: Shared<HASH>,
    cycles: u64,
    ticks: u64,
    next_tick: u64,
    irq_until: u64,
    pressed_until: u64,
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("model", &self.model)
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

/// The interrupt: 32.768 kHz / 128, a pulse of 1.38 µs.
const TICKS: u64 = 256;
const PULSE_NS: u64 = 1_380;
/// How long a pressed square of the Scorpio reads pressed (MAME's sensor board delay).
const PRESSED_MS: u64 = 150;
/// An LED off for longer than this has gone off.
const GAP_MS: u64 = 50;

impl Machine {
    /// The machine switched on for the first time (its memory blank), its pieces in the
    /// starting position (`image`: [`Model::image`]).
    pub fn new(model: Model, image: &[u8]) -> Machine {
        let mut io = Io {
            scorpio: model.scorpio(),
            rom: bus68k::rom(image, 0),
            nvram: bus68k::filled(0xff),
            mux: 0,
            lcd_control: 0,
            lcd_data: 0,
            lcd: Hd44780::new(),
            leds: 0,
            keys: [0; 8],
            occupied: Bitboard::from_rank(Rank::First)
                | Bitboard::from_rank(Rank::Second)
                | Bitboard::from_rank(Rank::Seventh)
                | Bitboard::from_rank(Rank::Eighth),
            pressed: None,
            matrix: Matrix::new(model.clock() * GAP_MS / 1000),
            irq: false,
            base: 0,
            elapsed: 0,
        };
        let mut cpu = Processor::new(m68k::Model::M68000);
        let hash = Shared::new();
        cpu.reset(&mut Board {
            io: &mut io,
            hash: &mut hash.lock(),
        });
        Machine {
            model,
            cpu,
            io,
            hash,
            cycles: 0,
            ticks: 0,
            next_tick: model.clock() / TICKS,
            irq_until: 0,
            pressed_until: 0,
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
        let end = self.cycles + (seconds * clock as f64) as u64;
        let pulse = clock * PULSE_NS / 1_000_000_000;
        let shared = self.hash.clone();
        let mut hash = shared.lock();
        while self.cycles < end {
            let now = self.cycles;
            if now >= self.next_tick {
                self.io.irq = true;
                self.irq_until = self.next_tick + pulse;
                self.ticks += 1;
                self.next_tick = (self.ticks + 1) * clock / TICKS;
            }
            if self.io.irq && now >= self.irq_until {
                self.io.irq = false;
            }
            if self.io.pressed.is_some() && now >= self.pressed_until {
                self.io.pressed = None;
            }
            let mut deadline = end.min(self.next_tick);
            if self.io.irq {
                deadline = deadline.min(self.irq_until);
            }
            if self.io.pressed.is_some() {
                deadline = deadline.min(self.pressed_until);
            }
            self.io.base = now;
            let used = bus68k::run_slice(
                &mut self.cpu,
                &mut Board {
                    io: &mut self.io,
                    hash: &mut hash,
                },
                (deadline - now).max(1) as u32,
            );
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

    /// Lifts the piece on `square` (or puts one there), then waits `seconds` (the Diablo's
    /// magnets).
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

    /// Presses `square`: the Scorpio's sensor pressed for a moment, the Diablo's magnet sensor
    /// forced the other way for two thirds of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        if self.io.scorpio {
            self.io.pressed = Some(square);
            self.pressed_until = self.cycles + self.model.clock() * PRESSED_MS / 1000;
            return self.run(seconds, stop);
        }
        let occupied = self.io.occupied.contains(square);
        self.io.occupied.set(square, !occupied);
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io.occupied.set(square, occupied);
        self.run(seconds / 3.0, stop)
    }

    /// The LCD's display RAM at `address` (the first line at `$00`, the second at `$40`).
    pub fn lcd(&self, address: u8) -> u8 {
        self.io.lcd.ddram[usize::from(address & 0x7f)]
    }

    /// The LCD's two lines of 8 characters.
    pub fn lcd_text(&self) -> String {
        (0..8)
            .chain(0x40..0x48)
            .map(|a| char::from(self.lcd(a)))
            .map(|c| {
                if c.is_ascii_graphic() || c == ' ' {
                    c
                } else {
                    '?'
                }
            })
            .collect()
    }

    /// The LEDs since the last look.
    pub fn leds(&mut self) -> Leds {
        self.io.base = self.cycles;
        self.io.elapsed = 0;
        self.io.settle();
        Leds {
            scorpio: self.io.scorpio,
            look: self.io.matrix.look(self.cycles),
        }
    }
}

/// The LEDs over a look.
#[derive(Clone, Debug)]
pub struct Leds {
    scorpio: bool,
    look: bus68k::Look,
}

impl Leds {
    /// The LED of `line` and `bit` was on all through the look.
    pub fn steady(&self, line: usize, bit: usize) -> bool {
        self.look.steady[(line * 8 + bit) & 127]
    }

    /// The share of the look the LED of `line` and `bit` was on.
    pub fn duty(&self, line: usize, bit: usize) -> f32 {
        self.look.duty[(line * 8 + bit) & 127]
    }

    /// The Diablo's squares lit all through the look: the lines are its ranks, file a in bit 7.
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

    /// The Scorpio's square shown: one rank LED (bit 1 of the rank's line) and one file LED
    /// (bit 0 of line 7 for file a … line 0 for file h) lit all through the look.
    pub fn square(&self) -> Option<Square> {
        if !self.scorpio {
            return self.squares().single_square();
        }
        let ranks: Vec<u32> = (0..8).filter(|&r| self.steady(r as usize, 1)).collect();
        let files: Vec<u32> = (0..8).filter(|&l| self.steady(l as usize, 0)).collect();
        match (ranks.as_slice(), files.as_slice()) {
            ([rank], [line]) => Some(Square::from_coords(File::new(7 - line), Rank::new(*rank))),
            _ => None,
        }
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};
use crate::mephisto::Key as MephistoKey;
use crate::pressure::{self, PressureBoard};
use crate::sensors::{self, SensorBoard};

/// How long a finger stays on a key or a square (Ronco's interfaces).
const FINGER: f64 = 0.6;

/// A level: the square pressed after Set Level (`a1` to `h8`).
fn level_square(level: &str) -> Option<Square> {
    level.trim().parse().ok()
}

/// The piece the LCD's character `c` draws, as the Novags' own characters do.
fn piece_char(c: u8) -> Option<Role> {
    match c & 0xf7 {
        0x02 => Some(Role::Queen),
        0x03 => Some(Role::Rook),
        0x04 => Some(Role::Bishop),
        0x05 => Some(Role::Knight),
        _ => None,
    }
}

impl Machine {
    /// Sets the level: Set Level, the level's square, Go (Ronco's interfaces).
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(square) = level_square(level) else {
            return Ok(());
        };
        self.press(Key::SetLevel, FINGER, stop)?;
        self.press_square(square, FINGER, stop)?;
        self.press(Key::Go, FINGER, stop)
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

    /// Verify, the square pressed: the LCD names its piece; the square again, Go (Ronco's
    /// interface).
    fn promotion_after(
        &mut self,
        to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        Machine::press(self, Key::Verify, 1.0, stop)?;
        Machine::press_square(self, to, 1.0, stop)?;
        Machine::run(self, 1.0, stop)?;
        let piece = piece_char(self.lcd(0x41));
        Machine::press_square(self, to, 1.0, stop)?;
        Machine::press(self, Key::Go, 1.0, stop)?;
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

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::press(self, Machine::piece_key(role), 1.0, stop)
    }

    /// The square of the side LEDs; a promotion's piece in the LCD's third character (Ronco's
    /// interface for the Forte, the Scorpio's model).
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (self.leds().square(), piece_char(self.lcd(0x42)))
    }

    fn promotion_after(
        &mut self,
        _to: Square,
        _stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        Ok(piece_char(self.lcd(0x42)))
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
        if self.io.scorpio {
            pressure::play(self, position, m, stop)
        } else {
            sensors::play(self, position, m, stop)
        }
    }

    /// Go: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::press(self, Key::Go, 1.0, stop)?;
        Machine::run(self, 1.0, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        if self.io.scorpio {
            pressure::answer(self, position, longest, stop)
        } else {
            sensors::answer(self, position, longest, stop)
        }
    }
}

/// The machine switched on, New Game pressed, and set to `level` (Ronco's interfaces: it starts
/// at `a1`).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    m.press(Key::NewGame, FINGER, stop)?;
    m.run(if m.io.scorpio { 3.0 } else { 1.0 }, stop)?;
    if level != "a1" {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A Diablo or Scorpio playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Diablo {
    model: Model,
    fresh: Machine,
    /// The square pressed after Set Level (`a1`…).
    level: String,
    follower: Follower<Machine>,
}

impl Diablo {
    /// The machine from its MAME set's ROMs in order (`rom::load_set`, made into its memory by
    /// [`Model::image`]), at `level`: the square pressed after Set Level (`a1` to `h8`).
    pub fn new(model: Model, set: &[u8], level: &str) -> Diablo {
        let level = match level_square(level) {
            Some(_) => level.trim().to_ascii_lowercase(),
            None => "a1".to_string(),
        };
        Diablo {
            model,
            fresh: Machine::new(model, &model.image(set)),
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

impl Engine for Diablo {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: the square pressed after Set Level, `a1` to `h8`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        let value = value.trim().to_ascii_lowercase();
        if name.eq_ignore_ascii_case("level")
            && level_square(&value).is_some()
            && value != self.level
        {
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
