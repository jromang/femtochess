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

mod play;

use std::collections::VecDeque;
use std::sync::Arc;

use shakmaty::{Role, Square};

use crate::cpu::bus8::{Io63, Map};
use crate::cpu::hd6301::{Cpu, Variant};
use crate::cpu::run::hitachi::{Core, Memories};
use crate::devices::board::{Buttons, Magnets};
use crate::devices::leds::{Duty, LedMatrix};
use crate::follow::Clocked;
pub use crate::follow::Halt;
pub use crate::machines::saitek::osa::Module;
use crate::machines::saitek::osa::Slot;
use crate::models::Catalogued;
use crate::rom::VerifiedSet;

models! {
    /// The machines of these drivers, by their MAME set.
    pub enum Model {
        /// Leonardo, program version 1.4 (OSA 1.4).
        Leonardo = "leonardo",
        /// Leonardo 1.2.
        LeonardoV12 = "leonardoa",
        /// Leonardo 1.0.
        LeonardoV10 = "leonardob",
        /// Galileo: the Leonardo 1.4 in a new case.
        Galileo = "galileo",
        Renaissance = "renaissa",
        RenaissanceB = "renaissaa",
        RenaissanceC = "renaissab",
        TurboS24k = "turbos24k",
    }
}

/// The three kinds of hardware.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Leonardo,
    Renaissance,
    Turbo,
}

impl Model {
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
            crate::image::placed(&[(0x4000, set)])
        } else {
            crate::image::placed(&[(0, set)])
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

/// What a set holds: a machine's program, or a module's after that of the machine it plays in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    Alone(Model),
    With { host: Model, module: Module },
}

/// The host's program in a module's set: its first 32 KB.
const HOST_ROM: usize = 0x8000;

impl Catalogued for Host {
    const SETS: &'static [&'static str] = &concat::<31>(Model::SETS, Module::SETS);

    fn of_set(set: &str) -> Option<Host> {
        if let Some(module) = Module::of_set(set) {
            // Analyst B needs the Renaissance (OSA 1.5) to open as White. The other modules use
            // the Galileo (OSA 1.4).
            let host = if set == "osa_analystb" {
                Model::Renaissance
            } else {
                Model::Galileo
            };
            return Some(Host::With { host, module });
        }
        Model::of_set(set).map(Host::Alone)
    }
}

/// `a` then `b`, `N` sets in all.
const fn concat<const N: usize>(a: &[&'static str], b: &[&'static str]) -> [&'static str; N] {
    assert!(a.len() + b.len() == N, "N should count the sets of both");
    let mut sets = [""; N];
    let mut i = 0;
    while i < N {
        sets[i] = if i < a.len() { a[i] } else { b[i - a.len()] };
        i += 1;
    }
    sets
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
    pressed: Buttons,
    pieces: Magnets,
    magnets: bool,
    /// The board's LEDs (rows 0 to 8) and the button LEDs (rows 0 and 1: MAME's 8 and 9).
    lamps: LedMatrix<256>,
    buttons: LedMatrix<256>,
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
                self.lamps.drive(
                    self.now,
                    u32::from((1u16 << (self.mux & 0x0f)) & 0x1ff),
                    u32::from(data),
                );
                let data = (u16::from(self.mux) >> 2 & 0x38) | u16::from(self.led_data[1]);
                self.buttons.drive(self.now, 1, u32::from(data));
            }
            _ => {
                self.lamps.drive(
                    self.now,
                    u32::from((1u16 << (self.mux & 0x0f)) & 0xff),
                    u32::from(self.led_data[0]),
                );
                let data = (u16::from(self.mux) << 2 & 0x300) | u16::from(self.led_data[1]);
                self.buttons
                    .drive(self.now, 1 << (self.mux >> 5 & 1), u32::from(data));
            }
        }
    }

    /// The pieces (or the pressed square) of the selected file: bit n for the rank n + 1.
    fn file(&self) -> u8 {
        let file = self.mux & 0x0f;
        if file >= 8 {
            return 0;
        }
        if self.magnets {
            self.pieces.file(file)
        } else {
            self.pressed.file(file)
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
        self.pressed.next_event().min(self.serial.next_event())
    }

    fn service(&mut self, cpu: &mut Cpu, now: u64) {
        self.pressed.advance(now);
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
    /// The button LEDs at the last look.
    last_buttons: Option<Duty<256>>,
    /// The board is turned around: the machine plays White from the top.
    turned: bool,
}

debug_by_time!(Machine);

impl Machine {
    /// The machine switched on for the first time (its memory blank), its pieces in the
    /// starting position, from its set's ROM (`rom::load_set`), and with it the module's chips.
    pub fn new(host: Host, set: &VerifiedSet) -> Machine {
        match host {
            Host::Alone(model) => Machine::on(model, set.bytes()),
            Host::With { host, module } => {
                let (rom, chips) = set.bytes().split_at(HOST_ROM);
                Machine::on(host, rom).expanded(module, chips)
            }
        }
    }

    fn on(model: Model, rom: &[u8]) -> Machine {
        let kind = model.kind();
        let clock = model.crystal() / 4;
        let io = Io {
            kind,
            mux: 0,
            led_data: [0; 2],
            keys: idle_keys(kind),
            pressed: Buttons::default(),
            pieces: Magnets::start(),
            magnets: model.magnets(),
            lamps: LedMatrix::new(16),
            buttons: LedMatrix::new(16),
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
            rom: model.image(rom),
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
            last_buttons: None,
            turned: false,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// Fit a parallel expansion at power-on, its chips ordered as in MAME.
    fn expanded(mut self, module: Module, chips: &[u8]) -> Machine {
        let slot = Slot::new(module, chips, self.core.clock());
        self.core.board.slot = Some(Box::new(slot));
        self
    }

    /// The machine of the set `host` with the module of the set `module`, whose own host's program
    /// stays unused; `None` if they do not go together.
    pub fn with_module(host: &VerifiedSet, module: &VerifiedSet) -> Option<Machine> {
        let (model, fitted) = (Model::of_set(host.set())?, Module::of_set(module.set())?);
        // Leonardo 1.0 needs the EPROM upgrade to set Brute Force levels.
        if model == Model::TurboS24k
            || (model == Model::LeonardoV10 && fitted == Module::BruteForce)
        {
            return None;
        }
        let chips = &module.bytes()[HOST_ROM..];
        Some(Machine::on(model, host.bytes()).expanded(fitted, chips))
    }

    /// Module RTS pulses since power-on.
    pub fn module_requests(&self) -> u64 {
        self.core
            .board
            .slot
            .as_ref()
            .map_or(0, |slot| slot.requests())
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
        let (now, delay) = (self.core.cycles(), self.core.cycles_in(PRESSED));
        self.core.board.pressed.press(square, now, delay);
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
        self.core.board.pieces.set(square, occupied);
        self.run(seconds, stop)
    }

    /// The board's LEDs since the last look: on the Leonardo, the Galileo and the Turbo S-24K
    /// row n has the n-th file's LED in column 0 (1 its other colour) and the n-th rank's in
    /// column 2 (3); on the Renaissance row and column are the corners' file and rank, 0 to 8.
    pub fn leds(&mut self) -> Duty<256> {
        self.leds_and_buttons().0
    }

    /// The board's LEDs and the button LEDs (rows 0 and 1, MAME's 8 and 9) since the last look.
    pub fn leds_and_buttons(&mut self) -> (Duty<256>, Duty<256>) {
        let now = self.core.cycles();
        let board = &mut self.core.board;
        (board.lamps.look(now), board.buttons.look(now))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_module_goes_only_in_the_machines_that_can_play_it() {
        let module = VerifiedSet::blank("osa_bforce");
        for (host, fits) in [
            (Model::TurboS24k, false),
            (Model::LeonardoV10, false),
            (Model::Leonardo, true),
        ] {
            let host = VerifiedSet::blank(host.set());
            assert_eq!(
                Machine::with_module(&host, &module).is_some(),
                fits,
                "{host:?}"
            );
        }
        assert!(Machine::with_module(&module, &module).is_none());
    }
}
