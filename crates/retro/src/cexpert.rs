//! Novag's Constellation Expert (1985) and Constellation Forte (1986–1987), David Kittinger's
//! programs (Intelligent Heuristic Programming) on an R65C02 at 5 MHz, on hardware close to the
//! Super Constellation's ([`crate::novag`]). They follow MAME's drivers
//! (`src/mame/novag/cexpert.cpp`, `cforte.cpp`; BSD-3-Clause, copyright hap, thanks to
//! Berger):
//!
//! - 4 KB of RAM, the two 32 KB ROMs from `$1800` (Expert) or `$2000` (Forte);
//! - a mux byte that selects ranks of the board and lines of keys, two keys a line, and gives
//!   the LEDs' columns; a control byte that selects the LEDs' rows;
//! - the Expert: an IRQ 482.5 times a second from a 555 timer, held 15.2 µs; a magnet board (it
//!   sees where pieces stand), a LED on each square (a row a file, a column a rank) and a row of
//!   status LEDs;
//! - the Forte: an IRQ 256 times a second (32.768 kHz / 128), held 11 µs; a button board, three
//!   rows of LEDs as on the Super Constellation (status, ranks, files), and a 10-digit LCD on an
//!   HLCD0538, where it shows its promotion's piece.
//!
//! The ROMs are the user's own (`engines/retro/cexpert.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory, Pins};
use shakmaty::{Bitboard, File, Rank, Role, Square};

pub use crate::follow::Halt;
pub use crate::novag::Key;
use crate::r65c02::{Board, Core, Lamps, Leds, Press, Ticker};

/// The machines of this family, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Expert,
    ForteA,
    ForteA2,
    ForteB,
    ForteB2,
}

impl Model {
    pub const ALL: [Model; 5] = [
        Model::Expert,
        Model::ForteA,
        Model::ForteA2,
        Model::ForteB,
        Model::ForteB2,
    ];

    /// The MAME set, the name on the card (`cexpert.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Expert => "cexpert",
            Model::ForteA => "cfortea",
            Model::ForteA2 => "cfortea1",
            Model::ForteB => "cforteb",
            Model::ForteB2 => "cforteb1",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Expert => "Constellation Expert 1985",
            Model::ForteA => "Constellation Forte A 1986",
            Model::ForteA2 => "Constellation Forte A2 1986",
            Model::ForteB => "Constellation Forte B 1987",
            Model::ForteB2 => "Constellation Forte B2 1987",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The Constellation Forte (else the Expert).
    pub fn forte(self) -> bool {
        self != Model::Expert
    }

    /// The CPU clock: 5 MHz.
    pub fn clock(self) -> u64 {
        5_000_000
    }

    /// The IRQ's period, as a fraction of cycles: 482.5 Hz from the Expert's 555, 256 Hz from
    /// the Forte's 32.768 kHz crystal; and the cycles it is held.
    fn irq(self) -> Ticker {
        if self.forte() {
            Ticker::new(self.clock(), 256, self.clock() * 11 / 1_000_000)
        } else {
            Ticker::new(self.clock() * 2, 965, self.clock() * 152 / 10_000_000)
        }
    }

    /// How long a pressed square reads pressed (MAME's sensor board delay: 200 ms), in cycles.
    fn delay(self) -> u64 {
        self.clock() / 5
    }

    /// Where the program reads its keys (and writes the mux) and its board (and writes the
    /// control byte).
    fn ports(self) -> (u16, u16) {
        if self.forte() {
            (0x1e00, 0x1f00)
        } else {
            (0x1200, 0x1300)
        }
    }

    fn rom_start(self) -> u16 {
        if self.forte() { 0x2000 } else { 0x1800 }
    }

    /// The 64 KB the CPU's addresses read, from the set's two ROMs in order (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x10000]> {
        crate::r65c02::image(&[(0, set)])
    }
}

/// The HLCD0538 LCD driver, as MAME has it (`hlcd0538.cpp`): bits shifted in on the clock's
/// falling edge, latched to the outputs on the LCD line's rising edge; four of its outputs are
/// the LCD's commons, the others two segments of each of 13 digits a common.
#[derive(Clone, Copy, Debug, Default)]
struct Hlcd0538 {
    clock: bool,
    lcd: bool,
    shift: u64,
    /// Each digit's segments, two bits a common.
    digits: [u8; 13],
}

impl Hlcd0538 {
    fn write(&mut self, data: bool, clock: bool, lcd: bool) {
        if self.clock && !clock {
            self.shift = (self.shift << 1 | u64::from(data)) & 0x3_ffff_ffff;
        }
        self.clock = clock;
        if lcd && !self.lcd {
            let columns = self.shift;
            self.shift = 0;
            for common in 0..4 {
                if columns >> common & 1 == 0 {
                    continue;
                }
                let segments = columns >> 8;
                for (digit, d) in self.digits.iter_mut().enumerate() {
                    let two = (segments >> (2 * digit) & 3) as u8;
                    *d = (*d & !(3 << (2 * common))) | two << (2 * common);
                }
            }
        }
        self.lcd = lcd;
    }

    /// Digit `n`'s 7 segments (bit 0 segment a … bit 6 g, bit 7 the dot): MAME's row `n + 3`.
    fn digit(&self, n: usize) -> u8 {
        let d = self.digits[n.min(12)];
        let bit = |b: u8| (d >> b) & 1;
        bit(7) << 7
            | bit(2) << 6
            | bit(0) << 5
            | bit(4) << 4
            | bit(6) << 3
            | bit(5) << 2
            | bit(3) << 1
            | bit(1)
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    forte: bool,
    rom_start: u16,
    ports: (u16, u16),
    /// Ranks and key lines selected; the LEDs' columns.
    mux: u8,
    /// The LEDs' rows (Forte: bits 4 to 6; Expert: a 74145 on bits 4 to 7), the LCD's lines.
    control: u8,
    keys: [u8; 8],
    /// The pieces the magnets see (Expert).
    occupied: Bitboard,
    /// The square pressed now (Forte).
    pressed: Press,
    lcd: Hlcd0538,
    lamps: Lamps,
    now: u64,
}

impl Io {
    /// The board on the selected ranks (mux bit n for the rank 8 − n): file a in bit 7, a high
    /// bit for a piece seen or a square pressed; inverted on the bus.
    fn board(&self) -> u8 {
        let mut data = 0u8;
        for line in 0..8u32 {
            if self.mux & (1 << line) == 0 {
                continue;
            }
            let rank = 7 - line;
            data |= if self.forte {
                self.pressed.rank(rank)
            } else {
                (self.occupied.0 >> (8 * rank)) as u8
            };
        }
        !data.reverse_bits()
    }

    /// The keys of the selected lines: the first in bit 6, the second in bit 7, low when held.
    fn panel(&self) -> u8 {
        let mut data = 0;
        for (line, keys) in self.keys.iter().enumerate() {
            if self.mux & (1 << line) != 0 {
                data |= keys << 6;
            }
        }
        !data
    }

    /// The LED rows the control byte selects.
    fn rows(&self) -> u16 {
        if self.forte {
            u16::from(self.control >> 4 & 7)
        } else {
            1 << (self.control >> 4)
        }
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        if address >= self.rom_start {
            return mem.rom[usize::from(address)];
        }
        if address < 0x1000 {
            return mem.ram[usize::from(address) & 0xfff];
        }
        if address == self.ports.0 {
            self.panel()
        } else if address == self.ports.1 {
            self.board()
        } else {
            0
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        if address < 0x1000 {
            mem.ram[usize::from(address) & 0xfff] = value;
        } else if address == self.ports.0 {
            self.mux = value;
            self.lamps.drive(self.now, self.rows(), value);
        } else if address == self.ports.1 {
            self.control = value;
            if self.forte {
                self.lcd
                    .write(value & 1 != 0, value & 2 != 0, value & 4 != 0);
            }
            self.lamps.drive(self.now, self.rows(), self.mux);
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

/// A Constellation Expert or Forte, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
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
        let mut mem = Memory::new(model.image(set), 0x1000);
        // MAME's NVRAM default: all ones on the Expert, zeros on the Forte.
        mem.ram.fill(if model.forte() { 0 } else { 0xff });
        mem.map.ram(0x0000, 0x0fff, usize::from);
        mem.map.rom(model.rom_start(), 0xffff, usize::from);
        let io = Io {
            forte: model.forte(),
            rom_start: model.rom_start(),
            ports: model.ports(),
            mux: 0,
            control: 0,
            keys: [0; 8],
            occupied: Bitboard::from_rank(Rank::First)
                | Bitboard::from_rank(Rank::Second)
                | Bitboard::from_rank(Rank::Seventh)
                | Bitboard::from_rank(Rank::Eighth),
            pressed: Press::default(),
            lcd: Hlcd0538::default(),
            lamps: Lamps::default(),
            now: 0,
        };
        Machine {
            model,
            core: Core::new(mem, io, model.clock(), model.irq()),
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
        self.core.board().keys[line & 7] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board().keys[line & 7] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Presses `square`, then waits for the rest of `seconds`: on the Forte a button pressed
    /// for a moment; on the Expert the square's sensor turned over for two thirds of the time,
    /// as MAME's sensor board does when it is told to.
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

    /// Lifts the piece on `square` (or puts one there), then waits `seconds` (Expert).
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

    /// The LEDs since the last look: on the Expert a row a file (8 the status LEDs), column n
    /// the rank 8 − n; on the Forte row 0 the status LEDs, row 1 the ranks (column n the rank
    /// 8 − n), row 2 the files.
    pub fn leds(&mut self) -> Leds {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        self.core.board().lamps.take(since, now)
    }

    /// The Forte's LCD: its ten digits, left to right, as 7-segment patterns (bit 0 segment a …
    /// bit 6 g, bit 7 the dot): MAME's `digit4` to `digit13`.
    pub fn lcd(&mut self) -> [u8; 10] {
        let lcd = self.core.board().lcd;
        std::array::from_fn(|i| lcd.digit(i + 1))
    }

    /// A byte of the program's RAM.
    pub fn ram(&mut self, address: u16) -> u8 {
        self.core.mem().ram[usize::from(address) & 0xfff]
    }

    /// The piece the program has on `square`, in its board in RAM (`$0300`, 16 bytes a rank
    /// from the eighth; the low three bits 2 a knight, 3 a rook, 4 a bishop, 5 a queen), as
    /// Ronco's interface reads the Expert's promotion; only those four pieces are told.
    pub fn program_piece(&mut self, square: Square) -> Option<Role> {
        let address = 0x0300 + 16 * (7 - u16::from(square.rank())) + u16::from(square.file());
        piece_of(self.ram(address))
    }
}

fn piece_of(code: u8) -> Option<Role> {
    match code & 7 {
        5 => Some(Role::Queen),
        3 => Some(Role::Rook),
        4 => Some(Role::Bishop),
        2 => Some(Role::Knight),
        _ => None,
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::r65c02::{self, FINGER, Sensory};

/// An LED on for this share of a look is lit.
const LIT: f32 = 0.03;

/// A level as Randy's tables and Ronco's interfaces write it: the Expert's number (1 to 14);
/// the Forte's square pressed after Set Level (`a1` to `b8`), then for `b8` its time controls
/// (`60/00:10`: moves, then hours and minutes, or `99/00:05` a game in five minutes).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Level {
    Number(u8),
    Square(Square, String),
}

impl Level {
    fn parse(model: Model, text: &str) -> Option<Level> {
        let text = text.trim().to_ascii_lowercase();
        if !model.forte() {
            let n: u8 = text.parse().ok()?;
            return (1..=14).contains(&n).then_some(Level::Number(n));
        }
        let (square, controls) = text.split_once(' ').unwrap_or((&text, ""));
        let mut chars = square.chars();
        let file = File::from_char(chars.next()?)?;
        let rank = Rank::from_char(chars.next()?)?;
        if chars.next().is_some() || u32::from(file) > 1 {
            return None;
        }
        let square = Square::from_coords(file, rank);
        let controls = controls.trim();
        // `mm/hh:mm`, once or twice: two digits, a slash, two, a colon, two.
        let well_formed = controls.split(' ').all(|c| {
            let b = c.as_bytes();
            b.len() == 8
                && b[2] == b'/'
                && b[5] == b':'
                && [0, 1, 3, 4, 6, 7].iter().all(|&i| b[i].is_ascii_digit())
        });
        if !controls.is_empty() && (square != Square::B8 || !well_formed) {
            return None;
        }
        Some(Level::Square(square, controls.to_string()))
    }

    /// The level the machine starts at.
    fn first(model: Model) -> Level {
        if model.forte() {
            Level::Square(Square::A1, String::new())
        } else {
            Level::Number(1)
        }
    }
}

/// A short press, as Ronco's interfaces press keys while setting a level.
const TAP: f64 = 0.5;

impl Machine {
    /// Sets the level as Ronco's interfaces do. The Expert: Set Level, the square of the level
    /// on the a-file (a8 and Set Level again for levels 9 to 14), Go. The Forte: Sound (off),
    /// Set Level, the level's square, its time controls digit by digit, Go; Sound (on), Set
    /// Level and Go again.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match Level::parse(self.model, level) {
            Some(Level::Number(n)) => {
                self.press(Key::SetLevel, FINGER, stop)?;
                let rank = Rank::new(u32::from(n.min(8)) - 1);
                self.touch_level(Square::from_coords(File::A, rank), stop)?;
                for _ in 8..n {
                    self.press(Key::SetLevel, TAP, stop)?;
                }
                self.press(Key::Go, FINGER, stop)
            }
            Some(Level::Square(square, controls)) => {
                self.press(Key::Bishop, TAP, stop)?;
                self.press(Key::SetLevel, TAP, stop)?;
                self.touch_level(square, stop)?;
                self.type_controls(&controls, stop)?;
                self.press(Key::Go, TAP, stop)?;
                self.press(Key::Bishop, TAP, stop)?;
                self.press(Key::SetLevel, TAP, stop)?;
                self.press(Key::Go, TAP, stop)
            }
            None => Ok(()),
        }
    }

    /// Presses a level's square with a pause before and after, as Ronco's plugin does when it
    /// switches its sensor board over to pressing (the Expert takes no Go too soon after).
    fn touch_level(&mut self, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(TAP, stop)?;
        self.press_square(square, TAP, stop)?;
        self.run(TAP, stop)
    }

    /// The Forte's digit `n` of the time control shown, as its RAM holds it (`$0C20`, a blank
    /// while it flashes: looked at again).
    fn shown_digit(&mut self, n: u16, stop: &dyn Fn() -> bool) -> Result<u8, Halt> {
        for _ in 0..20 {
            let d = self.ram(0x0c20 + n) & 0x7f;
            if d != 0x20 {
                return Ok(d);
            }
            self.run(TAP, stop)?;
        }
        Ok(0)
    }

    /// Types time controls (`60/00:10`, once or twice) as Ronco's interface does: Time Control,
    /// then each digit brought to its value with Right and Left and taken with Yes; Flip
    /// Display and Time Control again for the second control.
    fn type_controls(&mut self, controls: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // Change Color: Time Control. Clear Board: Flip Display. Go: Right. Take Back: Left.
        // Hint: Yes.
        let text: Vec<u8> = controls.bytes().filter(|&c| c != b' ').collect();
        for (i, &c) in text.iter().enumerate() {
            let i = i + 1;
            if i == 1 {
                self.press(Key::ChangeColor, TAP, stop)?;
            }
            let j = i % 9;
            if j == 0 {
                self.press(Key::ClearBoard, TAP, stop)?;
                self.press(Key::ChangeColor, TAP, stop)?;
                continue;
            }
            if j == 3 || j == 6 || !c.is_ascii_digit() {
                continue;
            }
            let position = match j {
                1 | 4 => 4,
                2 | 5 => 5,
                7 => 6,
                _ => 7,
            };
            let shown = self.shown_digit(position, stop)?;
            let mut d = i32::from(c - b'0') - i32::from(shown);
            let base = if j == 7 { 6 } else { 10 };
            if d > base / 2 {
                d -= base;
            } else if d < -(base / 2) {
                d += base;
            }
            let key = if d > 0 { Key::Go } else { Key::TakeBack };
            for _ in 0..d.unsigned_abs() {
                self.press(key, TAP / 2.0, stop)?;
            }
            self.press(Key::Hint, TAP, stop)?;
        }
        Ok(())
    }
}

/// The Forte's promotion piece, on the LCD's fifth digit (MAME's `digit8`): q, r, b, n
/// (Ronco's interface).
fn promotion_on_lcd(digit: u8) -> Option<Role> {
    match digit {
        0x67 => Some(Role::Queen),
        0x50 => Some(Role::Rook),
        0x7c => Some(Role::Bishop),
        0x54 => Some(Role::Knight),
        _ => None,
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
        for f in 0..8u32 {
            for r in 0..8u32 {
                let on = if self.model.forte() {
                    leds.duty(1, 7 - r as usize) > LIT && leds.duty(2, f as usize) > LIT
                } else {
                    leds.duty(f as usize, 7 - r as usize) > LIT
                };
                if on {
                    lit.add(Square::from_coords(File::new(f), Rank::new(r)));
                }
            }
        }
        lit
    }

    /// The Expert's piece in its board in RAM; the Forte's on its LCD (Ronco's interfaces).
    fn promotion(&mut self, to: Square) -> Option<Role> {
        if self.model.forte() {
            promotion_on_lcd(self.lcd()[4] & 0x7f)
        } else {
            self.program_piece(to)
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

/// The machine switched on, New Game pressed and set to `level` (Ronco's interfaces).
fn switched_on(fresh: &Machine, level: &Level, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(2.0, stop)?;
    m.press(Key::NewGame, FINGER, stop)?;
    m.run(1.0, stop)?;
    // The Expert's level is always set (Ronco's interface); the Forte's when it is not a1.
    if m.model.forte() && *level == Level::first(m.model) {
        return Ok(m);
    }
    let text = match level {
        Level::Number(n) => n.to_string(),
        Level::Square(square, controls) => format!("{square} {controls}"),
    };
    m.set_level(&text, stop)?;
    m.run(1.0, stop)?;
    Ok(m)
}

/// A Constellation Expert or Forte playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Constellation {
    model: Model,
    fresh: Machine,
    level: Level,
    follower: Follower<Machine>,
}

impl Constellation {
    /// The machine from its set's ROMs in order (`rom::load_set`), at `level`: the Expert's
    /// number (1 to 14: `1` plays 5 s a move), the Forte's square after Set Level and time
    /// controls (`a1` plays 5 s a move, `b8 99/00:05` a game in 5 minutes).
    pub fn new(model: Model, set: &[u8], level: &str) -> Constellation {
        Constellation {
            model,
            fresh: Machine::new(model, set),
            level: Level::parse(model, level).unwrap_or_else(|| Level::first(model)),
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
        let (fresh, level) = (&self.fresh, &self.level);
        self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )
    }
}

impl Engine for Constellation {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: the Expert's number, 1 to 14; the Forte's square after Set Level (`a1` to
    /// `b8`), with time controls after `b8`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = Level::parse(self.model, value)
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
