//! Novag's chess computers by David Kittinger on a 6502: Super Sensor IV (1981), Constellation
//! (1983), Constellation 3.6 MHz (1984, and 1986 with the Quattro's program), Constellation
//! Quattro (1986) and Super Constellation (1984). The hardware follows MAME's driver
//! (`src/mame/novag/const.cpp`, BSD-3-Clause, copyright hap, thanks to Berger); the models
//! differ in their CPU, clock, memory and IRQ ([`Model`]):
//!
//! - a 6502 (NMOS, or a CMOS 65C02 for the later ones), the program's ROM at the top of memory;
//! - an IRQ every 0x2000 cycles (about 244 to 488 times a second), held a few µs;
//! - a pressure-sensory board: a pressed square reads as pressed for a moment, whatever stands
//!   on it; the program selects ranks with the mux byte and reads a low bit per pressed square;
//! - sixteen keys read through the same mux, two per mux bit;
//! - 24 LEDs, multiplexed: three rows chosen by the control byte, eight columns by the mux. The
//!   first row holds the status LEDs (the promotion pieces among them), the second the ranks
//!   beside the board, the third the files below it.
//!
//! The ROMs are the user's own (`engines/retro/supercon.zip`… on the card), never in this
//! repository.

use std::sync::Arc;

use crate::bus65::{self, Cpu65, Io65, Mem, Memory};
use crate::m6502;
use crate::opponent::{Program, number_in};
use crate::rom::VerifiedSet;
use shakmaty::{File, Rank, Square};

pub use crate::follow::Halt;

/// Cycles between two IRQs, on every model.
const TICK: u64 = 0x2000;

models! {
    /// The machines of this family, by their MAME set.
    pub enum Model {
        SuperSensor4 = "ssensor4",
        Constellation = "const",
        Constellation36 = "const36",
        /// The Constellation 3.6 MHz of 1986: the Quattro's program on an R65C02 at 3.6 MHz.
        Constellation36a = "const36a",
        Quattro = "constq",
        SuperConstellation = "supercon",
    }
}

/// The CPU a model has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Chip {
    /// An NMOS 6502.
    Nmos,
    /// GTE's G65SC02: a CMOS 65C02 without Rockwell's bit instructions.
    Cmos,
    /// A Rockwell R65C02.
    Rockwell,
}

impl Model {
    fn chip(self) -> Chip {
        match self {
            Model::Constellation36 => Chip::Cmos,
            Model::Constellation36a | Model::Quattro => Chip::Rockwell,
            _ => Chip::Nmos,
        }
    }

    /// The CPU clock.
    pub fn clock(self) -> u64 {
        match self {
            Model::SuperSensor4 | Model::Constellation => 2_000_000,
            Model::Constellation36 | Model::Constellation36a => 3_600_000,
            Model::Quattro | Model::SuperConstellation => 4_000_000,
        }
    }

    /// Cycles the IRQ line is held.
    fn pulse(self) -> u64 {
        let nanoseconds = match self {
            Model::SuperSensor4 => 39_000,
            Model::SuperConstellation => 10_200,
            _ => 17_200,
        };
        self.clock() * nanoseconds / 1_000_000_000
    }

    /// How long a pressed square reads pressed (MAME's sensor board delay), in cycles.
    fn pressed(self) -> u64 {
        let ms = match self {
            Model::SuperSensor4 | Model::Constellation => 250,
            _ => 200,
        };
        self.clock() * ms / 1000
    }

    fn ram(self) -> usize {
        match self {
            Model::SuperSensor4 => 0x400,
            Model::SuperConstellation => 0x1000,
            _ => 0x800,
        }
    }

    /// Where the program reads its keys (and writes the mux) and its board (and writes the
    /// control byte).
    fn ports(self) -> (u16, u16) {
        match self {
            Model::SuperConstellation => (0x1e00, 0x1f00),
            _ => (0x6000, 0x8000),
        }
    }

    /// Where its ROM starts.
    fn rom_start(self) -> u16 {
        match self {
            Model::SuperSensor4 => 0xe000,
            Model::Constellation => 0xa000,
            Model::Constellation36 | Model::Constellation36a | Model::Quattro => 0xc000,
            Model::SuperConstellation => 0x2000,
        }
    }

    /// The 64 KB its addresses read, from its set's ROMs in order (`rom::load_set`).
    fn image(self, set: &[u8]) -> Vec<u8> {
        let mut image = vec![0; 0x10000];
        let mut put = |at: usize, bytes: &[u8]| {
            let end = (at + bytes.len()).min(image.len());
            image[at..end].copy_from_slice(&bytes[..end - at]);
        };
        match self {
            // 8315 at $A000, 8314 at $E000.
            Model::Constellation if set.len() >= 0x4000 => {
                put(0xa000, &set[..0x2000]);
                put(0xe000, &set[0x2000..0x4000]);
            }
            Model::SuperConstellation => put(0, set),
            _ => put(usize::from(self.rom_start()), set),
        }
        image
    }

    /// The level New Game leaves it at (Ronco's interfaces; the Quattro's program, measured:
    /// its first Set Level shows one rank LED).
    fn first_level(self) -> u8 {
        match self {
            Model::SuperSensor4 | Model::Quattro | Model::Constellation36a => 1,
            _ => 2,
        }
    }

    /// It shows its promotion on the status LEDs, takes the human's from a piece key, and
    /// follows a castling's rook and a pawn taken en passant pressed on its board. Super Sensor
    /// IV always promotes to a queen, and moves those pieces by itself (Ronco's interface).
    fn full_moves(self) -> bool {
        self != Model::SuperSensor4
    }
}

/// The keys, as MAME's `IN.0` to `IN.7` ports: (port, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    NewGame,
    /// Multi Move, Player/Player, King.
    King,
    /// Verify, Set Up.
    Verify,
    /// Best Move, Random, Training Level, Queen.
    Queen,
    ChangeColor,
    /// Sound, Depth Search, Bishop.
    Bishop,
    ClearBoard,
    /// Solve Mate, Knight.
    Knight,
    PrintMoves,
    /// Print Board, Rook.
    Rook,
    FormSize,
    /// Print List, Acc. Time, Pawn.
    Pawn,
    /// Hint, Show Moves.
    Hint,
    SetLevel,
    Go,
    TakeBack,
}

impl Key {
    pub(crate) fn port_bit(self) -> (usize, u8) {
        match self {
            Key::NewGame => (0, 1),
            Key::King => (0, 2),
            Key::Verify => (1, 1),
            Key::Queen => (1, 2),
            Key::ChangeColor => (2, 1),
            Key::Bishop => (2, 2),
            Key::ClearBoard => (3, 1),
            Key::Knight => (3, 2),
            Key::PrintMoves => (4, 1),
            Key::Rook => (4, 2),
            Key::FormSize => (5, 1),
            Key::Pawn => (5, 2),
            Key::Hint => (6, 1),
            Key::SetLevel => (6, 2),
            Key::Go => (7, 1),
            Key::TakeBack => (7, 2),
        }
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    rom_start: u16,
    /// Where the keys and the board are read.
    ports: (u16, u16),
    /// Ranks and keys selected; the LEDs' columns.
    mux: u8,
    /// Bits 4 to 6: the LEDs' rows; bit 7: the beeper.
    control: u8,
    /// Keys held down, by port.
    keys: [u8; 8],
    /// The square pressed now.
    pressed: Option<Square>,
    /// The CPU's cycle count at the instruction running.
    now: u64,
    /// When the LEDs' on-times were last brought up to date.
    since: u64,
    /// Cycles each LED was on since the last look: row × 8 + column.
    on: [u64; 24],
}

impl Io {
    /// The board for the selected ranks: a low bit per pressed square, file a in bit 7.
    fn squares(&self) -> u8 {
        let mut data = 0;
        if let Some(square) = self.pressed {
            let line = 7 - u32::from(square.rank());
            if u32::from(self.mux) & (1 << line) != 0 {
                data |= 0x80 >> u32::from(square.file());
            }
        }
        !data
    }

    /// The keys of the selected ports: the first in bit 6, the second in bit 7, low when held.
    fn panel(&self) -> u8 {
        let mut data = 0;
        for (port, keys) in self.keys.iter().enumerate() {
            if self.mux & (1 << port) != 0 {
                data |= keys << 6;
            }
        }
        !data
    }

    /// Adds the time since the last change to the LEDs that were on.
    fn settle(&mut self) {
        let elapsed = self.now.saturating_sub(self.since);
        self.since = self.now;
        if elapsed == 0 {
            return;
        }
        for row in 0..3 {
            if self.control & (0x10 << row) != 0 {
                for column in 0..8 {
                    if self.mux & (1 << column) != 0 {
                        self.on[row * 8 + column] += elapsed;
                    }
                }
            }
        }
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.now = mem.pins.now();
        let a = usize::from(address);
        if a < mem.ram.len() {
            mem.ram[a]
        } else if address == self.ports.0 {
            self.panel()
        } else if address == self.ports.1 {
            self.squares()
        } else if address >= self.rom_start {
            mem.rom.get(a).copied().unwrap_or(0xff)
        } else {
            0xff
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.now = mem.pins.now();
        let a = usize::from(address);
        if a < mem.ram.len() {
            mem.ram[a] = value;
        } else if address == self.ports.0 {
            self.settle();
            self.mux = value;
        } else if address == self.ports.1 {
            self.settle();
            self.control = value;
        }
    }
}

/// The LEDs over a look: the share of the time each was on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leds {
    duty: [f32; 24],
}

/// An LED on for this share of a look is lit (a third at most: three rows share the time).
const LIT: f32 = 0.02;

impl Leds {
    /// The share of the look the LED of `row` and `column` was on.
    pub fn duty(&self, row: usize, column: usize) -> f32 {
        self.duty[row * 8 + column]
    }

    fn lit(&self, row: usize, column: usize) -> bool {
        self.duty(row, column) > LIT
    }

    /// The ranks lit beside the board.
    pub fn ranks(&self) -> Vec<Rank> {
        (0..8)
            .filter(|&c| self.lit(1, c))
            .map(|c| Rank::new(7 - c as u32))
            .collect()
    }

    /// The files lit below the board.
    pub fn files(&self) -> Vec<File> {
        (0..8)
            .filter(|&c| self.lit(2, c))
            .map(|c| File::new(c as u32))
            .collect()
    }

    /// The square shown: one rank and one file lit.
    pub fn square(&self) -> Option<Square> {
        match (self.ranks().as_slice(), self.files().as_slice()) {
            ([rank], [file]) => Some(Square::from_coords(*file, *rank)),
            _ => None,
        }
    }

    /// The status LEDs lit (the first row's columns).
    pub fn status(&self) -> Vec<usize> {
        (0..8).filter(|&c| self.lit(0, c)).collect()
    }
}

/// The CPU, its memory and its I/O, on the shared bus.
#[derive(Clone)]
struct Core {
    cpu: Cpu65,
    mem: Memory,
    io: Io,
}

impl Core {
    /// The CPU on `mem` and `io`, reset. A CPU that waits (WAI) steps a cycle at a time.
    fn new(chip: bus65::Chip, mut mem: Memory, io: Io) -> Core {
        mem.pins.idle_on_wait = false;
        let mut core = Core {
            cpu: Cpu65::new(chip),
            mem,
            io,
        };
        core.cpu.reset(&mut core.mem.bus(&mut core.io));
        core
    }

    fn io(&mut self) -> &mut Io {
        &mut self.io
    }

    fn cycles(&self) -> u64 {
        self.cpu.cycles()
    }

    /// Runs until cycle `deadline`, the IRQ line at `irq`; `false` if the CPU stopped for
    /// good.
    fn run_until(&mut self, deadline: u64, irq: bool) -> bool {
        self.mem.pins.set_irq(irq);
        self.mem.pins.deadline = deadline;
        self.cpu.run(&mut self.mem.bus(&mut self.io))
    }
}

/// A Novag machine, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Core,
    next_tick: u64,
    irq_until: u64,
    pressed_until: u64,
    /// When the LEDs were last looked at.
    looked: u64,
}

debug_by_time!(Machine);

impl Machine {
    /// The machine switched on for the first time (its memory blank), from its set's ROMs in
    /// order (`rom::load_set`).
    pub fn new(model: Model, set: &VerifiedSet) -> Machine {
        // The 64 KB the program's addresses read, its ROM from `rom_start`.
        let mut mem = Memory::new(Arc::from(model.image(set.bytes())), model.ram());
        // All ones at power-on (MAME's NVRAM default, and the Constellations' own start).
        mem.ram.fill(0xff);
        mem.map.ram(0x0000, model.ram() as u16 - 1, usize::from);
        mem.map.rom(model.rom_start(), 0xffff, usize::from);
        let io = Io {
            rom_start: model.rom_start(),
            ports: model.ports(),
            mux: 0,
            control: 0,
            keys: [0; 8],
            pressed: None,
            now: 0,
            since: 0,
            on: [0; 24],
        };
        let cpu = Core::new(
            match model.chip() {
                Chip::Nmos => bus65::Chip::M6502,
                Chip::Cmos => bus65::Chip::G65sc02,
                Chip::Rockwell => bus65::Chip::R65c02,
            },
            mem,
            io,
        );
        Machine {
            model,
            cpu,
            next_tick: TICK,
            irq_until: 0,
            pressed_until: 0,
            looked: 0,
        }
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (port, bit) = key.port_bit();
        self.cpu.io().keys[port] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.cpu.io().keys[port] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Presses a piece down on `square`, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.cpu.io().pressed = Some(square);
        self.pressed_until = self.cpu.cycles() + self.model.pressed();
        self.run(seconds, stop)
    }

    /// The LEDs since the last look.
    pub fn leds(&mut self) -> Leds {
        let now = self.cpu.cycles();
        let io = self.cpu.io();
        io.now = now;
        io.settle();
        let span = (now - self.looked).max(1) as f32;
        self.looked = now;
        let io = self.cpu.io();
        let on = std::mem::take(&mut io.on);
        Leds {
            duty: on.map(|t| t as f32 / span),
        }
    }
}

// ---- The machine as an engine ----

use shakmaty::{Chess, Move, Role};

use crate::follow::{Clocked, Hands, Shown};
use crate::player::pressure::{self, FINGER, LOOK, PressureBoard};

impl Machine {
    /// Sets the level after New Game: Set Level until as many rank LEDs are lit, then Go.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if level == self.model.first_level() {
            return Ok(());
        }
        for _ in 0..9 {
            self.press(Key::SetLevel, 0.5, stop)?;
            self.leds();
            self.run(LOOK, stop)?;
            if self.leds().ranks().len() == usize::from(level) {
                break;
            }
        }
        self.press(Key::Go, FINGER, stop)
    }
}

/// The promotion the status LEDs show: the queen's, bishop's, knight's or rook's.
fn promotion_shown(leds: &Leds) -> Option<Role> {
    let status = leds.status();
    [
        (1, Role::Queen),
        (4, Role::Rook),
        (2, Role::Bishop),
        (3, Role::Knight),
    ]
    .into_iter()
    .find(|(column, _)| status.contains(column))
    .map(|(_, role)| role)
}

impl PressureBoard for Machine {
    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::press_square(self, square, seconds, stop)
    }

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if !self.model.full_moves() {
            return Ok(());
        }
        let key = match role {
            Role::Rook => Key::Rook,
            Role::Bishop => Key::Bishop,
            Role::Knight => Key::Knight,
            _ => Key::Queen,
        };
        self.press(key, FINGER, stop)
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let leds = self.leds();
        let promotion = if self.model.full_moves() {
            promotion_shown(&leds)
        } else {
            None
        };
        (leds.square(), promotion)
    }

    fn follows_extra_pieces(&self) -> bool {
        self.model.full_moves()
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles() + (seconds * self.model.clock() as f64) as u64;
        let pulse = self.model.pulse();
        // Run in slices: the IRQ's edges and the pressed square's release fall between two.
        let mut check = self.cpu.cycles() + m6502::STOP_EVERY;
        while self.cpu.cycles() < end {
            let now = self.cpu.cycles();
            if now >= self.next_tick {
                self.irq_until = self.next_tick + pulse;
                self.next_tick += TICK;
            }
            let (irq_until, pressed_until) = (self.irq_until, self.pressed_until);
            let io = self.cpu.io();
            if io.pressed.is_some() && now >= pressed_until {
                io.pressed = None;
            }
            if now >= check {
                check = now + m6502::STOP_EVERY;
                if stop() {
                    return Err(Halt::Stopped);
                }
            }
            let mut deadline = end.min(self.next_tick).min(check);
            if now < irq_until {
                deadline = deadline.min(irq_until);
            }
            if self.cpu.io().pressed.is_some() {
                deadline = deadline.min(pressed_until);
            }
            if !self.cpu.run_until(deadline, now < irq_until) {
                return Err(Halt::Crashed);
            }
        }
        Ok(())
    }

    fn seconds(&self) -> f64 {
        self.cpu.cycles() as f64 / self.model.clock() as f64
    }
}

impl Hands for Machine {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        pressure::play(self, position, m, stop)
    }

    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Go, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        pressure::answer(self, position, longest, stop)
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = u8;

    fn level(&self, text: &str) -> Option<u8> {
        number_in(text, 1..=8)
    }

    fn first_level(&self) -> u8 {
        1
    }

    /// The machine switched on, New Game pressed and set to `level`.
    fn begin(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1.0, stop)?;
        self.press(Key::NewGame, FINGER, stop)?;
        self.run(1.0, stop)?;
        self.set_level(level, stop)?;
        Ok(())
    }
}
