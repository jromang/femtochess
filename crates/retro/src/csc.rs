//! Fidelity's Champion Sensory Chess Challenger (1981) and the machines on its hardware: the
//! Elite Champion Challenger (1981) and its Travemünde tournament version, Dan and Kathe
//! Spracklen's programs, and the Super "9" Sensory Chess Challenger (1983), the Elite A/S's
//! program on this board. The hardware follows MAME's driver (`src/mame/fidelity/csc.cpp`,
//! BSD-3-Clause, copyright Kevin Horton, Jonathan Gevaryahu, Sandro Ronco, hap; thanks to
//! Berger and yoyo_chessboard):
//!
//! - an NMOS 6502 at 1.95 MHz (the Elite Champion: 4 MHz, its tournament version 5 MHz), 3 or
//!   4 KB of RAM, the program's ROMs from `$2000` and `$A000`;
//! - an IRQ 600 times a second;
//! - two 6821 PIAs: the first selects, through a 7442, a file of the board, a column of LEDs
//!   and digits, or the keys (port A's top bits, CB2 and CA2), lights the LEDs (port B) and
//!   reads the selected file's first six ranks (port A) and its last two (CA1 and CB1, through
//!   their edges); the second drives the digits' segments and reads a row of six more keys;
//! - a pressure-sensory board with an LED on each square, four 7-segment digits.
//!
//! The ROMs are the user's own (`engines/retro/csc.zip`… on the card), never in this
//! repository.

use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory};
use shakmaty::{Bitboard, Square};

use crate::fidel::{self, Chip, Clocks, DIGITS, Glow, Lines, Machine6502, Recent, Squares, Wiring};
pub use crate::follow::Halt;

/// The machines of this hardware, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Champion,
    EliteChampion,
    /// The Elite Champion that won the 1981 world championship in Travemünde: 5 MHz, more ROM.
    EliteChampionTravemunde,
    Super9,
}

impl Model {
    pub const ALL: [Model; 4] = [
        Model::Champion,
        Model::EliteChampion,
        Model::EliteChampionTravemunde,
        Model::Super9,
    ];

    /// The MAME set, the name on the card (`csc.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Champion => "csc",
            Model::EliteChampion => "csce",
            Model::EliteChampionTravemunde => "cscet",
            Model::Super9 => "super9cc",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Champion => "Champion Sensory Challenger 1981",
            Model::EliteChampion => "Elite Champion Challenger 1981",
            Model::EliteChampionTravemunde => "Elite Champion Travemünde 1981",
            Model::Super9 => "Super 9 Sensory Challenger 1983",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The Elite Champion's board: more RAM, no mirrors.
    fn elite(self) -> bool {
        matches!(self, Model::EliteChampion | Model::EliteChampionTravemunde)
    }

    /// The CPU clock.
    pub fn clock(self) -> u32 {
        match self {
            Model::EliteChampion => 4_000_000,
            Model::EliteChampionTravemunde => 5_000_000,
            _ => 1_950_000,
        }
    }

    fn clocks(self) -> Clocks {
        Clocks {
            chip: Chip::Nmos,
            clock: self.clock(),
            irq_hz: 600,
            irq_ns: if self.elite() { 10_480 } else { 42_750 },
            divider: 1,
        }
    }

    /// The CPU's 64 KB from the set's ROMs in order (`rom::load_set`), its mirrors in place.
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        let mut image = fidel::blank();
        let mut at = 0;
        let mut next = |size: usize| {
            let part = set.get(at..at + size).unwrap_or(&[]);
            at += size;
            part
        };
        match self {
            Model::Champion => {
                fidel::put(&mut image, 0x2000, next(0x2000));
                // Its first half empty, the second at `$A000`.
                fidel::put(
                    &mut image,
                    0xa000,
                    next(0x2000).get(0x1000..).unwrap_or(&[]),
                );
                fidel::put(&mut image, 0xc000, next(0x4000));
                fidel::put(&mut image, 0xfe00, next(0x200));
            }
            Model::EliteChampion => {
                let orange = next(0x1000);
                fidel::put(&mut image, 0xa000, orange);
                fidel::put(&mut image, 0xb000, orange);
                fidel::put(&mut image, 0xc000, next(0x4000));
            }
            Model::EliteChampionTravemunde => {
                fidel::put(&mut image, 0x2000, next(0x2000));
                fidel::put(&mut image, 0xa000, next(0x6000));
            }
            Model::Super9 => {
                fidel::put(&mut image, 0x2000, next(0x2000));
                let b03 = next(0x800);
                fidel::put(&mut image, 0xa000, b03);
                fidel::put(&mut image, 0xa800, b03);
                fidel::put(&mut image, 0xc000, next(0x4000));
            }
        }
        if !self.elite() {
            // The board's mirrors: `$2000`–`$3FFF` at `$6000`, `$A000`–`$AFFF` at `$B000`.
            image.copy_within(0x2000..0x4000, 0x6000);
            image.copy_within(0xa000..0xb000, 0xb000);
        }
        image
    }

    /// The level it starts at.
    fn first_level(self) -> &'static str {
        if self == Model::Super9 { "a1" } else { "1" }
    }
}

/// The keys: the row of six (MAME's `IN.0` to `IN.5`) and the column of eight (`IN.8`), by
/// their labels on the Champion (the Super 9's in brackets).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Speaker,
    Rv,
    Tm,
    Lv,
    Dm,
    St,
    /// Pawn (RV).
    Pawn,
    /// Rook (DM, Knight).
    Rook,
    /// Knight (TB, Bishop).
    Knight,
    /// Bishop (LV, Rook).
    Bishop,
    /// Queen (PV).
    Queen,
    /// King (PB).
    King,
    Cl,
    Re,
}

impl Key {
    /// The key's bit: `IN.8` in the low byte, `IN.0`… above.
    fn bit(self) -> u32 {
        match self {
            Key::Pawn => 0x01,
            Key::Rook => 0x02,
            Key::Knight => 0x04,
            Key::Bishop => 0x08,
            Key::Queen => 0x10,
            Key::King => 0x20,
            Key::Cl => 0x40,
            Key::Re => 0x80,
            Key::Speaker => 0x100,
            Key::Rv => 0x200,
            Key::Tm => 0x400,
            Key::Lv => 0x800,
            Key::Dm => 0x1000,
            Key::St => 0x2000,
        }
    }
}

/// What a write or a read changed of a PIA's outputs.
const PORT_A: u8 = 1;
const PORT_B: u8 = 2;
const CA2: u8 = 4;
const CB2: u8 = 8;

/// A Motorola 6821 PIA, as the machine uses it (after MAME's `src/devices/machine/6821pia.cpp`,
/// BSD-3-Clause, copyright Aaron Giles, Nathan Woods).
#[derive(Clone, Debug, Default)]
struct Pia {
    out_a: u8,
    ddr_a: u8,
    ctl_a: u8,
    out_b: u8,
    ddr_b: u8,
    ctl_b: u8,
    irq_a1: bool,
    irq_a2: bool,
    irq_b1: bool,
    irq_b2: bool,
    ca1: bool,
    cb1: bool,
    ca2: bool,
    cb2: bool,
}

impl Pia {
    /// Port A's pins as driven, its inputs `input`.
    fn port_a(&self, input: u8) -> u8 {
        (self.out_a & self.ddr_a) | (input & !self.ddr_a)
    }

    fn port_b(&self) -> u8 {
        self.out_b & self.ddr_b
    }

    /// Reads register `reg`, port A's pins `in_a`, B's `in_b`; with what it changed.
    fn read(&mut self, reg: u16, in_a: u8, in_b: u8) -> (u8, u8) {
        let mut changed = 0;
        let value = match reg & 3 {
            0 if self.ctl_a & 4 != 0 => {
                self.irq_a1 = false;
                self.irq_a2 = false;
                // CA2 as a read strobe.
                if self.ctl_a & 0x30 == 0x20 {
                    if self.ca2 {
                        self.ca2 = false;
                        changed |= CA2;
                    }
                    if self.ctl_a & 8 != 0 {
                        self.ca2 = true;
                    }
                }
                self.port_a(in_a)
            }
            0 => self.ddr_a,
            1 => {
                self.ctl_a
                    | u8::from(self.irq_a1) << 7
                    | u8::from(self.irq_a2 && self.ctl_a & 0x20 == 0) << 6
            }
            2 if self.ctl_b & 4 != 0 => {
                if self.irq_b1 && self.ctl_b & 0x18 == 0 && !self.cb2 {
                    self.cb2 = true;
                    changed |= CB2;
                }
                self.irq_b1 = false;
                self.irq_b2 = false;
                (self.out_b & self.ddr_b) | (in_b & !self.ddr_b)
            }
            2 => self.ddr_b,
            _ => {
                self.ctl_b
                    | u8::from(self.irq_b1) << 7
                    | u8::from(self.irq_b2 && self.ctl_b & 0x20 == 0) << 6
            }
        };
        (value, changed)
    }

    /// Writes register `reg`; what it changed.
    fn write(&mut self, reg: u16, value: u8) -> u8 {
        match reg & 3 {
            0 if self.ctl_a & 4 != 0 => {
                self.out_a = value;
                PORT_A
            }
            0 => {
                self.ddr_a = value;
                PORT_A
            }
            1 => {
                let was_output = self.ctl_a & 0x20 != 0;
                self.ctl_a = value & 0x3f;
                if self.ctl_a & 0x20 != 0 {
                    let set = if self.ctl_a & 0x10 != 0 {
                        self.ctl_a & 8 != 0
                    } else {
                        true
                    };
                    if !was_output || self.ca2 != set {
                        self.ca2 = set;
                        return CA2;
                    }
                } else if was_output {
                    // An input now: pulled up.
                    self.ca2 = true;
                    return CA2;
                }
                0
            }
            2 if self.ctl_b & 4 != 0 => {
                self.out_b = value;
                // CB2 as a write strobe.
                if self.ctl_b & 0x10 == 0 {
                    self.cb2 = self.ctl_b & 8 != 0;
                    return PORT_B | CB2;
                }
                PORT_B
            }
            2 => {
                self.ddr_b = value;
                PORT_B
            }
            _ => {
                self.ctl_b = value & 0x3f;
                let set = if self.ctl_b & 0x10 != 0 {
                    self.ctl_b & 8 != 0
                } else {
                    true
                };
                if self.cb2 != set {
                    self.cb2 = set;
                    return CB2;
                }
                0
            }
        }
    }

    /// CA1's level: its active edge (CRA bit 1: rising, else falling) raises its flag.
    fn set_ca1(&mut self, state: bool) {
        if state != self.ca1 && state == (self.ctl_a & 2 != 0) {
            self.irq_a1 = true;
        }
        self.ca1 = state;
    }

    fn set_cb1(&mut self, state: bool) {
        if state != self.cb1 && state == (self.ctl_b & 2 != 0) {
            self.irq_b1 = true;
        }
        self.cb1 = state;
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    lines: Lines,
    elite: bool,
    /// PIA 0 (keys, board, LEDs) and PIA 1 (digits, speech).
    pia0: Pia,
    pia1: Pia,
    /// The 7442's input.
    mux: u8,
    led_data: u8,
    segments: u8,
}

impl Io {
    /// The selected file (rank 1 in bit 0) and keys, low when pressed: the row of six keys in
    /// bit 8.
    fn inputs(&self) -> u16 {
        let mux = usize::from(self.mux);
        let keys = self.lines.keys;
        let mut data = 0u16;
        if mux < 8 {
            data = u16::from(self.lines.board.file(mux));
        }
        if mux < 6 && keys >> (8 + mux) & 1 != 0 {
            data |= 0x100;
        }
        if mux == 8 {
            data |= (keys & 0xff) as u16;
        }
        !data
    }

    fn update_display(&mut self) {
        let rows = (1u16 << (self.mux & 0xf)) & 0x1ff;
        let columns = u16::from(self.led_data) << 8 | u16::from(self.segments);
        self.lines.drive(rows, columns);
    }

    /// Applies what PIA 0's outputs drive: the 7442 (port A's bits 6 and 7, CB2, CA2), the LEDs.
    fn pia0_changed(&mut self, changed: u8) {
        if changed == 0 {
            return;
        }
        let input = (self.inputs() & 0x3f) as u8 | 0xc0;
        let a = self.pia0.port_a(input);
        self.mux = (a >> 6 & 3) | u8::from(self.pia0.cb2) << 2 | u8::from(self.pia0.ca2) << 3;
        self.led_data = self.pia0.port_b();
        self.update_display();
    }

    /// The digits' segments from PIA 1's port A (`ABFGHCDE`, MAME's bitswap<8>(0,1,5,6,7,2,3,4)).
    fn pia1_changed(&mut self, changed: u8) {
        if changed & PORT_A == 0 {
            return;
        }
        let d = self.pia1.port_a(0xff);
        self.segments = (d & 1) << 7
            | (d >> 1 & 1) << 6
            | (d >> 5 & 1) << 5
            | (d >> 6 & 1) << 4
            | (d >> 7 & 1) << 3
            | (d >> 2 & 1) << 2
            | (d >> 3 & 1) << 1
            | (d >> 4 & 1);
        self.update_display();
    }

    /// CA1 and CB1 follow the selected file's last two ranks, before each access (MAME's
    /// `update_inputs`).
    fn update_inputs(&mut self) {
        let inputs = self.inputs();
        self.pia0.set_ca1(inputs >> 6 & 1 != 0);
        self.pia0.set_cb1(inputs >> 7 & 1 != 0);
    }

    fn read_pia0(&mut self, reg: u16) -> u8 {
        self.update_inputs();
        let in_a = (self.inputs() & 0x3f) as u8 | 0xc0;
        let (value, changed) = self.pia0.read(reg, in_a, 0);
        self.pia0_changed(changed);
        value
    }

    fn write_pia0(&mut self, reg: u16, value: u8) {
        self.update_inputs();
        let changed = self.pia0.write(reg, value);
        self.pia0_changed(changed);
    }

    /// PIA 1's port B: the printer, the speech chip idle, the row of six keys (bit 5), the
    /// language jumpers (English).
    fn pia1_port_b(&self) -> u8 {
        0xc4 | ((self.inputs() >> 3) & 0x20) as u8
    }

    fn read_pia1(&mut self, reg: u16) -> u8 {
        let in_b = self.pia1_port_b();
        let (value, changed) = self.pia1.read(reg, 0xff, in_b);
        self.pia1_changed(changed);
        value
    }

    fn write_pia1(&mut self, reg: u16, value: u8) {
        let changed = self.pia1.write(reg, value);
        self.pia1_changed(changed);
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.lines.now = mem.pins.now();
        if self.elite {
            return match address {
                0x0000..=0x0fff => mem.ram[usize::from(address & 0x0fff)],
                0x1000..=0x1003 => self.read_pia1(address),
                0x1800..=0x1803 => self.read_pia0(address),
                _ => mem.rom[usize::from(address)],
            };
        }
        if address >= 0x8000 {
            return mem.rom[usize::from(address)];
        }
        let a = address & 0x3fff;
        match a {
            0x0000..=0x07ff => mem.ram[usize::from(a & 0x07ff)],
            0x0800..=0x0fff => mem.ram[usize::from(0x800 | (a & 0x03ff))],
            0x1000..=0x17ff => self.read_pia1(a),
            0x1800..=0x1fff => self.read_pia0(a),
            _ => mem.rom[usize::from(address)],
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.lines.now = mem.pins.now();
        if self.elite {
            match address {
                0x0000..=0x0fff => mem.ram[usize::from(address & 0x0fff)] = value,
                0x1000..=0x1003 => self.write_pia1(address, value),
                0x1800..=0x1803 => self.write_pia0(address, value),
                _ => {}
            }
            return;
        }
        if address >= 0x8000 {
            return;
        }
        let a = address & 0x3fff;
        match a {
            0x0000..=0x07ff => mem.ram[usize::from(a & 0x07ff)] = value,
            0x0800..=0x0fff => mem.ram[usize::from(0x800 | (a & 0x03ff))] = value,
            0x1000..=0x17ff => self.write_pia1(a, value),
            0x1800..=0x1fff => self.write_pia0(a, value),
            _ => {}
        }
    }
}

impl Wiring for Io {
    #[inline]
    fn lines(&mut self) -> &mut Lines {
        &mut self.lines
    }

    fn lines_ref(&self) -> &Lines {
        &self.lines
    }
}

/// An LED or a segment lit this share of a look is lit: nine rows share the time.
const LIT: f32 = 0.02;

/// A machine of the Champion's hardware, its time counted in its clock's cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    m: Machine6502<Io>,
    /// What the last looks showed: the square a move goes to flashes.
    recent: Recent,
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
    /// The machine switched on, from its set's ROMs in order (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let mut mem = Memory::new(fidel::rom64(&model.image(set)), 0x1000);
        mem.map.rom(0x0000, 0xffff, usize::from);
        if model.elite() {
            mem.map.ram(0x0000, 0x0fff, usize::from);
            mem.map.io(0x1000, 0x10ff);
            mem.map.io(0x1800, 0x18ff);
        } else {
            // 14 address lines below $8000: 16 KB seen twice.
            for base in [0x0000, 0x4000] {
                mem.map
                    .ram(base, base + 0x07ff, |a| usize::from(a & 0x07ff));
                mem.map.ram(base + 0x0800, base + 0x0fff, |a| {
                    usize::from(0x800 | (a & 0x03ff))
                });
                mem.map.io(base + 0x1000, base + 0x1fff);
            }
        }
        let mut io = Io {
            lines: Lines {
                board: Squares::default(),
                ..Lines::default()
            },
            elite: model.elite(),
            pia0: Pia::default(),
            pia1: Pia::default(),
            mux: 0,
            led_data: 0,
            segments: 0,
        };
        // The PIAs' reset: port A's pull-ups and CA2 high drive the 7442.
        io.pia0.ca2 = true;
        io.pia1.ca2 = true;
        io.mux = 0x0b;
        Machine {
            model,
            m: Machine6502::new(model.clocks(), mem, io),
            recent: Recent::default(),
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The instructions its CPU ran since it was switched on.
    pub fn instructions(&self) -> u64 {
        self.m.instructions()
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.m.seconds()
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.m.run(seconds, stop)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.m.press_keys(key.bit(), seconds, stop)
    }

    /// Presses a square, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.m.press_square(square, seconds, stop)
    }

    /// The LEDs and digits since the last look.
    pub fn leds(&mut self) -> Glow {
        self.m.look()
    }

    /// The squares lit in a look: the LED of a square, its file's row and its rank's column.
    pub fn squares(glow: &Glow) -> Bitboard {
        let mut lit = Bitboard::EMPTY;
        for square in Square::ALL {
            let (f, r) = (usize::from(square.file()), usize::from(square.rank()));
            if glow.lit(f, 8 + r, LIT) {
                lit.add(square);
            }
        }
        lit
    }

    /// The squares lit in the last four looks, the one now among them.
    fn seen(&mut self) -> Bitboard {
        let glow = self.leds();
        let now = Machine::squares(&glow);
        self.recent.seen((now, 0)).0
    }

    /// The digit shown on `row` (0 the right one) now.
    fn digit(&mut self, row: usize, stop: &dyn Fn() -> bool) -> Result<u8, Halt> {
        self.leds();
        self.run(0.05, stop)?;
        Ok(self.leds().digit(row, LIT))
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Role};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, FINGER, PressureBoard};

/// How long a finger stays on a key while a level is set.
const TYPING: f64 = 0.6;

impl Machine {
    /// Sets the Champion's level as Ronco's interface does (BSD-3-Clause): LV until the
    /// display's right digit shows it (`1` to `8`, `G`, `H`); for `E` and `F`, the times after
    /// (`F 0:05 0:05`: TM, ST held until the display shows the time, for each side); TM to
    /// close. Whether the display showed the level.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        if self.model == Model::Super9 {
            return self.set_super9_level(level, stop);
        }
        const LEV: [u8; 12] = [
            0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x79, 0x71, 0x3d, 0x76,
        ];
        let level = level.trim().to_ascii_uppercase();
        let Some(index) = level.chars().next().and_then(|c| "12345678EFGH".find(c)) else {
            return Ok(false);
        };
        // E and F: LV until the level before, then once more.
        let timed = matches!(index, 8 | 9);
        let wanted = LEV[if timed { index - 1 } else { index }];
        let mut shown = false;
        for _ in 0..13 {
            self.press(Key::Lv, TYPING, stop)?;
            if self.digit(0, stop)? == wanted {
                shown = true;
                break;
            }
        }
        if timed {
            self.press(Key::Lv, TYPING, stop)?;
            let mut rest = level.get(2..).unwrap_or("").trim().to_string();
            for _ in 0..2 {
                if index == 8 {
                    // E: moves, then a time.
                    self.press(Key::Dm, TYPING, stop)?;
                    let moves: Vec<u8> = digits(rest.get(..2).unwrap_or(""));
                    if moves.iter().any(|&d| d != 0) && moves.len() == 2 {
                        shown &= self.hold_st_until(&[(1, moves[0]), (0, moves[1])], stop)?;
                    }
                    self.run(0.5, stop)?;
                    rest = rest.get(3..).unwrap_or("").to_string();
                }
                self.press(Key::Tm, TYPING, stop)?;
                let time: Vec<u8> = digits(rest.get(..4).unwrap_or(""));
                if time.iter().any(|&d| d != 0) && time.len() == 3 {
                    let wanted = [(2, time[0]), (1, time[1]), (0, time[2])];
                    shown &= self.hold_st_until(&wanted, stop)?;
                }
                self.run(0.5, stop)?;
                rest = rest.get(5..).unwrap_or("").to_string();
            }
            self.press(Key::Tm, TYPING, stop)?;
        }
        self.press(Key::Tm, TYPING, stop)?;
        Ok(shown)
    }

    /// Holds ST until the digits show `wanted` (row, digit), ten minutes at most; whether they
    /// did.
    fn hold_st_until(
        &mut self,
        wanted: &[(usize, u8)],
        stop: &dyn Fn() -> bool,
    ) -> Result<bool, Halt> {
        self.m.io().lines.keys |= Key::St.bit();
        let mut reached = false;
        for _ in 0..12_000 {
            self.leds();
            self.run(0.05, stop)?;
            let glow = self.leds();
            if wanted
                .iter()
                .all(|&(row, d)| glow.digit(row, LIT) == DIGITS[usize::from(d.min(9))])
            {
                reached = true;
                break;
            }
        }
        self.m.io().lines.keys &= !Key::St.bit();
        Ok(reached)
    }

    /// The Super 9's level, as Ronco's interface sets it: LV (its Rook key), the level's
    /// square (`a1`…), then its times digit by digit (`b2 0:05 0:05`), and CL. Whether the
    /// display showed each digit typed.
    fn set_super9_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        let Some(square) = level_square(level) else {
            return Ok(false);
        };
        let mut shown = true;
        self.press(Key::Bishop, 1.0, stop)?;
        self.press_square(square, 0.5, stop)?;
        let rest = level.trim().get(3..).unwrap_or("").trim().to_string();
        if !rest.is_empty() && rest.len() <= 2 {
            for (i, d) in digits(&format!("{rest:0>2}")).into_iter().enumerate() {
                shown &= self.super9_digit(i + 2, d, stop)?;
            }
        } else {
            let mut k = 1;
            for c in rest.chars() {
                match c {
                    ' ' | '/' => {
                        self.press_square(square, 0.5, stop)?;
                        k = if c == ' ' { 1 } else { 2 };
                    }
                    ':' => {}
                    _ => {
                        if let Some(d) = c.to_digit(10) {
                            shown &= self.super9_digit(k, d as u8, stop)?;
                            k += 1;
                        }
                    }
                }
            }
        }
        self.run(0.5, stop)?;
        self.press(Key::Cl, 1.0, stop)?;
        Ok(shown)
    }

    /// A digit of the Super 9's time: TM, RV or Speaker (for the first, second, third) until
    /// it shows `d`. Whether it does.
    fn super9_digit(&mut self, n: usize, d: u8, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        let (row, key) = match n {
            1 => (2, Key::Tm),
            2 => (1, Key::Rv),
            _ => (0, Key::Speaker),
        };
        let wanted = DIGITS[usize::from(d.min(9))];
        for _ in 0..12 {
            if self.digit(row, stop)? == wanted {
                return Ok(true);
            }
            self.press(key, 0.5, stop)?;
        }
        Ok(false)
    }

    /// Starts the game as Ronco's interfaces do: CL after the Champion's greeting (the Super 9
    /// is ready at once).
    pub fn new_game(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model == Model::Super9 {
            return self.run(1.0, stop);
        }
        self.run(2.8, stop)?;
        self.press(Key::Cl, 1.0, stop)?;
        self.run(1.0, stop)
    }

    /// The Super 9's level square, shown after LV (then CL).
    pub fn shown_level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<Square>, Halt> {
        self.press(Key::Bishop, 1.0, stop)?;
        self.leds();
        self.run(0.5, stop)?;
        let square = Machine::squares(&self.leds()).single_square();
        self.press(Key::Cl, 1.0, stop)?;
        Ok(square)
    }
}

/// The digits of a text.
fn digits(text: &str) -> Vec<u8> {
    text.chars()
        .filter_map(|c| c.to_digit(10))
        .map(|d| d as u8)
        .collect()
}

/// The square of a Super 9 level (`a1`, `b2 0:05 0:05`…).
fn level_square(level: &str) -> Option<Square> {
    let level = level.trim().to_ascii_lowercase();
    let mut chars = level.chars();
    let file = shakmaty::File::from_char(chars.next()?)?;
    let rank = shakmaty::Rank::from_char(chars.next()?)?;
    Some(Square::from_coords(file, rank))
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

    /// The piece's key, a moment after the pawn is put down (Ronco's interfaces).
    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(self.piece_key(role), FINGER, stop)
    }

    /// Its own promotion's piece, asked on the piece keys as Ronco's interfaces ask it (the
    /// Elite Champion sometimes promotes to a knight): each key lights the squares of its
    /// pieces, queen, knight, bishop, rook, until the promotion's square is among them; then
    /// CL. The Super 9 is cleared first.
    fn promotion_after(
        &mut self,
        to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        if self.model == Model::Super9 {
            self.press(Key::Cl, TYPING, stop)?;
        }
        let mut found = None;
        'pieces: for role in [Role::Queen, Role::Knight, Role::Bishop, Role::Rook] {
            self.leds();
            self.press(self.piece_key(role), TYPING, stop)?;
            for _ in 0..5 {
                if Machine::squares(&self.leds()).contains(to) {
                    found = Some(role);
                    break 'pieces;
                }
                self.run(0.1, stop)?;
            }
        }
        self.press(Key::Cl, TYPING, stop)?;
        Ok(found)
    }

    /// The rook of a castling and the pawn taken en passant are pressed once the machine
    /// shows them ([`fidel::extra_pieces`]).
    fn follows_extra_pieces(&self) -> bool {
        false
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let (squares, promotion) = self.look_squares();
        (squares.single_square(), promotion)
    }

    /// The squares lit in the last four looks (the square a move goes to flashes); the
    /// machine does not show its promotion's piece (it is asked after). A mate or a draw
    /// announced lights the Super 9's whole first rank, until CL (Ronco's interface).
    fn look_squares(&mut self) -> (Bitboard, Option<Role>) {
        let lit = self.seen();
        let first = Bitboard::from_rank(shakmaty::Rank::First);
        if self.model == Model::Super9 && lit & first == first {
            let _ = self.press(Key::Cl, FINGER, &|| false);
            self.recent.clear();
            return (Bitboard::EMPTY, None);
        }
        (lit, None)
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
        self.recent.clear();
        pressure::play(self, position, m, stop)?;
        fidel::extra_pieces(self, position, m, stop)
    }

    /// DM, then RV: the machine plays the side to move (Ronco's interfaces).
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (dm, rv) = if self.model == Model::Super9 {
            (Key::Rook, Key::Pawn)
        } else {
            (Key::Dm, Key::Rv)
        };
        self.press(dm, FINGER, stop)?;
        self.press(rv, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        self.recent.clear();
        let Shown { m, at } = pressure::answer(self, position, longest, stop)?;
        fidel::extra_pieces(self, position, m, stop).ok()?;
        Some(Shown { m, at })
    }
}

impl Machine {
    /// The key of a piece: the Super 9's keys are labelled otherwise.
    fn piece_key(&self, role: Role) -> Key {
        match (self.model == Model::Super9, role) {
            (false, Role::Rook) => Key::Rook,
            (false, Role::Bishop) => Key::Bishop,
            (false, Role::Knight) => Key::Knight,
            (true, Role::Rook) => Key::Bishop,
            (true, Role::Bishop) => Key::Knight,
            (true, Role::Knight) => Key::Rook,
            _ => Key::Queen,
        }
    }
}

/// The machine switched on and at `level` (Ronco's interfaces): CL after the Champion's
/// greeting.
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.new_game(stop)?;
    if !level.eq_ignore_ascii_case(m.model.first_level()) {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A machine of the Champion's hardware playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Csc {
    model: Model,
    fresh: Machine,
    /// As Ronco's interfaces take it: `1` to `8`, `G`, `H`, `F 0:05 0:05`… (the Super 9: `a1`,
    /// `b2 0:05 0:05`…).
    level: String,
    follower: Follower<Machine>,
}

impl Csc {
    /// The machine from its MAME set's ROMs in order (`rom::load_set`), at `level`.
    pub fn new(model: Model, set: &[u8], level: &str) -> Csc {
        Csc {
            model,
            fresh: Machine::new(model, set),
            level: valid_level(model, level).unwrap_or_else(|| model.first_level().to_string()),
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

/// A level as the machine takes it.
fn valid_level(model: Model, level: &str) -> Option<String> {
    let level = level.trim();
    let typed = |c: char| c.is_ascii_digit() || matches!(c, ' ' | ':' | '/');
    if model == Model::Super9 {
        let level = level.to_ascii_lowercase();
        level_square(&level)?;
        return level.get(2..)?.chars().all(typed).then_some(level);
    }
    let level = level.to_ascii_uppercase();
    let first = level.chars().next()?;
    ("12345678EFGH".contains(first) && level.get(1..)?.chars().all(typed)).then_some(level)
}

impl Engine for Csc {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `1` to `8`, `G`, `H`, `F 0:05 0:05`…; the Super 9's `a1` to `a8`, `b2 0:05 0:05`….
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = valid_level(self.model, value)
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
