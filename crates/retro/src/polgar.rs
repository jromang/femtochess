//! Hegener + Glaser's Mephisto machines with the two-line LCD, Ed Schröder's programs: Polgar
//! (1989–90, also at 10 MHz), Academy (1989, and the Polgar program on its board, the T+T
//! prototype), Milano (1991) and Nigel Short (1993). The hardware follows MAME's drivers
//! (`src/mame/hegenerglaser/polgar.cpp`, `academy.cpp`, `milano.cpp`, `mboard.cpp`,
//! `mdisplay2.cpp`; BSD-3-Clause, copyright Sandro Ronco, hap, thanks to Berger):
//!
//! - a 65C02 at 4.9152 MHz (10 MHz models: 9.8304 MHz, 20 MHz: 19.6608 MHz), 8 KB of RAM, the program's ROM up to
//!   `$FFFF`; an NMI every 0x2000 cycles (600, 1200 or 2400 times a second);
//! - the HD44780 two-line LCD, written through a latch and a strobe (Polgar, Milano) or directly
//!   (Academy);
//! - Polgar and Academy: the modular magnet board, its ranks selected with a low bit, a low bit
//!   per occupied square, an LED on each square lit through the same selection;
//! - Milano: a pressure board, ranks selected with a high bit, a high bit per pressed square,
//!   eight LEDs beside the board and eight below it;
//! - eight keys (Pawn to King, ENT, CL), read one at a time (Academy: all at once, the board's
//!   read switched off).
//!
//! The ROMs are the user's own (`engines/retro/polgar.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory};
use shakmaty::{Bitboard, File, Rank, Square};

use crate::cmos65::{Chip, Core, blank_image, put};
pub use crate::follow::Halt;
use crate::hd44780::Hd44780;

/// Cycles between two NMIs, on every model.
const TICK: u64 = 0x2000;

/// The machines of this family, by their ROM set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// Polgar v1.50.
    Polgar,
    /// Polgar v1.10.
    PolgarA,
    /// Polgar 10 MHz v10.0.
    Polgar10,
    /// Polgar 10 MHz v10.1.
    Polgar101,
    /// Academy (English, 04-10-88).
    Academy,
    /// Academy (German, 06-03-89).
    AcademyG,
    /// Academy (German, 04-10-88).
    AcademyGa,
    /// Academy (German, 27-08-88).
    AcademyGb,
    /// Academy (Dutch, 04-10-88).
    AcademyD,
    /// The Polgar program on the Academy's board (Dutch prototype).
    AcademyTt,
    /// Milano v1.02.
    Milano,
    /// Milano v1.01.
    MilanoA,
    /// Nigel Short: Milano 2.00.
    NigelShort,
    // CB-Emu accelerated versions.
    Milano10,
    MilanoA10,
    NigelShort10,
    NigelShort20,
}

/// The boards the machines are built on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Board {
    Polgar,
    Academy,
    Milano,
}

impl Model {
    pub const ALL: [Model; 17] = [
        Model::Polgar,
        Model::PolgarA,
        Model::Polgar10,
        Model::Polgar101,
        Model::Academy,
        Model::AcademyG,
        Model::AcademyGa,
        Model::AcademyGb,
        Model::AcademyD,
        Model::AcademyTt,
        Model::Milano,
        Model::MilanoA,
        Model::NigelShort,
        Model::Milano10,
        Model::MilanoA10,
        Model::NigelShort10,
        Model::NigelShort20,
    ];

    /// The ROM set, the name on the card (`polgar.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Polgar => "polgar",
            Model::PolgarA => "polgara",
            Model::Polgar10 => "polgar10",
            Model::Polgar101 => "polgar101",
            Model::Academy => "academy",
            Model::AcademyG => "academyg",
            Model::AcademyGa => "academyga",
            Model::AcademyGb => "academygb",
            Model::AcademyD => "academyd",
            Model::AcademyTt => "academytt",
            Model::Milano => "milano",
            Model::MilanoA => "milanoa",
            Model::NigelShort => "nshort",
            Model::Milano10 => "milano10",
            Model::MilanoA10 => "milanoa10",
            Model::NigelShort10 => "nshort10",
            Model::NigelShort20 => "nshort20",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Polgar => "Polgar 1990",
            Model::PolgarA => "Polgar v1.10 1989",
            Model::Polgar10 => "Polgar 10 MHz 1990",
            Model::Polgar101 => "Polgar 10 MHz v10.1 1990",
            Model::Academy => "Academy 1989",
            Model::AcademyG => "Academy (German) 1989",
            Model::AcademyGa => "Academy (German, 1988) 1989",
            Model::AcademyGb => "Academy (German, first) 1989",
            Model::AcademyD => "Academy (Dutch) 1989",
            Model::AcademyTt => "Academy T+T 1989",
            Model::Milano => "Milano 1991",
            Model::MilanoA => "Milano v1.01 1991",
            Model::NigelShort => "Nigel Short 1993",
            Model::Milano10 => "Milano v1.02 10 MHz 1991",
            Model::MilanoA10 => "Milano v1.01 10 MHz 1991",
            Model::NigelShort10 => "Nigel Short 10 MHz 1993",
            Model::NigelShort20 => "Nigel Short 20 MHz 1993",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    fn board(self) -> Board {
        match self {
            Model::Polgar | Model::PolgarA | Model::Polgar10 | Model::Polgar101 => Board::Polgar,
            Model::Milano
            | Model::MilanoA
            | Model::NigelShort
            | Model::Milano10
            | Model::MilanoA10
            | Model::NigelShort10
            | Model::NigelShort20 => Board::Milano,
            _ => Board::Academy,
        }
    }

    fn chip(self) -> Chip {
        match self {
            Model::Polgar10 | Model::Polgar101 => Chip::W65c02,
            _ if self.board() == Board::Academy => Chip::W65c02,
            _ => Chip::R65c02,
        }
    }

    /// The CPU clock.
    pub fn clock(self) -> u64 {
        match self {
            Model::Polgar10
            | Model::Polgar101
            | Model::Milano10
            | Model::MilanoA10
            | Model::NigelShort10 => 9_830_400,
            Model::NigelShort20 => 19_660_800,
            _ => 4_915_200,
        }
    }

    /// The 64 KB the CPU's addresses read, from the set's ROMs in order (`rom::load_set`): the
    /// 64 KB ROM, or the Academy's two 32 KB ones (the T+T's first with its halves swapped).
    pub fn image(self, set: &[u8]) -> Box<[u8; 0x10000]> {
        let mut image = blank_image(0xff);
        if self == Model::AcademyTt && set.len() >= 0x10000 {
            put(&mut image, 0x4000, &set[..0x4000]);
            put(&mut image, 0x0000, &set[0x4000..0x8000]);
            put(&mut image, 0x8000, &set[0x8000..0x10000]);
        } else {
            put(&mut image, 0, set);
        }
        image
    }

    /// The board is a pressure board.
    fn buttons(self) -> bool {
        self.board() == Board::Milano
    }
}

/// The keys, as MAME's `KEY` port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// TRN (training), Pawn.
    Pawn,
    /// INFO, Knight.
    Knight,
    /// MEM, Bishop.
    Bishop,
    /// POS, Rook.
    Rook,
    /// LEV, Queen.
    Queen,
    /// FCT, King.
    King,
    Ent,
    Cl,
}

impl Key {
    fn bit(self) -> u8 {
        match self {
            Key::Pawn => 0x01,
            Key::Knight => 0x02,
            Key::Bishop => 0x04,
            Key::Rook => 0x08,
            Key::Queen => 0x10,
            Key::King => 0x20,
            Key::Ent => 0x40,
            Key::Cl => 0x80,
        }
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    board: Board,
    lcd: Hd44780,
    /// The display module's data latch and its last control byte (bit 1: the strobe, bit 0:
    /// data or instruction).
    lcd_data: u8,
    lcd_control: u8,
    /// The 74259 output latch (Academy: bit 1 switches the keys on, low).
    latch: u8,
    /// The board's rank selection, as written (magnet boards: a low bit selects; Milano: a
    /// high bit, inverted on the way).
    mux: u8,
    /// The LED byte (Milano: two bits, the rank and file rows).
    leds: u8,
    /// The occupied squares (magnet boards).
    occupied: Bitboard,
    /// The square pressed now (Milano).
    pressed: Option<Square>,
    keys: u8,
    /// LEDs seen lit since the last look: squares (magnet boards); Milano: files in the low
    /// byte, ranks in the high one.
    lit: u64,
    /// Milano's LEDs at each tick since the last look: how many ticks each was on (files, then
    /// ranks), and the ticks.
    samples: [u16; 16],
    sampled: u16,
}

pub(crate) mod risc;

impl Io {
    fn new(model: Model) -> Self {
        Self {
            board: model.board(),
            lcd: Hd44780::default(),
            lcd_data: 0,
            lcd_control: 0,
            latch: 0,
            mux: if model.buttons() { 0 } else { 0xff },
            leds: 0,
            occupied: Bitboard::from_rank(Rank::First)
                | Bitboard::from_rank(Rank::Second)
                | Bitboard::from_rank(Rank::Seventh)
                | Bitboard::from_rank(Rank::Eighth),
            pressed: None,
            keys: 0,
            lit: 0,
            samples: [0; 16],
            sampled: 0,
        }
    }

    /// The magnet board's sensors for the selected ranks: a low bit per occupied square.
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

    /// Milano's board: a high bit per pressed square of the selected ranks.
    #[inline]
    fn pressed_squares(&self) -> u8 {
        match self.pressed {
            Some(square) if self.mux & (1 << u32::from(square.rank())) != 0 => {
                1 << u32::from(square.file())
            }
            _ => 0,
        }
    }

    #[inline]
    fn key(&self, address: u16) -> u8 {
        if self.keys & (1 << (address & 7)) != 0 {
            0x7f
        } else {
            0xff
        }
    }

    /// The LEDs lit now.
    #[inline]
    fn note_leds(&mut self) {
        if self.board == Board::Milano {
            for row in 0..2 {
                if self.leds & (1 << row) != 0 {
                    self.lit |= u64::from(self.mux) << (8 * row);
                }
            }
            return;
        }
        let selected = !self.mux;
        for rank in 0..8 {
            if selected & (1 << rank) != 0 {
                self.lit |= u64::from(self.leds) << (8 * rank);
            }
        }
    }

    /// Counts the LEDs on now (Milano), once a tick.
    fn sample(&mut self) {
        self.sampled = self.sampled.saturating_add(1);
        for row in 0..2 {
            if self.leds & (1 << row) != 0 {
                for i in 0..8 {
                    if self.mux & (1 << i) != 0 {
                        self.samples[row * 8 + i] = self.samples[row * 8 + i].saturating_add(1);
                    }
                }
            }
        }
    }

    /// The display module's control byte: data or an instruction to the LCD on the strobe's
    /// rising edge.
    #[inline]
    fn display_control(&mut self, value: u8) {
        if value & 2 != 0 && self.lcd_control & 2 == 0 {
            self.lcd.write(value & 1 != 0, self.lcd_data);
        }
        self.lcd_control = value;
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
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        match self.board {
            Board::Polgar => match address {
                0x0000..=0x1fff => mem.ram[usize::from(address & 0x1fff)],
                0x4000..=0xffff => mem.rom[usize::from(address)],
                0x2c00..=0x2c07 => self.key(address),
                0x3000 => self.sensors(),
                _ => 0xff,
            },
            Board::Academy => match address {
                0x0000..=0x1fff => mem.ram[usize::from(address & 0x1fff)],
                0x4000..=0xffff => mem.rom[usize::from(address)],
                0x2400 => {
                    let keys = if self.latch & 2 != 0 { 0 } else { self.keys };
                    !self.sensors() | keys
                }
                0x3800..=0x3801 => self.lcd.read(address & 1 != 0),
                _ => 0xff,
            },
            Board::Milano => match address {
                0x0000..=0x1fbf => mem.ram[usize::from(address & 0x1fff)],
                0x2000..=0xffff => mem.rom[usize::from(address)],
                0x1fd8..=0x1fdf => self.key(address),
                0x1fe0 => self.pressed_squares(),
                _ => 0,
            },
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        match self.board {
            Board::Polgar => match address {
                0x0000..=0x1fff => mem.ram[usize::from(address & 0x1fff)] = value,
                0x2000 => self.lcd_data = value,
                0x2004 => self.display_control(value),
                0x2400 => {
                    self.leds = value;
                    self.note_leds();
                }
                0x2800 => {
                    self.mux = value;
                    self.note_leds();
                }
                0x3400..=0x3407 => self.set_latch(address, value),
                _ => {}
            },
            Board::Academy => match address {
                0x0000..=0x1fff => mem.ram[usize::from(address & 0x1fff)] = value,
                0x2800 => {
                    self.mux = value;
                    self.note_leds();
                }
                0x2c00 => {
                    self.leds = value;
                    self.note_leds();
                }
                0x3000..=0x3007 => self.set_latch(address, value),
                0x3800..=0x3801 => self.lcd.write(address & 1 != 0, value),
                _ => {}
            },
            Board::Milano => match address {
                0x0000..=0x1fbf => mem.ram[usize::from(address & 0x1fff)] = value,
                0x1fc0 => self.lcd_data = value,
                0x1fd0 => {
                    self.mux = !value;
                    self.note_leds();
                }
                0x1fe8..=0x1fef => self.set_latch(address, value),
                0x1ff0 => {
                    self.display_control(value & 0x0f);
                    self.leds = value >> 4;
                    self.note_leds();
                }
                _ => {}
            },
        }
    }
}

/// How long a pressed square reads pressed (MAME's sensor board delay, 150 ms), in cycles.
fn pressed_cycles(model: Model) -> u64 {
    model.clock() * 150 / 1000
}

/// A machine of this family, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Core<Io>,
    next_tick: u64,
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

impl Machine {
    /// The machine switched on for the first time (its memory blank), its pieces in the
    /// starting position, from its set's ROMs in order (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let rom: Arc<[u8]> = Arc::<[u8; 0x10000]>::from(model.image(set));
        // The flat bus uses the RAM length as the first I/O address.
        let ram = if model.buttons() { 0x1fc0 } else { 0x2000 };
        let mut mem = Memory::new(rom, ram);
        if model.board() == Board::Milano {
            // Its last page of RAM shares its page with the I/O.
            mem.map.ram(0x0000, 0x1eff, usize::from);
            mem.map.rom(0x2000, 0xffff, usize::from);
        } else {
            mem.map.ram(0x0000, 0x1fff, usize::from);
            mem.map.rom(0x4000, 0xffff, usize::from);
        }
        // The NMI a pulse: the tick's.
        mem.pins.nmi_pulse = true;
        let io = Io::new(model);
        Machine {
            model,
            cpu: Core::new(model.chip(), mem, io),
            next_tick: TICK,
            pressed_until: 0,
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
        loop {
            let now = self.cpu.cycles();
            if now >= self.next_tick {
                self.next_tick += TICK;
                let bus = self.cpu.bus();
                if bus.board == Board::Milano {
                    bus.sample();
                }
                self.cpu.mem().pins.set_nmi(true);
                if stop() {
                    return Err(Halt::Stopped);
                }
            }
            let mut deadline = end.min(self.next_tick);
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
            let running = if self.model.board() == Board::Milano {
                self.cpu.run_polgar::<0x2000>(deadline)
            } else {
                self.cpu.run_polgar::<0x4000>(deadline)
            };
            if !running {
                return Err(Halt::Crashed);
            }
        }
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.cpu.bus().keys |= key.bit();
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.cpu.bus().keys &= !key.bit();
        self.run(seconds / 3.0, stop)
    }

    /// Lifts the piece on `square` (or puts one there), then waits `seconds` (magnet boards).
    pub fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.cpu.bus().occupied.set(square, occupied);
        self.run(seconds, stop)
    }

    /// Presses a piece down on `square`, then waits for the rest of `seconds` (Milano).
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.cpu.bus().pressed = Some(square);
        self.pressed_until = self.cpu.cycles() + pressed_cycles(self.model);
        self.run(seconds, stop)
    }

    /// The board's LEDs seen lit since the last call (magnet boards).
    pub fn take_lit(&mut self) -> Bitboard {
        Bitboard(std::mem::take(&mut self.cpu.bus().lit))
    }

    /// Milano's LEDs since the last call, as the files below the board and the ranks beside it
    /// lit at a tick in eight or more (the two rows take turns).
    pub fn take_lines(&mut self) -> (Vec<File>, Vec<Rank>) {
        let bus = self.cpu.bus();
        let samples = std::mem::take(&mut bus.samples);
        let ticks = std::mem::take(&mut bus.sampled);
        let lit = |i: usize| ticks > 0 && samples[i] > ticks / 8;
        let files = (0..8u32)
            .filter(|&i| lit(i as usize))
            .map(File::new)
            .collect();
        let ranks = (0..8u32)
            .filter(|&i| lit(8 + i as usize))
            .map(Rank::new)
            .collect();
        (files, ranks)
    }

    /// A line of the LCD (0 or 1), its characters as the LCD's codes.
    pub fn lcd_line(&self, line: usize) -> [u8; 16] {
        self.cpu.bus_ref().lcd.line(line)
    }

    /// A line of the LCD as text, `?` for the characters that are not ASCII.
    pub fn lcd_text(&self, line: usize) -> String {
        self.cpu.bus_ref().lcd.text(line)
    }

    /// The occupied squares, as the sensors see them.
    pub fn occupied(&self) -> Bitboard {
        self.cpu.bus_ref().occupied
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};
use crate::mephisto::Key as ModularKey;
use crate::pressure::{self, PressureBoard};
use crate::sensors::{self, SensorBoard};

/// How long a finger stays on a key while a level is set (Ronco's interface).
const TYPING: f64 = 0.25;

/// A level, as the LEV menu shows it: its kind (the menu's page, 1 to 8: normal, tournament,
/// blitz, depth, mate, Elo tournament, Elo active, analysis) and its digits, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level {
    kind: u8,
    digits: Vec<u8>,
}

impl Level {
    /// A level as Sandro Ronco's interface writes it (English or German):
    /// `NORMAL 0:10`, `TOUR 40 IN 1:30`, `BLITZ 0:05 0:05`, `PLY-DEPTH 4`, `MATE IN 3`,
    /// `ELO-TOUR 2000`, `ELO-ACTIVE 1800`, `INFINITE`.
    pub fn parse(text: &str) -> Option<Level> {
        let text = text.trim().to_ascii_uppercase();
        let words: Vec<&str> = text.split([' ', '-']).filter(|w| !w.is_empty()).collect();
        let mut digits: Vec<u8> = text
            .bytes()
            .filter(u8::is_ascii_digit)
            .map(|b| b - b'0')
            .collect();
        let second = words.get(1).copied().unwrap_or("");
        let kind = match *words.first()? {
            "NORMAL" => 1,
            "TURN" | "TOUR" => 2,
            "BLITZ" => 3,
            "RECHENTIEFE" | "PLY" => 4,
            "MATT" | "MATE" => 5,
            "ELO" if second == "TURNIER" || second == "TOUR" => 6,
            "ELO" if second == "AKTIV" || second == "ACTIVE" => 7,
            "ANALYSE" | "INFINITE" | "UNBEGRENZT" | "UNENDLICH" => 8,
            _ => return None,
        };
        if kind == 4 && digits.len() == 1 {
            digits.insert(0, 0);
        }
        let wanted: usize = Level::fields(kind).iter().map(|f| f.1).sum();
        let ten_seconds = |i: usize| digits.get(i).is_some_and(|&d| d <= 5);
        let valid = match kind {
            1 => ten_seconds(1),
            2 => ten_seconds(3),
            3 => ten_seconds(1) && ten_seconds(4),
            5 => digits.first().is_some_and(|&d| (1..=8).contains(&d)),
            _ => true,
        };
        (digits.len() == wanted && valid).then_some(Level { kind, digits })
    }

    /// Where the kind's fields stand on the display's second line, and how many digits each
    /// has (a three-digit field is a time: a colon after its first digit).
    fn fields(kind: u8) -> &'static [(usize, usize)] {
        match kind {
            1 => &[(12, 3)],
            2 => &[(5, 2), (12, 3)],
            3 => &[(7, 3), (12, 3)],
            4 => &[(12, 2)],
            5 => &[(8, 1)],
            6 | 7 => &[(12, 4)],
            _ => &[],
        }
    }
}

impl Default for Level {
    /// `NORMAL 0:10`, the level the machines start at.
    fn default() -> Self {
        Level {
            kind: 1,
            digits: vec![0, 1, 0],
        }
    }
}

/// The kind of level the second line shows in the LEV menu (Ronco's interface), if it shows
/// one.
fn shown_kind(line: &[u8; 16]) -> Option<u8> {
    let start = line[..5].to_ascii_uppercase();
    let dash_or_space = matches!(start[3], b'-' | b' ');
    Some(match &start[..] {
        b" NORM" | b"NORMA" => 1,
        b"TURN " | b"TOUR " | b"TOER " => 2,
        b"BLITZ" => 3,
        b"RECHE" => 4,
        b"MATT " | b"MATE " => 5,
        [b'P', b'L', b'Y', _, b'D'] if dash_or_space => 4,
        [b'E', b'L', b'O', _, b'T'] if dash_or_space => 6,
        [b'E', b'L', b'O', _, b'A'] if dash_or_space => 7,
        [b'-', b'-', b' ', c, d] if c.is_ascii_uppercase() && d.is_ascii_uppercase() => 8,
        _ => return None,
    })
}

/// The piece of the machine's promotion the second line shows (one of the LCD's own
/// characters, as Ronco's interface reads it), if it shows one.
fn shown_promotion(line: &[u8; 16]) -> Option<Role> {
    line.iter().find_map(|&c| match c {
        0x04 | 0x0c => Some(Role::Queen),
        0x03 | 0x0b => Some(Role::Rook),
        0x02 | 0x0a => Some(Role::Bishop),
        0x01 | 0x09 => Some(Role::Knight),
        _ => None,
    })
}

impl Machine {
    /// Sets the level as Ronco's interface does: LEV, LEV again to the level's page, then each
    /// field: ENT, its digits stepped by TRN, INFO, MEM and POS (a key each), CL; CL at the
    /// end.
    pub fn set_level(&mut self, level: &Level, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Queen, 0.5, stop)?;
        self.run(0.5, stop)?;
        let Some(shown) = shown_kind(&self.lcd_line(1)) else {
            return self.press(Key::Cl, 0.5, stop);
        };
        for _ in 0..(level.kind + 8 - shown) % 8 {
            self.press(Key::Queen, TYPING, stop)?;
        }
        let keys = [Key::Pawn, Key::Knight, Key::Bishop, Key::Rook];
        let mut digits = level.digits.iter();
        for &(start, count) in Level::fields(level.kind) {
            self.press(Key::Ent, TYPING, stop)?;
            for (i, key) in keys.into_iter().enumerate().take(count) {
                let Some(&digit) = digits.next() else {
                    break;
                };
                // A time's colon after its first digit.
                let at = start + i + usize::from(count == 3 && i > 0);
                for _ in 0..10 {
                    if self.lcd_line(1)[at] == b'0' + digit {
                        break;
                    }
                    self.press(key, TYPING, stop)?;
                }
            }
            self.press(Key::Cl, TYPING, stop)?;
        }
        self.press(Key::Cl, 0.5, stop)
    }
}

impl SensorBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The modular machines' keys, as this keyboard has them: CL, ENT, the function keys and
    /// the pieces.
    fn press(
        &mut self,
        key: ModularKey,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let key = match key {
            ModularKey::Cl => Key::Cl,
            ModularKey::Ent => Key::Ent,
            ModularKey::Lev | ModularKey::E5 => Key::Queen,
            ModularKey::Pos | ModularKey::D4 => Key::Rook,
            ModularKey::Mem | ModularKey::C3 => Key::Bishop,
            ModularKey::Info | ModularKey::B2 => Key::Knight,
            ModularKey::A1 => Key::Pawn,
            ModularKey::F6 => Key::King,
            _ => return Machine::run(self, seconds, stop),
        };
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
        self.lcd_text(0)
    }

    fn display(&self) -> [u8; 4] {
        [0; 4]
    }

    /// The machine shows its promotion's piece on its display, unasked.
    fn promotion_pages(&self) -> Option<(&'static [ModularKey], ModularKey, ModularKey)> {
        None
    }

    fn promotion_key(&self, role: Role) -> ModularKey {
        match role {
            Role::Rook => ModularKey::D4,
            Role::Bishop => ModularKey::C3,
            Role::Knight => ModularKey::B2,
            _ => ModularKey::E5,
        }
    }

    /// Two LEDs lit: a piece of the side to move, and where it goes; a promotion's piece on the
    /// display.
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let lit = self.take_lit();
        let from = (lit & position.us()).single_square()?;
        let to = (lit & !Bitboard::from_square(from)).single_square()?;
        move_from_to(position, from, to, shown_promotion(&self.lcd_line(1)))
    }

    /// The piece's key alone (Ronco's interface).
    fn promotion_entered(&self) -> bool {
        false
    }

    /// A second, as Ronco's plugin waits once a move shows: right after it shows its move,
    /// the machine misses a capture made at once.
    fn settle(&self) -> f64 {
        1.0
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
        Machine::press(self, key, pressure::FINGER, stop)
    }

    /// One file and one rank lit: the square shown; a promotion's piece on the display.
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let (files, ranks) = self.take_lines();
        let square = match (files.as_slice(), ranks.as_slice()) {
            ([file], [rank]) => Some(Square::from_coords(*file, *rank)),
            _ => None,
        };
        (square, shown_promotion(&self.lcd_line(1)))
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
        if self.model.buttons() {
            pressure::play(self, position, m, stop)
        } else {
            sensors::play(self, position, m, stop)
        }
    }

    /// ENT.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::press(self, Key::Ent, 1.0, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        if self.model.buttons() {
            pressure::answer(self, position, longest, stop)
        } else {
            sensors::answer(self, position, longest, stop)
        }
    }
}

/// The machine switched on and set to `level`, at the starting position.
fn switched_on(fresh: &Machine, level: &Level, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(2.0, stop)?;
    m.set_level(level, stop)?;
    Ok(m)
}

/// A machine of this family playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Polgar {
    model: Model,
    fresh: Machine,
    level: Level,
    follower: Follower<Machine>,
}

impl Polgar {
    /// The machine from its set's ROMs in order (`rom::load_set`), at `level` as Ronco's
    /// interface writes it ([`Level::parse`]; `NORMAL 0:10` if it is not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> Polgar {
        Polgar {
            model,
            fresh: Machine::new(model, set),
            level: Level::parse(level).unwrap_or_default(),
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

impl Engine for Polgar {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: as Ronco's interface writes it (`NORMAL 0:05`, `BLITZ 0:05 0:05`…).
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn milano_clocks_and_lcd_boundary() {
        let mut rom = vec![0; 65536];
        rom[0xfffd] = 0x20;
        // LDA #$41, STA $1fbf, INC A, STA $1fc0, BRA self.
        rom[0x2000..0x200b].copy_from_slice(&[
            0xa9, 0x41, 0x8d, 0xbf, 0x1f, 0x1a, 0x8d, 0xc0, 0x1f, 0x80, 0xfe,
        ]);
        for (set, ticks) in [
            ("milano", 600),
            ("milanoa", 600),
            ("nshort", 600),
            ("milano10", 1200),
            ("milanoa10", 1200),
            ("nshort10", 1200),
            ("nshort20", 2400),
        ] {
            let model = Model::of_set(set).unwrap();
            assert!(model.buttons());
            assert_eq!(model.clock(), ticks * TICK);
            assert_eq!(pressed_cycles(model), model.clock() * 15 / 100);
            let mut board = Machine::new(model, &rom);
            board.run(0.0001, &|| false).unwrap();
            assert_eq!(board.cpu.mem().ram[0x1fbf], 0x41);
            assert_eq!(board.cpu.bus_ref().lcd_data, 0x42);
        }
    }
}
