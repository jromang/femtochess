//! Hegener + Glaser's first Mephistos, Thomas Nitsche and Elmar Henne's programs on an RCA
//! CDP1802 in the housing nicknamed the Brikett: Mephisto (1980), Mephisto 1X, II and ESB II
//! (1981), Mephisto Junior (1982), Mephisto III (1983). The hardware follows MAME's driver
//! (`src/mame/hegenerglaser/brikett.cpp`, `mdisplay1.cpp`; BSD-3-Clause, copyright hap, thanks
//! to Berger):
//!
//! - a CDP1802 at 3.579545 MHz (Junior: 4.194304 MHz; III: 6.144 MHz), the program's ROM from
//!   `$0000` (6, 8, 12, 16 or 32 KB), RAM at `$F400` (1 KB), `$F000` (1X, II, ESB II: 1 KB
//!   more) or `$8000` (III: 4 KB);
//! - an interrupt every 65536 cycles of a 3.579545 MHz crystal (Junior: of its 4.194304 MHz
//!   one), 55 a second (the Junior: 64), held until the CPU takes it: the program's clock;
//! - sixteen keys in four lines, read at `$FFF0`–`$FFFF` (a low address bit selects a line);
//! - a 4-digit LCD fed through a 32-bit shift register at `$FB00`, its common driven by Q;
//! - EF4: the piece notation (German, as MAME has it); INP 1: the speaker;
//! - the ESB II's (1981) and III's ESB 6000 board on the external port: each OUT 2 byte steps a
//!   4017 counter, its first two steps latch the LEDs' files and ranks, the others select a
//!   file whose squares, on the selected ranks, EF1 reads (asserted when none holds a piece);
//! - the first ESB II's own board on the bus at `$BF00`, which play does not need.
//!
//! The Mephisto III plays on its ESB 6000 board, its move shown on the board's LEDs, as Sandro
//! Ronco's `mame-chessengine` interface plays it (BSD-3-Clause); the others play by their keys
//! (the ESB II's board switched off, as his interface does): a move typed, the machine's read on
//! the LCD.
//!
//! The ROMs are the user's own (`engines/retro/mephisto.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Bitboard, Rank, Square};

use crate::cpu::cosmac::{self, Cpu};
pub use crate::follow::Halt;
pub use crate::mephisto::Key;
use crate::r65c02::{Lamps, Leds};

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Mephisto,
    MephistoA,
    Mephisto1x,
    Junior,
    Mephisto2,
    Mephisto2a,
    Mephisto2b,
    Esb2,
    Esb2a,
    Esb2o,
    Mephisto3,
    Mephisto3a,
    Mephisto3b,
    Mephisto3c,
    Mephisto3d,
}

/// The program's levels: as Mephisto I (a letter and a digit, `a1` to `h8`), as Mephisto II (the
/// same, or `a8` to `d8` and a time), or as Mephisto III (a digit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Levels {
    First,
    Second,
    Third,
}

impl Model {
    pub const ALL: [Model; 15] = [
        Model::Mephisto,
        Model::MephistoA,
        Model::Mephisto1x,
        Model::Junior,
        Model::Mephisto2,
        Model::Mephisto2a,
        Model::Mephisto2b,
        Model::Esb2,
        Model::Esb2a,
        Model::Esb2o,
        Model::Mephisto3,
        Model::Mephisto3a,
        Model::Mephisto3b,
        Model::Mephisto3c,
        Model::Mephisto3d,
    ];

    /// The MAME set, the name on the card (`mephisto.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Mephisto => "mephisto",
            Model::MephistoA => "mephistoa",
            Model::Mephisto1x => "mephisto1x",
            Model::Junior => "mephistoj",
            Model::Mephisto2 => "mephisto2",
            Model::Mephisto2a => "mephisto2a",
            Model::Mephisto2b => "mephisto2b",
            Model::Esb2 => "mephistoe2",
            Model::Esb2a => "mephistoe2a",
            Model::Esb2o => "mephistoe2o",
            Model::Mephisto3 => "mephisto3",
            Model::Mephisto3a => "mephisto3a",
            Model::Mephisto3b => "mephisto3b",
            Model::Mephisto3c => "mephisto3c",
            Model::Mephisto3d => "mephisto3d",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Mephisto => "Nitsche-Henne I 1980",
            Model::MephistoA => "Nitsche-Henne I (2) 1980",
            Model::Mephisto1x => "Nitsche-Henne 1X 1981",
            Model::Junior => "Junior 1982",
            Model::Mephisto2 => "Nitsche-Henne II 1981",
            Model::Mephisto2a => "Nitsche-Henne II (2) 1981",
            Model::Mephisto2b => "Nitsche-Henne II (3) 1981",
            Model::Esb2 => "ESB II 1981",
            Model::Esb2a => "ESB II (2) 1981",
            Model::Esb2o => "ESB II (ESB II board) 1981",
            Model::Mephisto3 => "Nitsche-Henne III 1983",
            Model::Mephisto3a => "Nitsche-Henne III (2) 1983",
            Model::Mephisto3b => "Nitsche-Henne III (3) 1983",
            Model::Mephisto3c => "Nitsche-Henne III (4) 1983",
            Model::Mephisto3d => "Nitsche-Henne III (5) 1983",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The ROM's size: where the program's ROM ends.
    fn rom_end(self) -> u16 {
        match self {
            Model::Mephisto | Model::MephistoA => 0x1800,
            Model::Junior => 0x2000,
            Model::Mephisto1x | Model::Mephisto2 | Model::Mephisto2a | Model::Mephisto2b => 0x3000,
            Model::Esb2 | Model::Esb2a | Model::Esb2o => 0x4000,
            _ => 0x8000,
        }
    }

    fn is_third(self) -> bool {
        matches!(
            self,
            Model::Mephisto3
                | Model::Mephisto3a
                | Model::Mephisto3b
                | Model::Mephisto3c
                | Model::Mephisto3d
        )
    }

    /// The CPU clock, in Hz.
    pub fn clock(self) -> u64 {
        match self {
            Model::Junior => 4_194_304,
            _ if self.is_third() => 6_144_000,
            _ => 3_579_545,
        }
    }

    /// The crystal the interrupt divides, in Hz.
    fn interrupt_crystal(self) -> u64 {
        match self {
            Model::Junior => 4_194_304,
            _ => 3_579_545,
        }
    }

    pub(crate) fn levels(self) -> Levels {
        match self {
            Model::Mephisto | Model::MephistoA | Model::Mephisto1x | Model::Junior => Levels::First,
            _ if self.is_third() => Levels::Third,
            _ => Levels::Second,
        }
    }

    /// The machine plays on its board (the Mephisto III), else by its keys.
    pub fn plays_on_board(self) -> bool {
        self.is_third()
    }

    /// The 32 KB from `$0000`, from the set's ROM (`rom::load_set`): its files in order, the rest
    /// `0xFF`.
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x8000]> {
        crate::r65c02::image(&[(0, &set[..set.len().min(usize::from(self.rom_end()))])])
    }
}

/// The keys: (line, bit) in MAME's `IN.0` to `IN.3`. The first models' STA is INFO on the III,
/// LIST is POS, REV is MEM, SW is 9 (Black), WS is 0 (White).
fn line_bit(key: Key) -> (usize, u8) {
    match key {
        Key::Cl => (0, 0x01),
        Key::A1 => (0, 0x02),
        Key::Ent => (0, 0x04),
        Key::B2 => (0, 0x08),
        Key::Info => (1, 0x01),
        Key::C3 => (1, 0x02),
        Key::Lev => (1, 0x04),
        Key::D4 => (1, 0x08),
        Key::Pos => (2, 0x01),
        Key::E5 => (2, 0x02),
        Key::Black => (2, 0x04),
        Key::F6 => (2, 0x08),
        Key::White => (3, 0x01),
        Key::G7 => (3, 0x02),
        Key::Mem => (3, 0x04),
        Key::H8 => (3, 0x08),
    }
}

/// MAME's first Mephisto display module (`mdisplay1.cpp`): four 7-segment LCD digits fed a byte
/// at a time through a 32-bit shift register, every segment inverted while the common is high
/// (the program drives the common with Q, as an LCD wants). What it shows is what it held for a
/// while: the program refreshes it from its interrupt, four bytes and the common at a time, and
/// the states in between are not seen.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Lcd {
    data: u32,
    common: bool,
    /// When the shift register or the common last changed.
    changed: u64,
    /// The segments last held for [`Lcd::STEADY`] clocks.
    shown: u32,
}

impl Lcd {
    /// Clocks a state must last to be seen: longer than a run's slice, which a refresh fits in.
    const STEADY: u64 = 4 * SLICE;

    /// The segments lit now.
    #[inline]
    fn lit(&self) -> u32 {
        if self.common { !self.data } else { self.data }
    }

    /// The state about to change at `now`: kept as what the LCD shows if it lasted.
    #[inline]
    fn changing(&mut self, now: u64) {
        if now.saturating_sub(self.changed) >= Lcd::STEADY {
            self.shown = self.lit();
        }
        self.changed = now;
    }

    /// A byte shifted in at `now`: the last one written is the leftmost digit.
    #[inline]
    pub(crate) fn write(&mut self, now: u64, value: u8) {
        self.changing(now);
        self.data = (self.data >> 8) | (u32::from(value) << 24);
    }

    #[inline]
    pub(crate) fn set_common(&mut self, now: u64, on: bool) {
        if on != self.common {
            self.changing(now);
            self.common = on;
        }
    }

    /// The four digits shown at `now`, left to right, as 7-segment patterns (bit 0 segment a …
    /// bit 6 g, bit 7 the dot).
    pub(crate) fn digits(&self, now: u64) -> [u8; 4] {
        let data = if now.saturating_sub(self.changed) >= Lcd::STEADY {
            self.lit()
        } else {
            self.shown
        };
        [3, 2, 1, 0].map(|i| (data >> (i * 8)) as u8)
    }
}

/// The ESB 6000 board on the external port.
#[derive(Clone, Debug)]
struct Esb6000 {
    /// The 4017's count, 0 to 9.
    select: u8,
    /// The LEDs' files (a high bit each) and ranks (a low bit each).
    led_files: u8,
    led_ranks: u8,
    /// The squares holding a piece, and by file (a bit per rank).
    occupied: Bitboard,
    by_file: [u8; 8],
    lamps: Lamps,
}

impl Esb6000 {
    fn new() -> Esb6000 {
        let mut esb = Esb6000 {
            select: 0,
            led_files: 0,
            led_ranks: 0xff,
            occupied: Bitboard::EMPTY,
            by_file: [0; 8],
            lamps: Lamps::default(),
        };
        esb.set_occupied(
            Bitboard::from_rank(Rank::First)
                | Bitboard::from_rank(Rank::Second)
                | Bitboard::from_rank(Rank::Seventh)
                | Bitboard::from_rank(Rank::Eighth),
        );
        esb
    }

    fn set_occupied(&mut self, occupied: Bitboard) {
        self.occupied = occupied;
        for square in Square::ALL {
            let (file, rank) = (usize::from(square.file()), u32::from(square.rank()));
            if occupied.contains(square) {
                self.by_file[file] |= 1 << rank;
            } else {
                self.by_file[file] &= !(1 << rank);
            }
        }
    }

    /// A byte from the CDP1852: one step of the 4017 (all ones resets it).
    #[inline]
    fn write(&mut self, now: u64, value: u8) {
        self.select = if value == 0xff || self.select >= 9 {
            0
        } else {
            self.select + 1
        };
        match self.select {
            1 => self.led_files = value,
            2 => self.led_ranks = value,
            _ => {}
        }
        self.lamps
            .drive(now, u16::from(!self.led_ranks), self.led_files);
    }

    /// EF1: none of the selected file's squares on the selected ranks holds a piece.
    #[inline]
    fn empty(&self) -> bool {
        if self.select < 2 {
            return true;
        }
        let file = usize::from(self.select - 2) & 7;
        self.by_file[file] & !self.led_ranks == 0
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    rom: Arc<[u8; 0x8000]>,
    rom_end: u16,
    /// `$F000`–`$F7FF` (`$F000`–`$F3FF` mapped on the 1X, II and ESB II only).
    high: [u8; 0x800],
    low_high_ram: bool,
    /// The III's `$8000`–`$8FFF`.
    ram: [u8; 0x1000],
    third: bool,
    /// Keys held down, by line (a high bit each).
    keys: [u8; 4],
    lcd: Lcd,
    /// The III's ESB 6000 board on the external port (the ESB II's is switched off).
    esb: Option<Esb6000>,
    /// The cycle count the current slice started at.
    now: u64,
}

impl Io {
    /// The keys of the lines a low address bit selects.
    #[inline]
    fn keypad(&self, address: u16) -> u8 {
        let mut data = 0;
        for line in 0..4 {
            if address & (1 << line) == 0 {
                data |= self.keys[line];
            }
        }
        data
    }
}

impl cosmac::Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        if address < self.rom_end {
            return self.rom[usize::from(address & 0x7fff)];
        }
        match address {
            0x8000..=0x8fff if self.third => self.ram[usize::from(address & 0x0fff)],
            0xf000..=0xf3ff if self.low_high_ram => self.high[usize::from(address & 0x07ff)],
            0xf400..=0xf7ff => self.high[usize::from(address & 0x07ff)],
            0xfff0..=0xffff => self.keypad(address),
            _ => 0,
        }
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        match address {
            0x8000..=0x8fff if self.third => self.ram[usize::from(address & 0x0fff)] = value,
            0xf000..=0xf3ff if self.low_high_ram => {
                self.high[usize::from(address & 0x07ff)] = value;
            }
            0xf400..=0xf7ff => self.high[usize::from(address & 0x07ff)] = value,
            0xfb00..=0xfbff => self.lcd.write(self.now, value),
            _ => {}
        }
    }

    /// INP 1 sounds the speaker and reads 0xFF.
    #[inline]
    fn input(&mut self, port: u8) -> u8 {
        if port == 1 { 0xff } else { 0 }
    }

    /// OUT 2: the CDP1852 passes the byte to the external port.
    #[inline]
    fn output(&mut self, port: u8, value: u8) {
        if port == 2
            && let Some(esb) = &mut self.esb
        {
            esb.write(self.now, value);
        }
    }

    /// EF1: the ESB 6000 board; EF4: the piece notation (German).
    #[inline]
    fn ef(&mut self, line: u8) -> bool {
        match (line, &self.esb) {
            (1, Some(esb)) => esb.empty(),
            _ => false,
        }
    }

    #[inline]
    fn q(&mut self, on: bool) {
        self.lcd.set_common(self.now, on);
    }
}

/// The longest run of the CPU between two looks at the time, in clocks: the LEDs' resolution.
pub(crate) const SLICE: u64 = 2048;
/// Slices between two looks at the stop flag.
const STOP_EVERY: u32 = 256;

/// A Brikett Mephisto, its time counted in its CPU's clocks.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Cpu,
    io: Io,
    clock: u64,
    /// The next interrupt, and the period in whole clocks and the fraction left over (in
    /// 1/`crystal` clocks).
    next_interrupt: u64,
    period: u64,
    fraction: u64,
    crystal: u64,
    carried: u64,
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
    /// The machine switched on, its pieces on their starting squares, from its set's ROM
    /// (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let io = Io {
            rom: model.image(set),
            rom_end: model.rom_end(),
            high: [0; 0x800],
            low_high_ram: matches!(model.rom_end(), 0x3000 | 0x4000),
            ram: [0; 0x1000],
            third: model.is_third(),
            keys: [0; 4],
            lcd: Lcd::default(),
            esb: model.is_third().then(Esb6000::new),
            now: 0,
        };
        let clock = model.clock();
        let crystal = model.interrupt_crystal();
        let cycles = 0x10000 * clock;
        let period = cycles / crystal;
        Machine {
            model,
            cpu: Cpu::new(cosmac::Model::Cdp1802),
            io,
            clock,
            next_interrupt: period,
            period,
            fraction: cycles % crystal,
            crystal,
            carried: 0,
            looked: 0,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cpu.cycles as f64 / self.clock as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles + (seconds.max(0.0) * self.clock as f64) as u64;
        let mut slices = 0u32;
        loop {
            let now = self.cpu.cycles;
            if now >= end {
                return Ok(());
            }
            if now >= self.next_interrupt {
                self.cpu.hold_interrupt();
                self.next_interrupt += self.period;
                self.carried += self.fraction;
                if self.carried >= self.crystal {
                    self.carried -= self.crystal;
                    self.next_interrupt += 1;
                }
            }
            let deadline = end.min(self.next_interrupt).min(now + SLICE);
            self.io.now = now;
            while self.cpu.cycles < deadline {
                self.cpu.step(&mut self.io);
                if self.cpu.is_idle() {
                    // IDL waits for the interrupt: nothing happens until then.
                    self.cpu.cycles = self.cpu.cycles.max(deadline);
                }
            }
            slices = slices.wrapping_add(1);
            if slices.is_multiple_of(STOP_EVERY) && stop() {
                return Err(Halt::Stopped);
            }
        }
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (line, bit) = line_bit(key);
        self.io.keys[line & 3] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io.keys[line & 3] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// The RES key: the CPU reset, memory kept.
    pub fn reset(&mut self) {
        self.cpu.reset();
    }

    /// Lifts the piece on `square` (or puts one there) on the ESB 6000 board, then waits
    /// `seconds`.
    pub fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        if let Some(esb) = &mut self.io.esb {
            let mut squares = esb.occupied;
            squares.set(square, occupied);
            esb.set_occupied(squares);
        }
        self.run(seconds, stop)
    }

    /// The board's LEDs since the last look: a row a rank, a column a file.
    pub fn leds(&mut self) -> Option<Leds> {
        let now = self.cpu.cycles;
        let since = std::mem::replace(&mut self.looked, now);
        self.io.esb.as_mut().map(|esb| esb.lamps.take(since, now))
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
            .map(|&d| crate::mephisto::segment_char(d & 0x7f))
            .collect()
    }

    /// The squares holding a piece, as the board sees them.
    pub fn occupied(&self) -> Bitboard {
        self.io
            .esb
            .as_ref()
            .map_or(Bitboard::EMPTY, |esb| esb.occupied)
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Role};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to, target};
use crate::keypad::{self, Keypad, square_shown};
use crate::sensors::{self, FINGER, SensorBoard};

/// How long a finger stays on a key while a move or a level is typed, as Ronco's interfaces
/// press them.
pub(crate) const TAP: f64 = 0.5;
/// A LED on for this share of a look is lit.
pub(crate) const LIT: f32 = 0.1;
/// How long a hand stays on a square of a Mephisto board, and waits before it lifts a piece.
pub(crate) const HAND_PAUSE: f64 = 1.0;

/// The key of a file or a rank (a or 1 to h or 8), 0 to 7.
pub(crate) fn coordinate_key(n: u32) -> Key {
    [
        Key::A1,
        Key::B2,
        Key::C3,
        Key::D4,
        Key::E5,
        Key::F6,
        Key::G7,
        Key::H8,
    ][(n & 7) as usize]
}

/// The keys that type a level: a letter or a digit each (0 White, 9 Black), a space ENT; `None`
/// if the level is not one of `levels`.
pub(crate) fn level_keys(levels: Levels, level: &str) -> Option<Vec<Key>> {
    let level = level.trim().to_ascii_lowercase();
    let chars: Vec<char> = level.chars().filter(|&c| c != ':').collect();
    let key = |c: char| match c {
        'a'..='h' => Some(coordinate_key(u32::from(c) - u32::from('a'))),
        '1'..='8' => Some(coordinate_key(u32::from(c) - u32::from('1'))),
        '0' => Some(Key::White),
        '9' => Some(Key::Black),
        ' ' => Some(Key::Ent),
        _ => None,
    };
    let valid = match levels {
        Levels::Third => chars.len() == 1 && chars[0].is_ascii_digit(),
        Levels::First => {
            chars.len() == 2 && matches!(chars[0], 'a'..='h') && matches!(chars[1], '1'..='8')
        }
        Levels::Second => {
            chars.len() >= 2
                && matches!(chars[0], 'a'..='h')
                && matches!(chars[1], '1'..='8')
                && (chars.len() == 2
                    || (chars[1] == '8'
                        && chars[2] == ' '
                        && chars.len() > 3
                        && chars[3..].iter().all(char::is_ascii_digit)))
        }
    };
    if !valid {
        return None;
    }
    chars.into_iter().map(key).collect()
}

/// The quickest level of Randy's table.
pub(crate) fn first_level(levels: Levels) -> &'static str {
    match levels {
        Levels::First => "a1",
        Levels::Second => "b8 0005",
        Levels::Third => "1",
    }
}

impl Machine {
    /// Sets `level` as Ronco's interfaces do: LEV, the level's keys, ENT. The first models take
    /// a letter and a digit (`a1` to `h8`), the second (II, ESB II) also a time a move (`b8
    /// 0005`: 5 seconds), the III a digit.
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

    /// Types `m`, the other side's move in `position`: its squares (a castling the king's),
    /// then STA. The machine makes a promotion a queen: another piece cannot be told, and the
    /// machine cannot follow the game.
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
            return Err(Halt::Stopped);
        }
        let to = target(position, m);
        for square in [from, to] {
            self.press(coordinate_key(u32::from(square.file())), TAP, stop)?;
            self.press(coordinate_key(u32::from(square.rank())), TAP, stop)?;
        }
        self.press(Key::Info, FINGER, stop)
    }

    fn lcd_move(&self, position: &Chess) -> Option<Move> {
        lcd_move(self.display(), position)
    }
}

/// The move an LCD shows (`digits` left to right): its from square's letter and digit, then its
/// to square's.
pub(crate) fn lcd_move(digits: [u8; 4], position: &Chess) -> Option<Move> {
    let from = square_shown(digits[0], digits[1])?;
    let to = square_shown(digits[2], digits[3])?;
    move_from_to(position, from, to, None)
}

/// Plays `m`, the other side's move in `position`, on a Mephisto board (the III's, MM I's): the
/// pieces moved as [`sensors::play`] moves them; a promotion's piece told once the machine asks
/// for it (`Pr` on the LCD, a second or two after the pawn is put down), then ENT.
pub(crate) fn play_on_board<M: SensorBoard>(
    machine: &mut M,
    position: &Chess,
    m: Move,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    let Move::Normal {
        role,
        from,
        capture,
        to,
        promotion: Some(piece),
    } = m
    else {
        return sensors::play(machine, position, m, stop);
    };
    let pawn = Move::Normal {
        role,
        from,
        capture,
        to,
        promotion: None,
    };
    sensors::play(machine, position, pawn, stop)?;
    for _ in 0..20 {
        let d = machine.display();
        if d[0] & 0x7f == 0x73 && d[1] & 0x7f == 0x50 {
            break;
        }
        machine.run(keypad::LOOK, stop)?;
    }
    let key = machine.promotion_key(piece);
    machine.press(key, TAP, stop)?;
    machine.press(Key::Ent, TAP, stop)
}

impl Keypad for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The move on the LCD (the machine promotes to a queen).
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        self.lcd_move(position)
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

    /// A hand stays a second on each square, and waits a second before it lifts a piece: the III
    /// takes a piece put down for a move only after a while, and misses a castling's rook lifted
    /// sooner (Ronco's interface waits as long).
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

    fn display_text(&self) -> String {
        Machine::display_text(self)
    }

    fn display(&self) -> [u8; 4] {
        Machine::display(self)
    }

    /// The piece keys: F (queen), E (rook), D (bishop), C (knight).
    fn promotion_key(&self, role: Role) -> Key {
        match role {
            Role::Rook => Key::E5,
            Role::Bishop => Key::D4,
            Role::Knight => Key::C3,
            _ => Key::F6,
        }
    }

    /// INFO, 1, then 0 to the next page, INFO to close (Ronco's interface).
    fn promotion_pages(&self) -> Option<(&'static [Key], Key, Key)> {
        Some((&[Key::Info, Key::A1], Key::White, Key::Info))
    }

    /// The move on the LCD, its squares' LEDs flashing on the board.
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let leds = self.leds()?;
        let m = self.lcd_move(position)?;
        let lit = |s: Square| leds.duty(usize::from(s.rank()), usize::from(s.file())) > LIT;
        (lit(m.from()?) || lit(target(position, m))).then_some(m)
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
        if self.model.plays_on_board() {
            play_on_board(self, position, m, stop)
        } else {
            self.type_move(position, m, stop)
        }
    }

    /// The machine plays the side to move: ENT on the III, STA on the others.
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
    ) -> Option<Shown> {
        if self.model.plays_on_board() {
            sensors::answer(self, position, longest, stop)
        } else {
            keypad::answer(self, position, longest, stop)
        }
    }
}

/// The machine switched on, its game cleared (CL) and set to `level` (Ronco's interfaces).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    m.press(Key::Cl, TAP, stop)?;
    m.set_level(level, stop)?;
    m.run(0.5, stop)?;
    Ok(m)
}

/// A Brikett Mephisto playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Brikett {
    model: Model,
    fresh: Machine,
    level: String,
    follower: Follower<Machine>,
}

impl Brikett {
    /// The machine from its set's ROM (`rom::load_set`), at `level` (its quickest if `level` is
    /// not one of its own): `a1` to `h8` for Mephisto I, 1X and Junior; those or `a8` to `d8`
    /// and a time (`b8 0005`) for II and ESB II; `0` to `9` for III.
    pub fn new(model: Model, set: &[u8], level: &str) -> Brikett {
        let level = if level_keys(model.levels(), level).is_some() {
            level.trim().to_ascii_lowercase()
        } else {
            first_level(model.levels()).to_string()
        };
        Brikett {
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

impl Engine for Brikett {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: as typed after LEV (`a1`, `b8 0005`, `3`).
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") || level_keys(self.model.levels(), value).is_none() {
            return;
        }
        let level = value.trim().to_ascii_lowercase();
        if level != self.level {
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
