//! Kaplan and Barnes's program on the Saitek modular machines and their cousin: the Leonardo
//! (1986) and the Galileo (1988), the Renaissance (1989), and the Turbo S-24K (1986), on a
//! Hitachi HD6303Y or HD6301Y0 ([`crate::cpu::hd6301`]). The hardware follows MAME's drivers
//! (`src/mame/saitek/leonardo.cpp`, `renaissance.cpp` and `turbos24k.cpp`, BSD-3-Clause,
//! copyright hap, thanks to Berger):
//!
//! - the Leonardo and the Galileo: an HD6303Y at 12 MHz, 8 KB of RAM at `$4000`, the 32 KB ROM
//!   at `$8000`; a write at `$6000` selects a row of keys and board LEDs (its low nibble) and
//!   drives the button LEDs' select and data, one at `$7000` the button LEDs' columns; port 2
//!   reads three keys of the selected row, port 6 the selected file's magnets; the board's
//!   sixteen LEDs (one beside each file, one beside each rank, in two colours) take their four
//!   columns from P25, P26, P56 and P57;
//! - the Renaissance: the same at 10 MHz, its latches at `$2000`, `$2400` and `$2600`, and 81 LEDs
//!   at the squares' corners (a square is lit by its four), with an Epson SED1502 LCD at `$6000`
//!   that spells the move;
//! - the Turbo S-24K: an HD6301Y0 at 12 MHz running its own 16 KB of mask ROM, the Leonardo's
//!   latches and LEDs, and a button board.
//!
//! [`Machine::with_module`] connects a parallel OSA processor to ports 5
//! and 6. The module shares P6 with the sensor board. Its strobe goes
//! to the host's IS input via a NAND gate controlled by P53.
//!
//! The Leonardo, the Galileo and the Renaissance have the OSA serial link: the program runs it on
//! the MCU's serial interface, whose bits go out on P24 and come in on P23 (MAME wires an RS-232
//! port there). [`Machine::osa_send`] and [`Machine::osa_received`] pass bytes over it at the
//! rate the program sets, timed by the machine's clock. What the programs do with it (Leonardo
//! 1.4, Renaissance 1.5):
//!
//! - one start bit, eight data bits, one stop bit, no parity; 1200 baud after a cold start; Set
//!   Up, Function, then King sets 9600, Queen 4800, Rook 2400, Bishop 1200, Knight 300, Pawn 110
//!   (from the timer 2 clock: 9600 is in fact 9375 baud at 12 MHz); Function, King sends the
//!   greeting again;
//! - the computer sends `o` to open the link, then each command, a keyword and its argument,
//!   ended by CR (a LF counts as a CR); the program answers
//!   (`???` for what it does not take), each line ending CR LF, then the prompt `>` and the byte
//!   0x17 when it is ready again;
//! - the greeting: `- Saitek OSA (1200 baud), Version 1.4 -` (the Leonardo 1.0 says
//!   `- Leonardo Chess System - Version 1.0 -`);
//! - `?` lists the keywords: Open, Close, Position, Game, Setlevel, Index, Move, Takeback,
//!   Replay, Clocks, Sendinfo, Board, Key, ?, King, Queen, Rook, Bishop, Knight, Pawn,
//!   Tab/Color, Function, +, Sound, -, Info, Normal, Play, Analysis, Level, Setup, Library,
//!   Newgame, Stop, $, English, Deutsch, Francais, Nederlands, Espanol, Italiano, Svenska;
//! - the moves made on the board come as they are made: `  1. e2-e4    00:00  ` then 0x17 for
//!   White, ` c7-c5    00:00` CR LF for Black (the machine's own move once it is made on the
//!   board).
//!
//! The ROMs are the user's own (`engines/retro/leonardo.zip`… on the card), never in this
//! repository.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Bitboard, File, Rank, Role, Square};

use crate::bus8::{Io63, Map};
use crate::cpu::hd6301::{Cpu, Variant};
pub use crate::follow::Halt;
use crate::hitachi::{Core, Lamps, Lights, Memories, Squares};
pub use crate::osa::Module;
use crate::osa::Slot;

/// The machines of these drivers, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// Leonardo, program version 1.4 (OSA 1.4).
    Leonardo,
    /// Leonardo 1.2.
    LeonardoV12,
    /// Leonardo 1.0.
    LeonardoV10,
    /// Galileo: the Leonardo 1.4 in a new case.
    Galileo,
    Renaissance,
    RenaissanceB,
    RenaissanceC,
    TurboS24k,
}

/// The three kinds of hardware.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Leonardo,
    Renaissance,
    Turbo,
}

impl Model {
    pub const ALL: [Model; 8] = [
        Model::Leonardo,
        Model::LeonardoV12,
        Model::LeonardoV10,
        Model::Galileo,
        Model::Renaissance,
        Model::RenaissanceB,
        Model::RenaissanceC,
        Model::TurboS24k,
    ];

    /// The MAME set, the name on the card (`leonardo.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Leonardo => "leonardo",
            Model::LeonardoV12 => "leonardoa",
            Model::LeonardoV10 => "leonardob",
            Model::Galileo => "galileo",
            Model::Renaissance => "renaissa",
            Model::RenaissanceB => "renaissaa",
            Model::RenaissanceC => "renaissab",
            Model::TurboS24k => "turbos24k",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Leonardo => "Leonardo 1.4 1986",
            Model::LeonardoV12 => "Leonardo 1.2 1986",
            Model::LeonardoV10 => "Leonardo 1.0 1986",
            Model::Galileo => "Galileo 1988",
            Model::Renaissance => "Renaissance 1989",
            Model::RenaissanceB => "Renaissance (2) 1989",
            Model::RenaissanceC => "Renaissance (3) 1989",
            Model::TurboS24k => "Turbo S-24K 1986",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    fn kind(self) -> Kind {
        match self {
            Model::Leonardo | Model::LeonardoV12 | Model::LeonardoV10 | Model::Galileo => {
                Kind::Leonardo
            }
            Model::Renaissance | Model::RenaissanceB | Model::RenaissanceC => Kind::Renaissance,
            Model::TurboS24k => Kind::Turbo,
        }
    }

    /// The crystal: 12 MHz, 10 MHz on the Renaissance.
    pub fn crystal(self) -> u64 {
        if self.kind() == Kind::Renaissance {
            10_000_000
        } else {
            12_000_000
        }
    }

    /// Whether the board sees its pieces (magnets) rather than squares pressed.
    pub fn magnets(self) -> bool {
        self.kind() != Kind::Turbo
    }

    /// Whether the machine has the OSA serial link.
    pub fn serial(self) -> bool {
        self.kind() != Kind::Turbo
    }

    /// The 32 KB at `$8000` (the Turbo S-24K's mask ROM in its last 16 KB), from the set's ROM
    /// (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x8000]> {
        if self.kind() == Kind::Turbo {
            crate::hitachi::image(&[(0x4000, set)])
        } else {
            crate::hitachi::image(&[(0, set)])
        }
    }

    /// The level the machine starts at (Ronco's interfaces).
    fn first_level(self) -> &'static str {
        if self.kind() == Kind::Renaissance {
            "a3"
        } else {
            "a1"
        }
    }
}

/// The keys, as MAME's `IN.0` to `IN.7` rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    King,
    Queen,
    Rook,
    Bishop,
    Knight,
    Pawn,
    /// Tab / Color.
    Tab,
    Plus,
    Minus,
    Function,
    Sound,
    /// Stop: the machine switched off.
    Stop,
    Library,
    Info,
    Play,
    Level,
    Normal,
    Analysis,
    NewGame,
    SetUp,
    /// The Renaissance's Scroll.
    Scroll,
}

impl Key {
    /// The key's row and bit.
    fn row_bit(self, kind: Kind) -> (usize, u8) {
        if kind == Kind::Turbo {
            return match self {
                Key::Play => (0, 0x01),
                Key::Tab => (0, 0x02),
                Key::Minus => (0, 0x04),
                Key::Level => (1, 0x01),
                Key::Library => (1, 0x02),
                Key::Function => (1, 0x04),
                Key::Plus => (2, 0x01),
                Key::Knight => (2, 0x02),
                Key::Pawn => (2, 0x04),
                Key::King => (3, 0x02),
                Key::Queen => (3, 0x04),
                Key::Rook => (4, 0x02),
                Key::Bishop => (4, 0x04),
                Key::Sound => (5, 0x01),
                Key::Normal => (5, 0x02),
                Key::Analysis => (5, 0x04),
                Key::Stop => (6, 0x02),
                Key::SetUp => (6, 0x04),
                Key::NewGame => (7, 0x02),
                Key::Info => (7, 0x04),
                Key::Scroll => (8, 0x00),
            };
        }
        match self {
            Key::King => (0, 0x01),
            Key::Rook => (0, 0x02),
            Key::Knight => (0, 0x04),
            Key::Queen => (1, 0x01),
            Key::Bishop => (1, 0x02),
            Key::Pawn => (1, 0x04),
            Key::Scroll => (2, 0x01),
            Key::Tab => (2, 0x02),
            Key::Plus => (2, 0x04),
            Key::Function => (3, 0x02),
            Key::Sound => (3, 0x04),
            Key::Stop => (4, 0x02),
            Key::Library => (4, 0x04),
            Key::Info => (5, 0x01),
            Key::Play => (5, 0x02),
            Key::Level => (5, 0x04),
            Key::Minus => (6, 0x01),
            Key::Normal => (6, 0x02),
            Key::Analysis => (6, 0x04),
            Key::NewGame => (7, 0x02),
            Key::SetUp => (7, 0x04),
        }
    }

    /// The key of a promotion's piece.
    fn of_role(role: Role) -> Key {
        match role {
            Role::Rook => Key::Rook,
            Role::Bishop => Key::Bishop,
            Role::Knight => Key::Knight,
            _ => Key::Queen,
        }
    }
}

/// The rows of keys as nothing is pressed: the frequency selection and the battery lines, as
/// MAME's custom inputs default (an active-low one reads 1).
fn idle_keys(kind: Kind) -> [u8; 9] {
    match kind {
        Kind::Leonardo => [0, 0, 0, 0, 1, 0, 0, 1, 0x04],
        Kind::Renaissance => [0; 9],
        Kind::Turbo => [0, 0, 0, 1, 0, 0, 0, 0, 0x04],
    }
}

// ---- The OSA serial line ----

/// The serial line between the machine's SCI and a computer, one start bit, eight data bits
/// (the lowest first), one stop bit, no parity, at the rate the program sets: the bits the
/// computer sends timed so that the SCI reads each in its middle, the bits the program sends
/// sampled in theirs.
#[derive(Clone, Debug)]
struct Serial {
    /// A bit, in E cycles: the SCI's bit time once the program has set it.
    bit: u64,
    /// Bytes waiting to be sent to the machine.
    queue: VecDeque<u8>,
    /// The frame being sent: its bits (start, data, stop, then idle bits), lowest first.
    frame: u32,
    /// The bits left in it.
    left: u8,
    /// When the next bit starts.
    next: u64,
    /// The line into the machine (P23): high when idle.
    rx: bool,
    /// The line out of the machine (P24).
    tx: bool,
    /// The frame coming from the machine: when its start bit began, its bits so far.
    start: Option<u64>,
    sampled: u8,
    byte: u8,
    received: Vec<u8>,
    /// Frames whose stop bit read low.
    errors: u32,
}

/// Idle bits after each byte sent to the machine.
const IDLE_BITS: u32 = 1;

impl Serial {
    /// The line idle, its bits at 1200 baud until the program sets its rate.
    fn new(clock: u64) -> Serial {
        Serial {
            bit: clock / 1200,
            queue: VecDeque::new(),
            frame: 0,
            left: 0,
            next: u64::MAX,
            rx: true,
            tx: true,
            start: None,
            sampled: 0,
            byte: 0,
            received: Vec::new(),
            errors: 0,
        }
    }

    fn next_event(&self) -> u64 {
        if self.left > 0 || !self.queue.is_empty() {
            self.next
        } else {
            u64::MAX
        }
    }

    /// The line into the machine at `now`, the SCI's bit time and its next one (`clock`, if
    /// its clock runs): the next bit of the frame, or the next frame, whose start bit begins
    /// half a bit before one of the SCI's bit times.
    fn service(&mut self, now: u64, clock: Option<(u64, u64)>) {
        if now < self.next {
            return;
        }
        if self.left == 0 {
            if self.queue.is_empty() {
                self.next = u64::MAX;
                return;
            }
            let Some((bit, tick)) = clock else {
                // The SCI has no clock yet: the byte waits.
                self.next = now + self.bit;
                return;
            };
            self.bit = bit.max(2);
            let mut start = tick.saturating_sub(self.bit / 2);
            if start + self.bit / 4 < now {
                start += self.bit;
            }
            if start > now {
                self.next = start;
                return;
            }
            let Some(byte) = self.queue.pop_front() else {
                return;
            };
            // Start bit low, data, stop and idle bits high.
            self.frame = (u32::from(byte) << 1) | (((1 << (1 + IDLE_BITS)) - 1) << 9);
            self.left = 10 + IDLE_BITS as u8;
            self.next = start;
        }
        self.rx = self.frame & 1 != 0;
        self.frame >>= 1;
        self.left -= 1;
        self.next += self.bit;
    }

    /// When sample `n` of the frame started at `start` falls: the data bits' middles (0 to 7),
    /// then the stop bit's (8).
    fn sample_at(&self, start: u64, n: u8) -> u64 {
        start + self.bit / 2 + (u64::from(n) + 1) * self.bit
    }

    /// Samples the line out of the machine up to `now` (the line kept its level since).
    fn sample_until(&mut self, now: u64) {
        while let Some(start) = self.start {
            let at = self.sample_at(start, self.sampled);
            if at > now {
                return;
            }
            if self.sampled < 8 {
                self.byte |= u8::from(self.tx) << self.sampled;
                self.sampled += 1;
            } else {
                if self.tx {
                    self.received.push(self.byte);
                } else {
                    self.errors += 1;
                }
                self.start = None;
            }
        }
    }

    /// The program drives the line out to `level` at `now`.
    fn drive(&mut self, now: u64, level: bool) {
        if level == self.tx {
            return;
        }
        self.sample_until(now);
        self.tx = level;
        if !level && self.start.is_none() {
            self.start = Some(now);
            self.sampled = 0;
            self.byte = 0;
        }
    }
}

// ---- The machine ----

/// The I/O.
#[derive(Clone)]
struct Io {
    kind: Kind,
    /// The latch at `$6000` (`$2000`): the selected row (low nibble), the LEDs' selects.
    mux: u8,
    /// The board LEDs' columns, the button LEDs' columns.
    led_data: [u8; 2],
    keys: [u8; 9],
    squares: Squares,
    magnets: bool,
    /// The board's LEDs (rows 0 to 8) and the button LEDs (rows 0 and 1: MAME's 8 and 9).
    lamps: Lamps,
    buttons: Lamps,
    /// The SED1502's RAM (Renaissance).
    lcd: [u8; 0x80],
    slot: Option<Box<Slot>>,
    serial: Serial,
    now: u64,
}

impl Io {
    fn update_lamps(&mut self) {
        match self.kind {
            Kind::Renaissance => {
                let data = (u16::from(self.mux) << 4 & 0x100) | u16::from(self.led_data[0]);
                self.lamps
                    .drive(self.now, (1u16 << (self.mux & 0x0f)) & 0x1ff, data);
                let data = (u16::from(self.mux) >> 2 & 0x38) | u16::from(self.led_data[1]);
                self.buttons.drive(self.now, 1, data);
            }
            _ => {
                self.lamps.drive(
                    self.now,
                    (1u16 << (self.mux & 0x0f)) & 0xff,
                    u16::from(self.led_data[0]),
                );
                let data = (u16::from(self.mux) << 2 & 0x300) | u16::from(self.led_data[1]);
                self.buttons.drive(self.now, 1 << (self.mux >> 5 & 1), data);
            }
        }
    }

    /// The pieces (or the pressed square) of the selected file: bit n for the rank n + 1.
    fn file(&self) -> u8 {
        let file = u32::from(self.mux & 0x0f);
        if file >= 8 {
            return 0;
        }
        if self.magnets {
            self.squares.pieces_of_file(file)
        } else {
            self.squares.pressed_on_file(file)
        }
    }
}

impl Io63 for Io {
    fn read(&mut self, _now: u64, address: u16) -> u8 {
        if address == 0x0002 && self.kind == Kind::Leonardo {
            return 0xff;
        }
        0
    }

    fn write(&mut self, now: u64, address: u16, value: u8) {
        self.now = now;
        match (self.kind, address) {
            (Kind::Renaissance, 0x2000) => {
                self.mux = value ^ 0x20;
                self.update_lamps();
            }
            (Kind::Renaissance, 0x2400) => {
                self.led_data[0] = value;
                self.update_lamps();
            }
            (Kind::Renaissance, 0x2600) => {
                // The communication LED.
                self.led_data[1] = (self.led_data[1] & !0x04) | (!value & 0x04);
                self.update_lamps();
            }
            (Kind::Renaissance, 0x6000..=0x607f) => {
                self.lcd[usize::from(address) & 0x7f] = value;
            }
            (Kind::Renaissance, _) => {}
            (_, 0x6000..=0x6fff) => {
                self.mux = value ^ 0xc0;
                self.update_lamps();
            }
            (_, 0x7000..=0x7fff) => {
                self.led_data[1] = !value;
                self.update_lamps();
            }
            _ => {}
        }
    }

    fn port_read(&mut self, now: u64, port: u8) -> u8 {
        match port {
            2 => {
                let row = usize::from(self.mux & 0x0f);
                let keys = match self.kind {
                    Kind::Renaissance if self.mux & 0x08 == 0 => self.keys[row & 7],
                    Kind::Renaissance => 0,
                    _ if row <= 8 => self.keys[row],
                    _ => 0,
                };
                if self.kind == Kind::Turbo {
                    !keys
                } else {
                    // P23: the serial line in.
                    !(keys | u8::from(self.serial.rx) << 3) ^ 0x08
                }
            }
            5 => match self.kind {
                Kind::Leonardo => 0xef,
                // P56: the battery is fine.
                Kind::Renaissance => 0xaf,
                Kind::Turbo => 0xff,
            },
            6 => !self.file() & self.slot.as_mut().map_or(255, |slot| slot.read(now)),
            _ => 0xff,
        }
    }

    fn port_write(&mut self, now: u64, port: u8, value: u8) {
        self.now = now;
        if let Some(slot) = &mut self.slot {
            match port {
                5 => slot.control(now, value, self.kind == Kind::Renaissance),
                6 => slot.write(now, value),
                _ => (),
            }
        }
        match (port, self.kind) {
            (2, Kind::Renaissance) => {
                self.serial.drive(self.now, value & 0x10 != 0);
                self.led_data[1] = (self.led_data[1] & !3) | (!value >> 5 & 3);
                self.update_lamps();
            }
            (2, kind) => {
                if kind == Kind::Leonardo {
                    self.serial.drive(self.now, value & 0x10 != 0);
                }
                self.led_data[0] = (self.led_data[0] & !3) | (!value >> 5 & 3);
                self.update_lamps();
            }
            (5, Kind::Leonardo | Kind::Turbo) => {
                self.led_data[0] = (self.led_data[0] & 3) | (!value >> 4 & 0x0c);
                self.update_lamps();
            }
            _ => {}
        }
    }

    fn next_event(&self) -> u64 {
        self.squares.next_event().min(self.serial.next_event())
    }

    fn service(&mut self, cpu: &mut Cpu, now: u64) {
        self.squares.service(now);
        if self.serial.next_event() <= now {
            self.serial.service(now, cpu.serial_clock());
        }
    }
}

/// How long a pressed square reads pressed (MAME's sensor board delay: 150 ms), in seconds.
const PRESSED: f64 = 0.15;

/// A Leonardo, Galileo, Renaissance or Turbo S-24K, its time counted in its E cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
    looked: u64,
    /// The button LEDs at the last look.
    last_buttons: Option<Lights>,
    /// The board is turned around: the machine plays White from the top.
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
    /// The machine switched on for the first time (its memory blank), its pieces in the
    /// starting position, from its set's ROM (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let kind = model.kind();
        let clock = model.crystal() / 4;
        let io = Io {
            kind,
            mux: 0,
            led_data: [0; 2],
            keys: idle_keys(kind),
            squares: Squares::default(),
            magnets: model.magnets(),
            lamps: Lamps::default(),
            buttons: Lamps::default(),
            lcd: [0; 0x80],
            slot: None,
            serial: Serial::new(clock),
            now: 0,
        };
        let variant = if kind == Kind::Turbo {
            Variant::Hd6301Y0
        } else {
            Variant::Hd6303Y
        };
        // The ROM at $8000, 8 KB of RAM at $4000.
        let memories = Memories {
            map: Map::new()
                .window(0x8000..0x1_0000, 0)
                .ram(0x4000..0x6000, 0, 0x1fff),
            rom: model.image(set),
            ram: 0x2000,
        };
        let mut core = Core::new(variant, io, model.crystal(), memories);
        if kind != Kind::Turbo {
            // The strobe line IS reads high: no module answers.
            core.set_is3(true);
            // The OSA link's bits go through P23 and P24.
            core.cpu.set_serial_pins(true);
        }
        Machine {
            model,
            core,
            looked: 0,
            last_buttons: None,
            turned: false,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.core.seconds()
    }

    /// Fit a parallel expansion at power-on. The host ROM and module
    /// chips are separate and ordered as in MAME.
    pub fn with_module(model: Model, host: &[u8], module: Module, rom: &[u8]) -> Option<Self> {
        // Leonardo 1.0 needs the EPROM upgrade to set Brute Force levels.
        if model == Model::TurboS24k
            || host.len() != 0x8000
            || (model == Model::LeonardoV10 && module == Module::BruteForce)
        {
            return None;
        }
        let mut machine = Self::new(model, host);
        machine.core.board.slot = Some(Box::new(Slot::new(module, rom, machine.core.clock())?));
        Some(machine)
    }

    /// Module RTS pulses since power-on.
    pub fn module_requests(&self) -> u64 {
        self.core
            .board
            .slot
            .as_ref()
            .map_or(0, |slot| slot.requests())
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(module) = &self.core.board.slot else {
            return self.core.run(seconds, stop);
        };
        let end = self.core.cycles() + self.core.cycles_in(seconds);
        let mut check = 0;
        let mut slice = module.slice();
        while self.core.cycles() < end {
            let now = self.core.cycles();
            if now >= check {
                if stop() {
                    return Err(Halt::Stopped);
                }
                check = now + 16384;
            }
            self.core.run_until(end.min(now + slice), stop)?;
            let now = self.core.cycles();
            let module = self
                .core
                .board
                .slot
                .as_mut()
                .expect("module stays attached during a run");
            let transition = module.poll(now)?;
            slice = module.slice();
            if let Some((edge, high)) = transition {
                if edge {
                    self.core.set_is3(true);
                    self.core.set_is3(false);
                }
                self.core.set_is3(high);
            }
        }
        Ok(())
    }

    /// Whether the machine is switched off (its CPU in standby).
    pub fn standby(&self) -> bool {
        self.core.cpu.standby()
    }

    /// Go: switches a machine in standby back on.
    pub fn go(&mut self) {
        if self.core.cpu.standby() {
            self.core.reset();
            if self.model.kind() != Kind::Turbo {
                self.core
                    .set_is3(self.core.board.slot.as_ref().is_none_or(|s| s.is3()));
            }
        }
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (row, bit) = key.row_bit(self.model.kind());
        self.core.board.keys[row % 9] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board.keys[row % 9] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// The machine's square for a square of the board: turned around if the board is.
    fn board_square(&self, square: Square) -> Square {
        if self.turned {
            square.flip_vertical().flip_horizontal()
        } else {
            square
        }
    }

    /// Presses `square` for a moment (a button board), then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let square = self.board_square(square);
        let until = self.core.cycles() + self.core.cycles_in(PRESSED);
        let squares = &mut self.core.board.squares;
        squares.pressed = Some(square);
        squares.until = until;
        self.run(seconds, stop)
    }

    /// Lifts the piece on `square` (or puts one there) on a magnet board, then waits `seconds`.
    pub fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let square = self.board_square(square);
        self.core.board.squares.occupied.set(square, occupied);
        self.run(seconds, stop)
    }

    /// The board's LEDs since the last look: on the Leonardo, the Galileo and the Turbo S-24K
    /// row n has the n-th file's LED in column 0 (1 its other colour) and the n-th rank's in
    /// column 2 (3); on the Renaissance row and column are the corners' file and rank, 0 to 8.
    pub fn leds(&mut self) -> Lights {
        self.leds_and_buttons().0
    }

    /// The board's LEDs and the button LEDs (rows 0 and 1, MAME's 8 and 9) since the last look.
    pub fn leds_and_buttons(&mut self) -> (Lights, Lights) {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        let board = &mut self.core.board;
        (board.lamps.take(since, now), board.buttons.take(since, now))
    }

    /// The Renaissance's LCD: whether segment `segment` (0 to 33) of common `common` (0 to 15)
    /// is on (MAME's `s<common>.<segment>`).
    pub fn lcd_segment(&self, common: usize, segment: usize) -> bool {
        let lcd = &self.core.board.lcd;
        let bits = u16::from(lcd[(segment & 0x3f) | 0x40]) << 8 | u16::from(lcd[segment & 0x3f]);
        bits >> (common & 15) & 1 != 0
    }

    /// The Renaissance's four digits of the move, left to right, as 7-segment patterns (bit 0
    /// segment a … bit 6 g), as Ronco's interface reads them.
    pub fn lcd_digits(&self) -> [u8; 4] {
        const SEGMENTS: [usize; 7] = [13, 15, 18, 12, 17, 14, 16];
        std::array::from_fn(|n| {
            SEGMENTS
                .iter()
                .enumerate()
                .filter(|&(_, &s)| self.lcd_segment(7 - n, s))
                .fold(0, |d, (i, _)| d | 1 << i)
        })
    }

    /// The piece symbol beside the Renaissance's digits (common 9 to 15 of segment 12).
    fn lcd_piece(&self) -> u8 {
        (0..7)
            .filter(|&i| self.lcd_segment(i + 9, 12))
            .fold(0, |d, i| d | 1 << i)
    }

    // ---- The OSA serial link ----

    /// The link's baud rate, as the program has set its SCI; `None` before it has.
    pub fn osa_baud(&self) -> Option<u32> {
        let (bit, _) = self.core.cpu.serial_clock()?;
        Some((self.core.clock() / bit.max(1)) as u32)
    }

    /// Sends `bytes` to the machine over the link, one after the other, as the machine runs.
    pub fn osa_send(&mut self, bytes: &[u8]) {
        let now = self.core.cycles();
        let serial = &mut self.core.board.serial;
        if serial.left == 0 && serial.queue.is_empty() {
            serial.next = now;
        }
        serial.queue.extend(bytes);
    }

    /// Whether everything sent has reached the machine.
    pub fn osa_sent(&self) -> bool {
        let serial = &self.core.board.serial;
        serial.left == 0 && serial.queue.is_empty()
    }

    /// The bytes the machine sent over the link since the last call.
    pub fn osa_received(&mut self) -> Vec<u8> {
        let now = self.core.cycles();
        let serial = &mut self.core.board.serial;
        serial.sample_until(now);
        std::mem::take(&mut serial.received)
    }

    /// The frames the machine sent whose stop bit read low, since it was switched on.
    pub fn osa_errors(&self) -> u32 {
        self.core.board.serial.errors
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::r65c02::{self, FINGER, LOOK, PAUSE, Sensory};

/// An LED on for this share of a look is lit.
const LIT: f32 = 0.03;
/// A press while setting a level, as Ronco's interfaces press.
const TAP: f64 = 0.6;

/// Module charts extend the host’s four columns to seven or eight.
fn level_of(level: &str, columns: u8) -> Option<(u8, u8)> {
    let level = level.trim().to_ascii_lowercase();
    let mut chars = level.chars();
    let column = File::from_char(chars.next()?)?;
    let row = Rank::from_char(chars.next()?)?;
    (chars.next().is_none() && (column as u8) < columns).then_some((column as u8, row as u8))
}

impl Machine {
    fn columns(&self) -> u8 {
        match self.core.board.slot.as_ref().map(|s| s.model) {
            None => 4,
            Some(Module::BruteForce) => 8,
            _ => 7,
        }
    }
    /// The level the LEDs show after Level: the lit file LED and rank LED in their
    /// second colour; on the Renaissance the square whose four corners are lit.
    pub fn shown_level(&mut self) -> Option<String> {
        let leds = self.leds();
        let shown = if self.model.kind() == Kind::Renaissance {
            (0..self.columns())
                .flat_map(|x| (0..8u8).map(move |y| (x, y)))
                .find(|&(x, y)| {
                    let (x, y) = (usize::from(x), usize::from(y));
                    [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)]
                        .iter()
                        .all(|&(r, c)| leds.duty(r, c) > LIT)
                })
        } else {
            let x = (0..self.columns()).find(|&x| leds.duty(usize::from(x), 1) > LIT);
            let y = (0..8u8).find(|&y| leds.duty(usize::from(y), 3) > LIT);
            x.zip(y)
        };
        shown.map(|(x, y)| format!("{}{}", char::from(b'a' + x), y + 1))
    }

    /// Sets the level as Ronco's interfaces do: Level, the level shown read, Tab to the level's
    /// column and + or − to its row (or + and − alone when it is close), then Normal.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some((x, y)) = level_of(level, self.columns()) else {
            return Ok(());
        };
        // Give the module time to process each change, especially the Analyst LCD.
        let tap = if self.core.board.slot.is_some() {
            0.8
        } else {
            TAP
        };
        self.press(Key::Level, 1.0, stop)?;
        self.leds();
        self.run(0.5, stop)?;
        if let Some((cx, cy)) = self
            .shown_level()
            .as_deref()
            .and_then(|v| level_of(v, self.columns()))
            && (cx, cy) != (x, y)
        {
            let (x, y, cx, cy) = (i32::from(x), i32::from(y), i32::from(cx), i32::from(cy));
            let steps = (x * 8 + y) - (cx * 8 + cy);
            let (tabs, ups) = if (-5..=4).contains(&steps) {
                (0, steps)
            } else {
                ((x - cx).rem_euclid(i32::from(self.columns())), y - cy)
            };
            for _ in 0..tabs {
                self.press(Key::Tab, tap, stop)?;
            }
            let key = if ups > 0 { Key::Plus } else { Key::Minus };
            for _ in 0..ups.abs() {
                self.press(key, tap, stop)?;
            }
        }
        if self.core.board.slot.is_some() {
            self.leds();
        }
        self.run(0.5, stop)?;
        // A bare host can play on its own. Verify that the expansion actually
        // requested transfers and that the host displays the module level.
        if self.core.board.slot.is_some()
            && (self.module_requests() == 0
                || self
                    .shown_level()
                    .as_deref()
                    .and_then(|v| level_of(v, self.columns()))
                    != Some((x, y)))
        {
            return Err(Halt::Crashed);
        }
        self.press(Key::Normal, 1.0, stop)
    }

    /// The squares of the board its LEDs show: a file's LED and a rank's (Ronco's interfaces);
    /// on the Renaissance a square whose four corners are lit and that its LCD spells. The LEDs
    /// are the machine's, turned with the board; the LCD spells the game's squares.
    fn lit_squares(&self, leds: &Lights) -> Bitboard {
        let mut lit = Bitboard::EMPTY;
        let renaissance = self.model.kind() == Kind::Renaissance;
        for x in 0..8usize {
            if !renaissance && leds.duty(x, 0) <= LIT {
                continue;
            }
            for y in 0..8usize {
                let on = if renaissance {
                    [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)]
                        .iter()
                        .all(|&(r, c)| leds.duty(r, c) > LIT)
                } else {
                    leds.duty(y, 2) > LIT
                };
                if on {
                    let square = Square::from_coords(File::new(x as u32), Rank::new(y as u32));
                    lit.add(self.board_square(square));
                }
            }
        }
        if renaissance {
            lit &= self.renaissance_shown(self.lcd_digits());
        }
        lit
    }

    /// The squares the Renaissance's LCD spells: `e2e4`, or a castling's `O-O` (the king's
    /// squares, on the rank of the side the LEDs say moves).
    fn renaissance_shown(&self, d: [u8; 4]) -> Bitboard {
        const FILES: [u8; 8] = [0x77, 0x7c, 0x58, 0x5e, 0x79, 0x71, 0x3d, 0x74];
        const RANKS: [u8; 8] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f];
        let square = |f: u8, r: u8| {
            let f = FILES.iter().position(|&x| x == f)?;
            let r = RANKS.iter().position(|&x| x == r)?;
            Some(Square::from_coords(
                File::new(f as u32),
                Rank::new(r as u32),
            ))
        };
        let [d1, d2, d3, d4] = d;
        if d2 == 0x3f && d3 == 0x40 && d4 == 0x3f {
            // Black to move when its LED is lit.
            let black = self.core.board.led_data[1] & 0x02 != 0;
            let rank = if black { Rank::Eighth } else { Rank::First };
            let to = if d1 == 0x40 { File::C } else { File::G };
            return Bitboard::from_square(Square::from_coords(File::E, rank))
                | Bitboard::from_square(Square::from_coords(to, rank));
        }
        [square(d1, d2), square(d3, d4)]
            .into_iter()
            .flatten()
            .collect()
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
        self.model.magnets()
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
        self.press(Key::of_role(role), FINGER, stop)
    }

    fn look(&mut self) -> Bitboard {
        let (leds, buttons) = self.leds_and_buttons();
        self.last_buttons = Some(buttons);
        self.lit_squares(&leds)
    }

    /// The piece's button LED at the last look (Ronco's interfaces: the Turbo S-24K lights it, the
    /// Leonardo lit none in these tests, a queen then); on the Renaissance its symbol on the LCD.
    fn promotion(&mut self, _to: Square) -> Option<Role> {
        if self.model.kind() == Kind::Renaissance {
            return match self.lcd_piece() {
                0x3e => Some(Role::Queen),
                0x3f => Some(Role::Rook),
                0x36 => Some(Role::Bishop),
                0x7c => Some(Role::Knight),
                _ => None,
            };
        }
        let buttons = self.last_buttons?;
        let lit = |column: usize| buttons.duty(0, column) > LIT || buttons.duty(1, column) > LIT;
        let columns: [(usize, Role); 4] = if self.model.kind() == Kind::Turbo {
            [
                (5, Role::Queen),
                (3, Role::Rook),
                (4, Role::Bishop),
                (6, Role::Knight),
            ]
        } else {
            [
                (5, Role::Queen),
                (4, Role::Rook),
                (6, Role::Bishop),
                (2, Role::Knight),
            ]
        };
        columns
            .into_iter()
            .find(|&(c, _)| lit(c))
            .map(|(_, role)| role)
    }

    /// The Renaissance's announcements (a mate it sees…) are cleared with Normal (Ronco's
    /// interface).
    fn between_looks(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model.kind() == Kind::Renaissance && self.lcd_digits()[0] == 0x04 {
            self.run(1.5, stop)?;
            self.press(Key::Normal, 1.0, stop)?;
        }
        Ok(())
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
    fn compact(&mut self) {
        if let Some(slot) = &mut self.core.board.slot {
            slot.compact();
        }
    }

    /// The other side's move; a promotion's piece key pressed between lifting the pawn and
    /// putting it down (Ronco's interfaces).
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (Some(role), Some(from)) = (m.promotion(), m.from()) else {
            return r65c02::play(self, position, m, stop);
        };
        let to = m.to();
        if self.model.magnets() {
            self.set_square(from, false, FINGER, stop)?;
            self.press(Key::of_role(role), FINGER, stop)?;
            if m.is_capture() {
                self.set_square(to, false, PAUSE, stop)?;
            }
            self.set_square(to, true, FINGER, stop)
        } else {
            self.press_square(from, FINGER, stop)?;
            self.run(PAUSE, stop)?;
            self.press(Key::of_role(role), FINGER, stop)?;
            self.press_square(to, FINGER, stop)
        }
    }

    /// Play: the machine plays White from the starting position, the board turned around so
    /// that its pieces are at the top (Ronco's interfaces).
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.turned = true;
        self.press(Key::Play, 1.0, stop)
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

/// The machine switched on, its game new and set to `level` (Ronco's interfaces: some seconds
/// to wake, New Game, the level set if it is not the first).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(8.0, stop)?;
    m.go();
    m.press(Key::NewGame, 1.0, stop)?;
    m.run(1.5, stop)?;
    if m.core.board.slot.is_some() || level != m.model.first_level() {
        m.set_level(level, stop)?;
    }
    m.run(LOOK, stop)?;
    Ok(m)
}

/// Analyst B needs the Renaissance (OSA 1.5) to open as White. The
/// other modules use Galileo (OSA 1.4). The host ROM comes first.
pub(crate) fn module_engine(
    module: Module,
    set: &str,
    rom: &[u8],
    extension: Option<&[u8]>,
) -> Option<Box<dyn Engine>> {
    let (host, chips) = rom.split_at_checked(0x8000)?;
    let model = if set == "osa_analystb" {
        Model::Renaissance
    } else {
        Model::Galileo
    };
    let mut fresh = Machine::with_module(model, host, module, chips)?;
    if let Some(data) = extension {
        fresh.core.board.slot.as_mut()?.insert(data);
    }
    Some(Box::new(Leonardo {
        name: crate::rom::engine_name(set)?,
        fresh,
        level: "e1".to_owned(),
        follower: Follower::default(),
    }))
}

/// A Leonardo, Galileo, Renaissance or Turbo S-24K playing the side to move, kept in step with
/// the game.
#[derive(Clone, Debug)]
pub struct Leonardo {
    name: &'static str,
    fresh: Machine,
    level: String,
    follower: Follower<Machine>,
}

impl Leonardo {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: a square of the level
    /// chart, `a1` to `d8` (`a3` plays 5 s a move).
    pub fn new(model: Model, set: &[u8], level: &str) -> Leonardo {
        let level = match level_of(level, 4) {
            Some(_) => level.trim().to_ascii_lowercase(),
            None => model.first_level().to_string(),
        };
        Leonardo {
            name: model.name(),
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
        let m = self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )?;
        position.is_legal(m).then_some(m)
    }
}

impl Engine for Leonardo {
    fn name(&self) -> &str {
        self.name
    }

    /// `Level`: a square of the level chart, `a1` to `d8`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") || level_of(value, self.fresh.columns()).is_none() {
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
