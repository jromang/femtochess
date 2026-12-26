//! Hegener + Glaser's Mephisto MM I (1983) and Mephisto Mirage (1984), Thomas Nitsche and Elmar
//! Henne's programs on an RCA CDP1806. The hardware follows MAME's driver
//! (`src/mame/hegenerglaser/mm1.cpp`, `mboard.cpp`, `mdisplay1.cpp`; BSD-3-Clause, copyright
//! hap, thanks to Berger):
//!
//! - a CDP1806 at 8 MHz, its program's 32 KB of ROM from `$0000`, 4 KB of RAM at `$D000` (seen
//!   again at `$F000`); MM I's opening library slot at `$8000` for the HG 170;
//! - no interrupt from outside: the program's clock is the CDP1806's own timer;
//! - eighteen keys (sixteen on the Mirage) in two lines of eight, the line's key selected by the
//!   OUT 2 byte (a low bit each) and read on EF3 and EF4;
//! - the modular board on INP 3 and OUT 4 and 5: the program selects ranks (a low bit each),
//!   reads a low bit for each square holding a piece (MM I's magnets; the Mirage's buttons) and
//!   lights the board's LEDs through the same selection;
//! - the 4-digit LCD of [`crate::machines::mephisto::brikett`] on OUT 6, its common driven by Q; EF1 on MM I: the
//!   piece notation (German, as MAME has it).
//!
//! MM I plays on its board, its move shown on the LCD and the board's LEDs, as Sandro Ronco's
//! `mame-chessengine` interface plays it (BSD-3-Clause); the Mirage plays by its keys, as his
//! interface for it does: a move typed, the machine's read on the LCD.
//!
//! The ROMs are the user's own (`engines/retro/mm1.zip`… on the card), never in this repository.

use std::sync::Arc;

use shakmaty::{Bitboard, Square};

use crate::cpu::cosmac::{self, Cpu};
use crate::devices::board::START;
use crate::devices::leds::{Duty, LedMatrix};
use crate::devices::seg7;
pub use crate::follow::Halt;
use crate::machines::mephisto::brikett::{Lcd, Levels};
pub use crate::machines::mephisto::panel::Key;
use crate::machines::mephisto::panel::{Panel, Question};
use crate::opponent::Program;
use crate::rom::VerifiedSet;

models! {
    /// The machines of this driver, by their MAME set.
    pub enum Model {
        Mm1 = "mm1",
        Mm1a = "mm1a",
        Mirage = "mmirage",
    }
}

/// The CPU clock: 8 MHz.
pub const CLOCK: u64 = 8_000_000;

impl Model {
    /// The machine plays on its board (MM I), else by its keys (the Mirage).
    pub fn plays_on_board(self) -> bool {
        self != Model::Mirage
    }

    fn levels(self) -> Levels {
        if self.plays_on_board() {
            Levels::Third
        } else {
            Levels::Second
        }
    }

    /// The 32 KB from `$0000`, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x8000]> {
        crate::image::placed(&[(0, set)])
    }
}

/// The keys: (line, bit) in MAME's `IN.0` and `IN.1`. The Mirage's STA is INFO, its LIST POS,
/// its REV MEM.
fn line_bit(model: Model, key: Key) -> (usize, u8) {
    if model == Model::Mirage {
        return match key {
            Key::Cl => (0, 0x01),
            Key::A1 => (0, 0x02),
            Key::Ent => (0, 0x04),
            Key::B2 => (0, 0x08),
            Key::Info => (0, 0x10),
            Key::C3 => (0, 0x20),
            Key::Lev => (0, 0x40),
            Key::D4 => (0, 0x80),
            Key::Pos => (1, 0x01),
            Key::E5 => (1, 0x02),
            Key::Black => (1, 0x04),
            Key::F6 => (1, 0x08),
            Key::White => (1, 0x10),
            Key::G7 => (1, 0x20),
            Key::Mem => (1, 0x40),
            Key::H8 => (1, 0x80),
        };
    }
    match key {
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
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    rom: Arc<[u8; 0x8000]>,
    ram: [u8; 0x1000],
    /// MM I's empty module slot reads high.
    slot: bool,
    module: Option<Arc<[u8]>>,
    /// The keypad's selection (a high bit each), and the keys held down by line.
    keypad: u8,
    keys: [u8; 2],
    /// The board: its ranks selected (a low bit each), its LEDs' files, the squares holding a
    /// piece (MM I's magnets: the Mirage's buttons are never pressed here).
    mux: u8,
    leds: u8,
    occupied: Bitboard,
    magnets: bool,
    lamps: LedMatrix<128>,
    lcd: Lcd,
    /// The cycle count the current slice started at.
    now: u64,
}

impl cosmac::Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        match address {
            0x0000..=0x7fff => self.rom[usize::from(address & 0x7fff)],
            0xd000..=0xdfff | 0xf000..=0xffff => self.ram[usize::from(address & 0x0fff)],
            0x8000..=0xbfff if self.slot => self
                .module
                .as_ref()
                .map_or(0xff, |rom| rom[usize::from(address - 0x8000)]),
            _ => 0,
        }
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        if let 0xd000..=0xdfff | 0xf000..=0xffff = address {
            self.ram[usize::from(address & 0x0fff)] = value;
        }
    }

    /// INP 3: the board's selected ranks, a low bit for each square holding a piece.
    #[inline]
    fn input(&mut self, port: u8) -> u8 {
        if port != 3 {
            return 0;
        }
        let mut data = 0xff;
        if self.magnets {
            for rank in 0..8 {
                if self.mux & (1 << rank) == 0 {
                    data &= !((self.occupied.0 >> (8 * rank)) as u8);
                }
            }
        }
        data
    }

    #[inline]
    fn output(&mut self, port: u8, value: u8) {
        match port {
            2 => self.keypad = !value,
            4 => {
                self.mux = value;
                self.lamps
                    .drive(self.now, u32::from(!self.mux), u32::from(self.leds));
            }
            5 => {
                self.leds = value;
                self.lamps
                    .drive(self.now, u32::from(!self.mux), u32::from(self.leds));
            }
            6 => self.lcd.write(self.now, value),
            _ => {}
        }
    }

    /// EF3 and EF4: a selected key of line 0 or 1 held down; EF1: the piece notation (German).
    #[inline]
    fn ef(&mut self, line: u8) -> bool {
        match line {
            3 => self.keys[0] & self.keypad != 0,
            4 => self.keys[1] & self.keypad != 0,
            _ => false,
        }
    }

    #[inline]
    fn q(&mut self, on: bool) {
        self.lcd.set_common(self.now, on);
    }
}

/// The longest run of the CPU between two looks at the time, in clocks: the LEDs' resolution.
const SLICE: u64 = crate::machines::mephisto::brikett::SLICE;
/// Slices between two looks at the stop flag.
const STOP_EVERY: u32 = 256;

/// An MM I or a Mirage, its time counted in its CPU's clocks.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Cpu,
    io: Io,
}

debug_by_time!(Machine);

impl Machine {
    /// The machine switched on, its pieces on their starting squares, from its set's ROM
    /// (`rom::load_set`).
    pub fn new(model: Model, set: &VerifiedSet) -> Machine {
        let io = Io {
            rom: model.image(set.bytes()),
            ram: [0; 0x1000],
            slot: model != Model::Mirage,
            module: None,
            keypad: 0,
            keys: [0; 2],
            mux: 0xff,
            leds: 0,
            occupied: START,
            magnets: model.plays_on_board(),
            lamps: LedMatrix::new(8),
            lcd: Lcd::default(),
            now: 0,
        };
        Machine {
            model,
            cpu: Cpu::new(cosmac::Model::Cdp1806),
            io,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (line, bit) = line_bit(self.model, key);
        self.io.keys[line & 1] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io.keys[line & 1] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Lifts the piece on `square` (or puts one there) on MM I's board, then waits `seconds`.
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

    /// The board's LEDs since the last look: a row a rank, a column a file.
    pub fn leds(&mut self) -> Duty<128> {
        let now = self.cpu.cycles;
        self.io.lamps.look(now)
    }

    /// The LCD's four digits, left to right, as 7-segment patterns (bit 0 segment a … bit 6 g,
    /// bit 7 the dot).
    pub fn display(&self) -> [u8; 4] {
        self.io.lcd.digits(self.cpu.cycles)
    }

    /// The display as text: 7-segment patterns read as letters and digits, `?` otherwise.
    pub fn display_text(&self) -> String {
        self.display()
            .iter()
            .map(|&d| seg7::character(d & 0x7f))
            .collect()
    }

    /// The squares holding a piece, as the board sees them.
    pub fn occupied(&self) -> Bitboard {
        self.io.occupied
    }
}

// ---- The machine as an engine ----

use shakmaty::{Chess, Move, Role};

use crate::follow::{Clocked, FollowError, Hands, Shown, target};
use crate::machines::mephisto::brikett::{
    HAND_PAUSE, LIT, TAP, coordinate_key, first_level, lcd_move, level_keys,
};
use crate::player::keypad::{self, Keypad};
use crate::player::sensors::{self, FINGER, SensorBoard};

impl Machine {
    /// Sets `level` as Ronco's interfaces do: LEV, the level's keys, ENT. MM I takes a digit,
    /// the Mirage a letter and a digit (`a1` to `h8`), or `a8` to `d8` and a time a move (`b8
    /// 0005`: 5 seconds).
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(keys) = level_keys(self.model.levels(), level) else {
            return Ok(());
        };
        self.press(Key::Lev, TAP, stop)?;
        for key in keys {
            self.press(key, TAP, stop)?;
        }
        self.press(Key::Ent, TAP, stop)
    }

    /// Types `m`, the other side's move in `position`, on the Mirage: its squares (a castling
    /// the king's), then STA. The machine makes a promotion a queen: another piece cannot be
    /// told, and the machine cannot follow the game.
    fn type_move(
        &mut self,
        position: &Chess,
        m: Move,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let Some(from) = m.from() else {
            return Ok(());
        };
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Refused);
        }
        let to = target(position, m);
        for square in [from, to] {
            self.press(coordinate_key(u32::from(square.file())), TAP, stop)?;
            self.press(coordinate_key(u32::from(square.rank())), TAP, stop)?;
        }
        self.press(Key::Info, FINGER, stop)
    }
}

impl Keypad for Machine {
    /// The move on the LCD (the machine promotes to a queen).
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        lcd_move(self.display(), position)
    }
}

impl Panel for Machine {
    fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::press(self, key, seconds, stop)
    }

    fn display(&self) -> [u8; 4] {
        Machine::display(self)
    }
}

impl SensorBoard for Machine {
    /// A hand stays a second on each square, and waits a second before it lifts a piece (Ronco's
    /// interface waits half a second more around a castling).
    fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        if !occupied {
            Machine::run(self, HAND_PAUSE, stop)?;
        }
        Machine::set_square(self, square, occupied, seconds.max(HAND_PAUSE), stop)
    }

    /// The move on the LCD, its squares' LEDs lit on the board (Ronco's interface).
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let leds = self.leds();
        let m = lcd_move(self.display(), position)?;
        let lit = |s: Square| leds.duty(usize::from(s.rank()), usize::from(s.file())) > LIT;
        (lit(m.from()?) || lit(target(position, m))).then_some(m)
    }

    fn before_move(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.clear_time(stop)
    }

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.tell_promotion(role, stop)
    }

    /// INFO, 1, then 0 to the next page, INFO to close (Ronco's interface).
    fn promotion_asked(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<Role>, Halt> {
        let question = Question {
            open: &[Key::Info, Key::A1],
            next: Key::White,
            close: Key::Info,
        };
        self.ask_promotion(&question, stop)
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles + (seconds.max(0.0) * CLOCK as f64) as u64;
        let mut slices = 0u32;
        loop {
            let now = self.cpu.cycles;
            if now >= end {
                return Ok(());
            }
            let deadline = end.min(now + SLICE);
            self.io.now = now;
            while self.cpu.cycles < deadline {
                self.cpu.step(&mut self.io);
                if self.cpu.is_idle() {
                    // IDL stops the timer: nothing happens until the slice's end.
                    self.cpu.cycles = self.cpu.cycles.max(deadline);
                }
            }
            slices = slices.wrapping_add(1);
            if slices.is_multiple_of(STOP_EVERY) && stop() {
                return Err(Halt::Stopped);
            }
        }
    }

    fn seconds(&self) -> f64 {
        self.cpu.cycles as f64 / CLOCK as f64
    }
}

impl Hands for Machine {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model.plays_on_board() {
            crate::machines::mephisto::brikett::play_on_board(self, position, m, stop)
        } else {
            self.type_move(position, m, stop)
        }
    }

    /// The machine plays the side to move: ENT on MM I, STA on the Mirage.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = if self.model.plays_on_board() {
            Key::Ent
        } else {
            Key::Info
        };
        self.press(key, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        if self.model.plays_on_board() {
            sensors::answer(self, position, longest, stop)
        } else {
            keypad::answer(self, position, longest, stop)
        }
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = String;

    /// `Level`: as typed after LEV (`3`; the Mirage's `b8 0005`).
    fn level(&self, text: &str) -> Option<String> {
        level_keys(self.model.levels(), text).map(|_| text.trim().to_ascii_lowercase())
    }

    fn first_level(&self) -> String {
        first_level(self.model.levels()).to_owned()
    }

    /// The machine switched on and set to `level` (Ronco's interfaces).
    fn begin(&mut self, level: String, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1.0, stop)?;
        self.set_level(&level, stop)?;
        self.run(0.5, stop)?;
        Ok(())
    }

    fn insert(&mut self, cartridge: &VerifiedSet) -> bool {
        self.io.module = Some(Arc::from(cartridge.bytes()));
        true
    }
}
