//! The Chess-Master (1984) and Chess-Master Diamond (1987) of VEB Mikroelektronik "Karl Marx"
//! Erfurt, Rüdiger Worbs and Dieter Schultze's programs on a U880 (the GDR's Z80). The hardware
//! follows MAME's drivers (`src/mame/ddr/chessmst.cpp`, `chessmstdm.cpp`, BSD-3-Clause,
//! copyright Sandro Ronco, hap):
//!
//! - two Z80 PIOs: the first drives the LEDs (port A, inverted) and the speaker, the second
//!   selects the board's files and the keys' line (port B) and reads them (port A, a low bit
//!   per piece on the Chess-Master, the bits inverted on the Diamond);
//! - a board of 64 Hall sensors that see the pieces (magnets), a LED on each square;
//! - the Chess-Master: a U880 at 4 MHz (2.46 MHz on the first model, its program in ten 1 KB
//!   ROMs), 10 KB of ROM, 2 KB of RAM at `$3400`, no periodic interrupt (the first PIO's
//!   interrupt is the HALT key's);
//! - the Diamond: a U880 at 4 MHz, 16 KB of ROM, 3 KB of RAM at `$8000`, a module slot for
//!   PM10 or PM11, a 4-digit 16-segment display fed through 4015 shift registers, and a 555 at 500 Hz
//!   on the second PIO's strobe B: its interrupt, through the daisy chain, is the program's time
//!   base. An access to `$9Cxx` resets the CPU (until the MONITOR key is let go).
//!
//! The ROMs are the user's own (`engines/retro/chessmst.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Bitboard, Chess, File, Move, Rank, Role, Square};

use crate::bus8::{Io80, Map, Memory, Pins80};
use crate::cpu::z80;
pub use crate::follow::Halt;
use crate::run80::{Line, Lit, Memories, Sampler, Signal, Timebase};
use crate::z80pio::Z80Pio;

/// The machines of these drivers, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// Chess-Master (model G-5003-501), 1984: two ROMs, 4 MHz.
    ChessMaster,
    /// Chess-Master (model G-5003-500): ten ROMs, 2.46 MHz.
    ChessMasterA,
    /// Chess-Master Diamond (G-5004-500), 1987.
    Diamond,
}

impl Model {
    pub const ALL: [Model; 3] = [Model::ChessMasterA, Model::ChessMaster, Model::Diamond];

    /// The MAME set, the name on the card (`chessmst.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::ChessMaster => "chessmst",
            Model::ChessMasterA => "chessmsta",
            Model::Diamond => "chessmstdm",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::ChessMaster => "Chess-Master 1984",
            Model::ChessMasterA => "Chess-Master G-5003-500 1984",
            Model::Diamond => "Chess-Master Diamond 1987",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The CPU clock.
    pub fn clock(self) -> u32 {
        match self {
            Model::ChessMasterA => 2_457_600,
            _ => 4_000_000,
        }
    }

    /// The ROM from `$0000`, 16 KB, from the set's ROM (`rom::load_set`): its files in a row.
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x4000]> {
        crate::r65c02::image(&[(0, set)])
    }
}

/// The keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    // The Chess-Master's: each also a number (0 to 7) and some a piece.
    /// New Game, 0, Pawn.
    NewGame,
    /// Level, 1, Knight.
    Level,
    /// Color, 2, Bishop.
    Color,
    /// Board, 3, Rook.
    Board,
    /// Self Play, 4, Queen.
    SelfPlay,
    /// Referee, 5, King.
    Referee,
    /// Random, 6.
    Random,
    /// Hint, 7.
    Hint,
    /// Halt (the first PIO's strobe A).
    Halt,
    // The Diamond's.
    MoveFore,
    MoveBack,
    DiamondBoard,
    /// Match, Time.
    Match,
    /// Parameter, Information.
    Parameter,
    /// Selection, Dialogue.
    Selection,
    /// Function, Notation.
    Function,
    Enter,
    Monitor,
    View,
}

impl Key {
    /// The Chess-Master's number key `n` (0 to 7).
    pub fn number(n: u8) -> Key {
        [
            Key::NewGame,
            Key::Level,
            Key::Color,
            Key::Board,
            Key::SelfPlay,
            Key::Referee,
            Key::Random,
            Key::Hint,
        ][usize::from(n & 7)]
    }

    /// The key's line (0 the main keys, 1 the others) and bit.
    fn line_bit(self) -> (usize, u8) {
        match self {
            Key::NewGame => (0, 0x80),
            Key::Level => (0, 0x40),
            Key::Color => (0, 0x20),
            Key::Board => (0, 0x10),
            Key::SelfPlay => (0, 0x08),
            Key::Referee => (0, 0x04),
            Key::Random => (0, 0x02),
            Key::Hint => (0, 0x01),
            Key::Halt => (1, 0x01),
            Key::MoveFore => (0, 0x01),
            Key::MoveBack => (0, 0x02),
            Key::DiamondBoard => (0, 0x04),
            Key::Match => (0, 0x08),
            Key::Parameter => (0, 0x10),
            Key::Selection => (0, 0x20),
            Key::Function => (0, 0x40),
            Key::Enter => (0, 0x80),
            Key::Monitor => (1, 0x01),
            Key::View => (1, 0x02),
        }
    }
}

/// The board's pieces seen by the sensors, the keys and the lamps, as both machines have them.
#[derive(Clone, Debug)]
struct Panel {
    /// Each file's occupied squares: bit n for rank n + 1.
    files: [u8; 8],
    keys: [u8; 2],
    /// The board's LEDs: a row a file, a column a rank.
    leds: Sampler,
    /// The Diamond's digits: a row a digit, a column a segment.
    digits: Sampler,
}

impl Default for Panel {
    /// The pieces at the start: the first two ranks and the last two of every file.
    fn default() -> Self {
        Panel {
            files: [0xc3; 8],
            keys: [0; 2],
            leds: Sampler::default(),
            digits: Sampler::default(),
        }
    }
}

impl Panel {
    /// The occupied squares of the selected files (bit n for file n): bit n for rank n + 1.
    #[inline]
    fn selected(&self, mux: u8) -> u8 {
        let mut data = 0;
        let mut files = mux;
        while files != 0 {
            let file = files.trailing_zeros() as usize & 7;
            files &= files - 1;
            data |= self.files[file];
        }
        data
    }
}

// ---- The Chess-Master ----

/// The Chess-Master's board: two PIOs.
#[derive(Clone)]
struct CmIo {
    pio: [Z80Pio; 2],
    /// The lines selected: the files (bits 0 to 7), the keys (bit 8), the side LEDs (8, 9).
    matrix: u16,
    led_data: [u8; 2],
    int: bool,
    panel: Panel,
}

impl CmIo {
    /// The second PIO's port A: a low bit per piece of the selected files; the keys high.
    fn pio2_a(&self) -> u8 {
        let mut data = !self.panel.selected(self.matrix as u8);
        if self.matrix & 0x100 != 0 {
            data &= self.panel.keys[0];
        }
        data
    }

    fn pins(&mut self, chip: usize, port: usize, data: u8) {
        match (chip, port) {
            (0, 0) => self.led_data[0] = !data,
            (0, _) => {
                self.matrix = (self.matrix & 0xff) | u16::from(data & 3) << 8;
                self.led_data[1] = !data >> 1 & 6;
            }
            (_, 1) => self.matrix = (self.matrix & !0xff) | u16::from(data),
            _ => {}
        }
    }

    /// What serves each page (A15 ignored): the ROM at `$0000`, the RAM at `$3400`.
    fn map() -> Map {
        let mut map = Map::new().window(0x0000..0x2800, 0);
        for base in [0, 0x8000] {
            map = map.rom(base..base + 0x2800, 0, u32::MAX).ram(
                base + 0x3400..base + 0x3c00,
                0,
                u32::MAX,
            );
        }
        map
    }
}

impl Io80 for CmIo {
    fn input(&mut self, _pins: &mut Pins80, port: u16) -> u8 {
        let offset = (port & 3) as u8;
        match port & 0x0c {
            0x04 => self.pio[0].read(offset, 0xff),
            0x08 => {
                let input = if offset & 1 == 0 { self.pio2_a() } else { 0xff };
                self.pio[1].read(offset, input)
            }
            _ => 0xff,
        }
    }

    fn output(&mut self, _pins: &mut Pins80, port: u16, value: u8) {
        let chip = match port & 0x0c {
            0x04 => 0,
            0x08 => 1,
            _ => return,
        };
        if let Some((p, data)) = self.pio[chip].write((port & 3) as u8, value) {
            self.pins(chip, p, data);
        }
    }

    /// The CPU takes the interrupt: the PIO gives its vector, and the line is down.
    fn interrupt_ack(&mut self) -> u8 {
        self.int = false;
        self.pio[0].acknowledge()
    }

    fn reti(&mut self) {
        self.pio[0].reti();
    }

    fn sample(&mut self) {
        let leds = self.led_data[0] | self.led_data[1];
        self.panel.leds.sample(self.matrix & 0xff, u32::from(leds));
    }

    fn take_int(&mut self) -> Option<bool> {
        let int = self.pio[0].int();
        (int != self.int).then(|| {
            self.int = int;
            int
        })
    }
}

// ---- The Diamond ----

/// The Diamond's board: two PIOs, the digits' shift registers.
#[derive(Clone)]
struct DmIo {
    module: Option<Arc<[u8]>>,
    pio: [Z80Pio; 2],
    /// The files selected (bits 0 to 7), the keys (bit 8).
    matrix: u16,
    led_data: u8,
    /// The 4015s' 16 bits, the digits selected.
    digit_data: u16,
    digit_select: u8,
    /// `$9Cxx` was read or written: the CPU is held in reset.
    reset: bool,
    int: bool,
    panel: Panel,
}

impl DmIo {
    /// The second PIO's port A: the selected files' pieces and the keys, inverted.
    fn pio2_a(&self) -> u8 {
        let mut data = self.panel.selected(self.matrix as u8);
        if self.matrix & 0x100 != 0 {
            data |= self.panel.keys[0];
        }
        !data
    }

    fn pins(&mut self, chip: usize, port: usize, data: u8) {
        match (chip, port) {
            (0, 0) => self.led_data = !data,
            (0, _) => self.matrix = (self.matrix & 0xff) | u16::from(data & 4) << 6,
            (_, 1) => self.matrix = (self.matrix & !0xff) | u16::from(data),
            _ => {}
        }
    }

    /// The segments the 4015s drive, in MAME's order.
    fn segments(&self) -> u32 {
        let d = self.digit_data;
        const ORDER: [u8; 16] = [0, 4, 9, 7, 15, 11, 6, 8, 13, 2, 1, 14, 10, 12, 5, 3];
        let mut out = 0u32;
        for (bit, &from) in ORDER.iter().enumerate() {
            out |= u32::from(d >> from & 1) << bit;
        }
        out
    }

    /// What serves each page: the ROM at `$0000`, the RAM at `$8000`.
    fn map() -> Map {
        Map::new()
            .window(0x0000..0x4000, 0)
            .ram(0x8000..0x8c00, 0, u32::MAX)
    }
}

impl Io80 for DmIo {
    /// `$9Cxx` holds the CPU in reset.
    fn read(&mut self, _memory: &mut Memory<'_>, _pins: &mut Pins80, address: u16) -> u8 {
        if (0x9c00..=0x9fff).contains(&address) {
            self.reset = true;
        }
        if let Some(byte) = self
            .module
            .as_ref()
            .and_then(|rom| rom.get(usize::from(address.wrapping_sub(0x4000))))
        {
            return *byte;
        }
        0xff
    }

    fn write(&mut self, _memory: &mut Memory<'_>, _pins: &mut Pins80, address: u16, _value: u8) {
        if (0x9c00..=0x9fff).contains(&address) {
            self.reset = true;
        }
    }

    fn input(&mut self, _pins: &mut Pins80, port: u16) -> u8 {
        let offset = (port & 3) as u8;
        match port & 0x0c {
            0x04 => {
                let input = if offset & 1 == 1 {
                    self.panel.keys[1]
                } else {
                    0xff
                };
                self.pio[0].read(offset, input)
            }
            0x08 => {
                let input = if offset & 1 == 0 { self.pio2_a() } else { 0xff };
                self.pio[1].read(offset, input)
            }
            _ => 0xff,
        }
    }

    fn output(&mut self, _pins: &mut Pins80, port: u16, value: u8) {
        if port & 0x4c == 0x4c {
            self.digit_data = self.digit_data << 4 | u16::from(value & 0x0f);
            self.digit_select = value >> 4;
            return;
        }
        let chip = match port & 0x0c {
            0x04 => 0,
            0x08 => 1,
            _ => return,
        };
        if let Some((p, data)) = self.pio[chip].write((port & 3) as u8, value) {
            self.pins(chip, p, data);
        }
    }

    /// The CPU takes the interrupt: the PIO gives its vector, and the line is down.
    fn interrupt_ack(&mut self) -> u8 {
        self.int = false;
        self.pio[1].acknowledge()
    }

    fn reti(&mut self) {
        self.pio[1].reti();
    }

    fn sample(&mut self) {
        self.panel
            .leds
            .sample(self.matrix & 0xff, u32::from(self.led_data));
        self.panel
            .digits
            .sample(u16::from(self.digit_select), self.segments());
    }

    /// The 555 on strobe B; the program's selection written again (MAME's workaround: the
    /// port is ready for the next strobe).
    fn signal(&mut self, high: bool) {
        self.pio[1].strobe(1, high, 0xff);
        let matrix = self.matrix as u8;
        self.pio[1].write(1, matrix);
    }

    fn take_int(&mut self) -> Option<bool> {
        let int = self.pio[1].int();
        (int != self.int).then(|| {
            self.int = int;
            int
        })
    }
}

/// A Z80 and its board.
#[derive(Clone)]
struct Run<B> {
    cpu: z80::Cpu,
    memories: Memories,
    io: B,
    time: Timebase,
}

impl<B: Io80> Run<B> {
    fn new(memories: Memories, io: B, time: Timebase) -> Box<Run<B>> {
        Box::new(Run {
            cpu: z80::Cpu::new(),
            memories,
            io,
            time,
        })
    }

    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let mut bus = self.memories.bus(&mut self.io);
        self.time.run(&mut self.cpu, &mut bus, seconds, stop)
    }
}

/// The machine's board, of its model's kind.
#[derive(Clone)]
enum Hardware {
    ChessMaster(Box<Run<CmIo>>),
    Diamond(Box<Run<DmIo>>),
}

macro_rules! with_run {
    ($hw:expr, $run:ident => $body:expr) => {
        match $hw {
            Hardware::ChessMaster($run) => $body,
            Hardware::Diamond($run) => $body,
        }
    };
}

/// A Chess-Master, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    hw: Hardware,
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
    /// The machine switched on, from its set's ROM (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let rom = model.image(set);
        let clock = model.clock();
        let hw = match model {
            Model::Diamond => Hardware::Diamond(Run::new(
                Memories::new(DmIo::map(), rom, vec![0; 0xc00]),
                DmIo {
                    module: None,
                    pio: [Z80Pio::new(); 2],
                    matrix: 0,
                    led_data: 0,
                    digit_data: 0,
                    digit_select: 0,
                    reset: false,
                    int: false,
                    panel: Panel::default(),
                },
                // The 555: 500 Hz, high half the time.
                Timebase::new(
                    clock,
                    Some(Signal::new(Line::Board, clock, 500, clock / 1000)),
                ),
            )),
            _ => Hardware::ChessMaster(Run::new(
                Memories::new(CmIo::map(), rom, vec![0; 0x800]),
                CmIo {
                    pio: [Z80Pio::new(); 2],
                    matrix: 0,
                    led_data: [0; 2],
                    int: false,
                    panel: Panel::default(),
                },
                Timebase::new(clock, None),
            )),
        };
        Machine { model, hw }
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        with_run!(&self.hw, r => r.time.seconds())
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        with_run!(&mut self.hw, r => r.run(seconds, stop))?;
        if let Hardware::Diamond(r) = &mut self.hw
            && r.io.reset
        {
            // Held in reset: the program starts again once MONITOR is let go.
            r.io.reset = false;
            r.cpu.reset();
            r.io.digit_data = 0;
        }
        Ok(())
    }

    fn panel(&mut self) -> &mut Panel {
        with_run!(&mut self.hw, r => &mut r.io.panel)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (line, bit) = key.line_bit();
        self.panel().keys[line & 1] |= bit;
        if key == Key::Halt {
            self.halt_strobe(true);
        }
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.panel().keys[line & 1] &= !bit;
        if key == Key::Halt {
            self.halt_strobe(false);
        }
        self.run(seconds / 3.0, stop)
    }

    /// The Chess-Master's HALT key on the first PIO's strobe A.
    fn halt_strobe(&mut self, down: bool) {
        if let Hardware::ChessMaster(r) = &mut self.hw {
            r.io.pio[0].strobe(0, down, 0xff);
            if let Some(level) = r.io.take_int() {
                if level {
                    r.cpu.hold_irq();
                } else {
                    r.cpu.set_irq(false);
                }
            }
        }
    }

    /// Lifts the piece on `square` (or puts one there), then waits `seconds`.
    pub fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let file = &mut self.panel().files[usize::from(square.file())];
        let bit = 1 << u32::from(square.rank());
        if occupied {
            *file |= bit;
        } else {
            *file &= !bit;
        }
        self.run(seconds, stop)
    }

    /// The board's LEDs lit over the look since the last call: the square a piece goes to is
    /// lit dimly (an eighth of the time of the piece's).
    pub fn leds(&mut self) -> Bitboard {
        let lit: Lit = self.panel().leds.take(500, 16);
        let mut squares = Bitboard::EMPTY;
        for file in 0..8u32 {
            let ranks = lit.row(file as usize);
            for rank in 0..8u32 {
                if ranks & (1 << rank) != 0 {
                    squares.add(Square::from_coords(File::new(file), Rank::new(rank)));
                }
            }
        }
        squares
    }

    /// The Diamond's four digits over the look since the last call, left to right, as
    /// 16-segment patterns in MAME's order (bit 16 the dot).
    pub fn display(&mut self) -> [u32; 4] {
        let lit: Lit = self.panel().digits.take(50, 4);
        std::array::from_fn(|digit| lit.row(digit))
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::r65c02::{self, FINGER, Sensory};

/// The Diamond's digits 0 to 9, as Ronco's interface reads its levels.
const LEVEL_DIGITS: [u32; 10] = [
    0x00ff, 0x400c, 0x0377, 0x023f, 0x038c, 0x03bb, 0x03fb, 0x020f, 0x03ff, 0x03bf,
];

/// A level of the table: the Chess-Master's 0 to 7, the Diamond's 0 to 9.
fn level_number(model: Model, level: &str) -> Option<u8> {
    let n: u8 = level.trim().parse().ok()?;
    let highest = if model == Model::Diamond { 9 } else { 7 };
    (n <= highest).then_some(n)
}

impl Machine {
    /// Sets the level as Ronco's interfaces do: on the Chess-Master, Level and the level's
    /// number; on the Diamond, Parameter, Enter, Move Fore until the first digit shows it,
    /// Monitor. Whether it was shown (the Chess-Master always).
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        let Some(n) = level_number(self.model, level) else {
            return Ok(false);
        };
        if self.model != Model::Diamond {
            self.press(Key::Level, 1.0, stop)?;
            self.press(Key::number(n), 1.0, stop)?;
            return Ok(true);
        }
        self.press(Key::Parameter, 0.5, stop)?;
        self.press(Key::Enter, 0.5, stop)?;
        let mut shown = false;
        for _ in 0..12 {
            self.display();
            self.run(0.25, stop)?;
            if self.display()[0] & 0xffff == LEVEL_DIGITS[usize::from(n)] {
                shown = true;
                break;
            }
            self.press(Key::MoveFore, 0.5, stop)?;
        }
        self.press(Key::Monitor, 0.5, stop)?;
        Ok(shown)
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
        true
    }

    fn press_square(
        &mut self,
        _square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.run(seconds, stop)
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

    /// The Chess-Master takes a queen only; the Diamond's piece is chosen with Move Fore (from
    /// the queen: rook, bishop, knight), then Enter (Ronco's interface).
    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model != Model::Diamond {
            return if role == Role::Queen {
                Ok(())
            } else {
                Err(Halt::Stopped)
            };
        }
        let right = match role {
            Role::Rook => 1,
            Role::Bishop => 2,
            Role::Knight => 3,
            _ => 0,
        };
        for _ in 0..right {
            self.press(Key::MoveFore, FINGER, stop)?;
        }
        self.press(Key::Enter, FINGER, stop)
    }

    fn look(&mut self) -> Bitboard {
        self.leds()
    }

    /// The square a piece goes to flashes about once a second.
    fn look_time(&self) -> f64 {
        1.0
    }

    /// The Diamond's own promotion: the pawn lifted from its square, Enter, the new piece put
    /// down (Ronco's interface).
    fn after_promotion(&mut self, to: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model != Model::Diamond {
            return Ok(());
        }
        self.set_square(to, false, FINGER, stop)?;
        self.press(Key::Enter, FINGER, stop)?;
        self.set_square(to, true, FINGER, stop)
    }

    /// The Diamond shows its promotion's piece on the first digit; the Chess-Master promotes
    /// to a queen.
    fn promotion(&mut self, _to: Square) -> Option<Role> {
        if self.model != Model::Diamond {
            return Some(Role::Queen);
        }
        match self.display()[0] & 0xffff {
            0xf730 => Some(Role::Queen),
            0x93b4 => Some(Role::Rook),
            0xd432 => Some(Role::Bishop),
            0x91bf => Some(Role::Knight),
            _ => None,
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

    /// The machine plays White (Ronco's interfaces): Color on the Chess-Master, Enter on the
    /// Diamond.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = if self.model == Model::Diamond {
            Key::Enter
        } else {
            Key::Color
        };
        self.press(key, FINGER, stop)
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

/// The machine switched on and set to `level` (Ronco's interfaces: New Game on the
/// Chess-Master, a second, the level).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    if m.model != Model::Diamond {
        m.press(Key::NewGame, 1.0, stop)?;
        m.run(1.0, stop)?;
    }
    m.set_level(level, stop)?;
    m.run(0.5, stop)?;
    Ok(m)
}

/// A Chess-Master playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct ChessMaster {
    model: Model,
    fresh: Machine,
    level: String,
    follower: Follower<Machine>,
}

impl ChessMaster {
    pub(crate) fn with_module(mut self, data: &[u8]) -> Self {
        if let Hardware::Diamond(r) = &mut self.fresh.hw {
            r.io.module = Some(Arc::from(data));
        }
        self
    }

    /// The machine from its set's ROM (`rom::load_set`), at `level`: `0` (the quickest) to `7`
    /// on the Chess-Master, `9` on the Diamond.
    pub fn new(model: Model, set: &[u8], level: &str) -> ChessMaster {
        let n = level_number(model, level).unwrap_or(if model == Model::Diamond { 1 } else { 0 });
        ChessMaster {
            model,
            fresh: Machine::new(model, set),
            level: n.to_string(),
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

impl Engine for ChessMaster {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `0` to `7` on the Chess-Master, `0` to `9` on the Diamond.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(n) = level_number(self.model, value) {
            let level = n.to_string();
            if level != self.level {
                self.level = level;
                self.follower.clear();
            }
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
