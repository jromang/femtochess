//! Fidelity's Excellence family, Dan and Kathe Spracklen's programs on a 65C02: The Excellence
//! (1985, and its 1987 program, also in the Excel Display and the Voice Excellence) and The Par
//! Excellence (1986). The hardware follows MAME's
//! driver (`src/mame/fidelity/excel.cpp`, BSD-3-Clause, copyright hap, thanks to Berger and
//! yoyo_chessboard); the models differ in their CPU, clock and memory ([`Model`]):
//!
//! - a GTE G65SC102 at 3 MHz or a Rockwell R65C02 at 5 MHz, 2 or 8 KB of RAM, the program's
//!   ROM at the top of memory;
//! - an IRQ 600 times a second from a 555 timer, held 15.25 µs;
//! - a 74259 latch written a bit at a time (`$4000`–`$4007`): its low four bits drive a 7442
//!   decoder whose outputs 0 to 7 select a file of the board and a column of LEDs, 8 the keys;
//!   bits 4 and 5, low, light the row of rank LEDs and the row of file LEDs;
//! - a pressure-sensory board: a pressed square reads as pressed for a moment; the program
//!   reads the selected file a rank at a time, a low bit 7 for a pressed square;
//! - eight keys read the same way.
//!
//! The ROMs are the user's own (`engines/retro/fexcelp.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{self, Cpu65, Io65, Mem, Memory};
use crate::m6502;
use shakmaty::{File, Rank, Square};

pub use crate::follow::Halt;

/// The machines of this family, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// The Excellence (model 6080), 1985.
    Excellence,
    /// The Excellence (model EP12): its first program, on the G65SC102 at 3 MHz.
    ExcellenceEp12a,
    /// The Excellence (model EP12) on an R65C02 at 4 MHz.
    ExcellenceEp12,
    /// The Excellence (model 6080B), its 1987 program.
    Excellence87,
    /// The Excel Display (model 6093): the 1987 program, a display of four digits more.
    ExcelDisplay,
    /// The Voice Excellence (model 6092): the 1987 program and a speech board.
    VoiceExcellence,
    ParExcellence,
    /// The Par Excellence's other known ROM.
    ParExcellence2,
    /// Remote Control Systems' Granit S: Peter Reckwitz's modified SC12B board (an R65C02 at
    /// 8 MHz, the board's lines inverted), with a program based on the Par Excellence's.
    GranitS,
}

impl Model {
    pub const ALL: [Model; 9] = [
        Model::ExcellenceEp12a,
        Model::ExcellenceEp12,
        Model::Excellence,
        Model::Excellence87,
        Model::ExcelDisplay,
        Model::VoiceExcellence,
        Model::ParExcellence,
        Model::ParExcellence2,
        Model::GranitS,
    ];

    /// The MAME set, the name on the card (`fexcelp.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Excellence => "fexcela",
            Model::ExcellenceEp12a => "fexcel12a",
            Model::ExcellenceEp12 => "fexcel12",
            Model::Excellence87 => "fexcel",
            Model::ExcelDisplay => "fexceld",
            Model::VoiceExcellence => "fexcelv",
            Model::ParExcellence => "fexcelp",
            Model::ParExcellence2 => "fexcelpa",
            Model::GranitS => "granits",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Excellence => "Excellence 1985",
            Model::ExcellenceEp12a => "Excellence EP12a 1985",
            Model::ExcellenceEp12 => "Excellence EP12 1985",
            Model::Excellence87 => "Excellence 1987",
            Model::ExcelDisplay => "Excel Display 1987",
            Model::VoiceExcellence => "Voice Excellence 1987",
            Model::ParExcellence => "Par Excellence 1986",
            Model::ParExcellence2 => "Par Excellence (set 2) 1986",
            Model::GranitS => "Granit S 1986",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The CPU clock.
    pub fn clock(self) -> u64 {
        match self {
            Model::ParExcellence | Model::ParExcellence2 => 5_000_000,
            Model::GranitS => 8_000_000,
            Model::ExcellenceEp12 => 4_000_000,
            _ => 3_000_000,
        }
    }

    /// A Rockwell R65C02 (else GTE's G65SC102).
    fn rockwell(self) -> bool {
        matches!(
            self,
            Model::ParExcellence | Model::ParExcellence2 | Model::GranitS | Model::ExcellenceEp12
        )
    }

    /// The 1985 boards: 2 KB of RAM, a 16 KB ROM at `$C000`.
    fn small(self) -> bool {
        matches!(
            self,
            Model::Excellence | Model::ExcellenceEp12a | Model::ExcellenceEp12
        )
    }

    /// The RAM's addresses' mask (mirrored up to `$3FFF`): 2 or 8 KB.
    fn ram_mask(self) -> u16 {
        if self.small() { 0x07ff } else { 0x1fff }
    }

    /// The 32 KB from `$8000`, its ROM at the top (16 KB at `$C000`, or 32 KB).
    fn image(self, rom: &[u8]) -> Vec<u8> {
        let mut image = vec![0; 0x8000];
        let at = if self.small() { 0x4000 } else { 0 };
        let len = rom.len().min(image.len() - at);
        image[at..at + len].copy_from_slice(&rom[..len]);
        image
    }

    /// The level it starts at (Ronco's interfaces).
    fn first_level(self) -> u8 {
        if self.small() { 2 } else { 6 }
    }

    /// Cycles between two IRQs: 600 a second.
    fn tick(self) -> u64 {
        self.clock() / 600
    }

    /// Cycles the IRQ line is held: 15.25 µs.
    fn pulse(self) -> u64 {
        self.clock() * 1525 / 100_000_000
    }

    /// How long a pressed square reads pressed (MAME's sensor board delay: 100 ms), in cycles.
    fn pressed(self) -> u64 {
        self.clock() / 10
    }
}

/// The keys, as MAME's `IN.0` port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Clear,
    /// Move, Pawn.
    Move,
    /// Hint, Knight.
    Hint,
    /// Take Back, Bishop.
    TakeBack,
    /// Level, Rook.
    Level,
    /// Options, Queen.
    Options,
    /// Verify, King.
    Verify,
    NewGame,
}

impl Key {
    fn bit(self) -> u8 {
        match self {
            Key::Clear => 0x01,
            Key::Move => 0x02,
            Key::Hint => 0x04,
            Key::TakeBack => 0x08,
            Key::Level => 0x10,
            Key::Options => 0x20,
            Key::Verify => 0x40,
            Key::NewGame => 0x80,
        }
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    ram_mask: u16,
    /// The Granit S's board lines, inverted.
    board_invert: u8,
    /// The Voice Excellence's speech board, read on D6: its language switches (English) and
    /// its speech chip, idle.
    voice: bool,
    /// The 74259 latch.
    select: u8,
    /// Keys held down.
    keys: u8,
    /// The square pressed now.
    pressed: Option<Square>,
    /// The CPU's cycle count at the instruction running.
    now: u64,
    /// When the LEDs' on-times were last brought up to date.
    since: u64,
    /// Cycles each LED was on since the last look: row × 8 + column.
    on: [u64; 16],
}

impl Io {
    /// The 7442's output: 0 to 7 a file and an LED column, 8 the keys.
    fn line(&self) -> u8 {
        self.select & 0x0f
    }

    /// The latch read a bit at a time: bit 7 low for a pressed square of the selected file at
    /// rank `offset`, or a held key; bit 6 high (no speech board; on the Voice Excellence, the
    /// speech chip idle at `offset` 7, its other lines low).
    fn read_port(&self, offset: u8) -> u8 {
        let line = self.line();
        // Latch bit 7 low with line 0 reads the battery: normal.
        let d7 = if line == 0 && self.select & 0x80 == 0 {
            0
        } else {
            0x80
        };
        let data = match line {
            0..=7 => {
                let pressed = self.pressed.map_or(0, |square| {
                    if u32::from(square.file()) == u32::from(line) {
                        1 << u32::from(square.rank())
                    } else {
                        0
                    }
                });
                pressed ^ self.board_invert
            }
            8 => self.keys,
            _ => 0,
        };
        let bit7 = if (data >> offset) & 1 != 0 { 0 } else { d7 };
        let d6 = if self.voice && offset != 7 { 0 } else { 0x40 };
        bit7 | d6 | 0x3f
    }

    /// Adds the time since the last change to the LEDs that were on.
    fn settle(&mut self) {
        let elapsed = self.now.saturating_sub(self.since);
        self.since = self.now;
        let column = usize::from(self.line());
        if elapsed == 0 || column > 7 {
            return;
        }
        for row in 0..2 {
            if self.select & (0x10 << row) == 0 {
                self.on[row * 8 + column] += elapsed;
            }
        }
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.now = mem.pins.now();
        match address {
            0x0000..=0x3fff => mem.ram[usize::from(address & self.ram_mask)],
            0x4000..=0x7fff => self.read_port((address & 7) as u8),
            _ => mem
                .rom
                .get(usize::from(address - 0x8000))
                .copied()
                .unwrap_or(0xff),
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.now = mem.pins.now();
        match address {
            0x0000..=0x3fff => mem.ram[usize::from(address & self.ram_mask)] = value,
            0x4000..=0x7fff => {
                self.settle();
                let bit = 1 << (address & 7);
                if value & 1 != 0 {
                    self.select |= bit;
                } else {
                    self.select &= !bit;
                }
            }
            _ => {}
        }
    }
}

/// The LEDs over a look: the share of the time each was on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leds {
    duty: [f32; 16],
}

/// An LED on for this share of a look is lit: a steady LED is on an eighth of the time (eight
/// columns share it); one that flashes (the d-file's, for White to move) is on less, and is not
/// read, as in Ronco's interface.
const LIT: f32 = 0.08;

impl Leds {
    /// The share of the look the LED of `row` (0 the ranks, 1 the files) and `column` was on.
    pub fn duty(&self, row: usize, column: usize) -> f32 {
        self.duty[row * 8 + column]
    }

    fn lit(&self, row: usize, column: usize) -> bool {
        self.duty(row, column) > LIT
    }

    /// The rank LEDs lit, as a byte: bit 0 for the first rank.
    pub fn rank_bits(&self) -> u8 {
        (0..8)
            .filter(|&c| self.lit(0, c))
            .fold(0, |bits, c| bits | 1 << c)
    }

    /// The square shown: one rank and one file lit.
    pub fn square(&self) -> Option<Square> {
        let ranks: Vec<usize> = (0..8).filter(|&c| self.lit(0, c)).collect();
        let files: Vec<usize> = (0..8).filter(|&c| self.lit(1, c)).collect();
        match (ranks.as_slice(), files.as_slice()) {
            ([rank], [file]) => Some(Square::from_coords(
                File::new(*file as u32),
                Rank::new(*rank as u32),
            )),
            _ => None,
        }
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

/// A machine of the Excellence family, its time counted in its own cycles.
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

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("model", &self.model)
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

impl Machine {
    /// The machine switched on, from its program's ROM.
    pub fn new(model: Model, rom: &[u8]) -> Machine {
        // The 32 KB from `$8000`.
        let mut mem = Memory::new(Arc::from(model.image(rom)), 0x2000);
        let ram_mask = model.ram_mask();
        mem.map.ram(0x0000, 0x3fff, |a| usize::from(a & ram_mask));
        mem.map.rom(0x8000, 0xffff, |a| usize::from(a - 0x8000));
        let io = Io {
            ram_mask: model.ram_mask(),
            board_invert: if model == Model::GranitS { 0xff } else { 0 },
            voice: model == Model::VoiceExcellence,
            select: 0,
            keys: 0,
            pressed: None,
            now: 0,
            since: 0,
            on: [0; 16],
        };
        let cpu = Core::new(
            if model.rockwell() {
                bus65::Chip::R65c02
            } else {
                bus65::Chip::G65sc02
            },
            mem,
            io,
        );
        Machine {
            model,
            cpu,
            next_tick: model.tick(),
            irq_until: 0,
            pressed_until: 0,
            looked: 0,
        }
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cpu.cycles() as f64 / self.model.clock() as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles() + (seconds * self.model.clock() as f64) as u64;
        let (tick, pulse) = (self.model.tick(), self.model.pulse());
        // Run in slices: the IRQ's edges and the pressed square's release fall between two.
        let mut check = self.cpu.cycles() + m6502::STOP_EVERY;
        while self.cpu.cycles() < end {
            let now = self.cpu.cycles();
            if now >= self.next_tick {
                self.irq_until = self.next_tick + pulse;
                self.next_tick += tick;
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

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.cpu.io().keys |= key.bit();
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.cpu.io().keys &= !key.bit();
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

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Role};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, FINGER, LOOK, PressureBoard};

/// A short look, for the LEDs that flash.
const ANNOUNCING: f64 = 0.1;
/// The rank LEDs of levels 1 to 12, shown after Level.
const LEVEL_LEDS: [u8; 12] = [1, 2, 4, 8, 16, 32, 64, 128, 192, 96, 48, 24];

impl Machine {
    /// Sets the level: Level shows the current one on the rank LEDs; Level again until it is
    /// `level`, then Clear (Ronco's interface).
    fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if level == self.model.first_level() {
            return Ok(());
        }
        let shown = |m: &mut Machine| -> Result<Option<u8>, Halt> {
            m.leds();
            m.run(LOOK, stop)?;
            let bits = m.leds().rank_bits();
            Ok(LEVEL_LEDS
                .iter()
                .position(|&b| b == bits)
                .map(|i| i as u8 + 1))
        };
        self.press(Key::Level, 0.5, stop)?;
        for _ in 0..12 {
            if shown(self)? == Some(level) {
                break;
            }
            self.press(Key::Level, 0.5, stop)?;
        }
        self.press(Key::Clear, 0.5, stop)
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
            Role::Rook => Key::Level,
            Role::Bishop => Key::TakeBack,
            Role::Knight => Key::Hint,
            _ => Key::Options,
        };
        self.press(key, FINGER, stop)
    }

    /// The machine does not show its promotion: a queen (as in Ronco's interface).
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (self.leds().square(), None)
    }

    /// An announcement (a mate found, a draw…) flashes the c- or g-file LED and holds the game
    /// until Clear, which Ronco's interface presses when either changes within a moment. Here,
    /// over six short looks, the LED must go on and off at least twice: an LED that lights up
    /// to show the machine's move changes once, and is left alone.
    fn between_looks(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.leds();
        let mut seen = [[false; 2]; 6];
        for look in &mut seen {
            self.run(ANNOUNCING, stop)?;
            let leds = self.leds();
            *look = [leds.lit(1, 2), leds.lit(1, 6)];
        }
        let flashing =
            (0..2).any(|led| seen.windows(2).filter(|w| w[0][led] != w[1][led]).count() >= 2);
        if flashing {
            self.press(Key::Clear, FINGER, stop)?;
            self.run(1.0, stop)?;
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
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        pressure::play(self, position, m, stop)
    }

    /// Move: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Move, FINGER, stop)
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

/// The machine switched on and set to `level`; the Granit S's game begun with New Game first
/// (Ronco's interface).
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    if m.model == Model::GranitS {
        m.press(Key::NewGame, 0.5, stop)?;
        m.run(1.0, stop)?;
    }
    m.set_level(level, stop)?;
    Ok(m)
}

/// A machine of the Excellence family playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Fidelity {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl Fidelity {
    /// The machine from its program's ROM, at `level` (1 to 12; the Par Excellence's level 6,
    /// the one it starts at, plays 5 s a move).
    pub fn new(model: Model, rom: &[u8], level: u8) -> Fidelity {
        Fidelity {
            model,
            fresh: Machine::new(model, rom),
            level: level.clamp(1, 12),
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
        let (fresh, level) = (&self.fresh, self.level);
        self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )
    }
}

impl Engine for Fidelity {
    fn name(&self) -> &str {
        self.model.name()
    }

    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Ok(level) = value.trim().parse::<u8>()
            && (1..=12).contains(&level)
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

    /// The user's ROM: `$FEMTOCHESS_ROMS/fexcelp.zip`, else the simulator's card.
    fn rom() -> Option<Vec<u8>> {
        let dir = std::env::var_os("FEMTOCHESS_ROMS")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|h| {
                    std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
                })
            })?;
        crate::rom::load_set(&std::fs::read(dir.join("fexcelp.zip")).ok()?, "fexcelp")
    }

    #[test]
    fn sets_its_level() {
        let Some(rom) = rom() else {
            eprintln!("no ROM for the Par Excellence: skipped");
            return;
        };
        let never = || false;
        for level in [1, 8, 11] {
            let mut m = switched_on(&Machine::new(Model::ParExcellence, &rom), level, &never)
                .expect("runs");
            m.press(Key::Level, 0.5, &never).expect("runs");
            m.leds();
            m.run(LOOK, &never).expect("runs");
            assert_eq!(
                m.leds().rank_bits(),
                LEVEL_LEDS[usize::from(level - 1)],
                "level {level}"
            );
        }
    }
}
