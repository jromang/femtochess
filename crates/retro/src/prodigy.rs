//! Applied Concepts' Destiny Prodigy (1982), its program Morphy (after Sargon 2.5). The hardware
//! follows MAME's driver (`src/mame/appliedconcepts/prodigy.cpp`, BSD-3-Clause, copyright hap,
//! Joakim Larsson Edstrom):
//!
//! - a 6502 at 2 MHz, 2 KB of RAM, the program's 8 KB ROM at `$6000`; a 6522 VIA whose timers
//!   interrupt the CPU;
//! - a pressure-sensory board (a pressed square reads pressed for 150 ms), its files selected by
//!   a 74145 on port B and read on port A; the keys on the 74145's next two lines, read on port
//!   A and PB4–PB5;
//! - four 7-segment digits and the LEDs beside and below the board, one rank and one file
//!   showing a square: the 74145 selects a digit or a line of LEDs, whose data the VIA's shift
//!   register shifts out to a 74164.
//!
//! Played as Sandro Ronco's `mame-chessengine` interface plays it (BSD-3-Clause): Level, its
//! number's key and Enter; Go to start as White. It always promotes to a queen.
//!
//! The ROM is the user's own (`engines/retro/prodigy.zip` on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory, Pins};
use shakmaty::{Bitboard, File, Rank, Square};

use crate::board::Buttons;
pub use crate::follow::Halt;
use crate::leds::{Duty, Matrix};
use crate::m6502::{self, Chip, Core, Hardware};
use crate::via::{Output, Via};

/// The CPU clock: 2 MHz.
pub const CLOCK: u64 = 2_000_000;

/// The MAME set, the name on the card.
pub const SET: &str = "prodigy";

/// The machine's name for the screens.
pub const NAME: &str = "Destiny Prodigy 1982";

/// The keys, as MAME's `IN.0` and `IN.1` ports: (port, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Go,
    /// A1, Pawn.
    A1,
    /// D4, Rook.
    D4,
    G7,
    Restore,
    Clear,
    Level,
    ChangeBoard,
    Verify,
    Enter,
    Black,
    /// B2, Knight.
    B2,
    /// E5, Queen.
    E5,
    H8,
    /// Halt, Hint.
    Halt,
    Audio,
    /// Time, Number.
    Time,
    /// F6, King.
    F6,
    /// C3, Bishop.
    C3,
    White,
}

impl Key {
    fn port_bit(self) -> (usize, u16) {
        match self {
            Key::Go => (0, 0x001),
            Key::A1 => (0, 0x002),
            Key::D4 => (0, 0x004),
            Key::G7 => (0, 0x008),
            Key::Restore => (0, 0x010),
            Key::Clear => (0, 0x020),
            Key::Level => (0, 0x040),
            Key::ChangeBoard => (0, 0x080),
            Key::Verify => (0, 0x100),
            Key::Enter => (0, 0x200),
            Key::Black => (1, 0x001),
            Key::B2 => (1, 0x002),
            Key::E5 => (1, 0x004),
            Key::H8 => (1, 0x008),
            Key::Halt => (1, 0x010),
            Key::Audio => (1, 0x020),
            Key::Time => (1, 0x040),
            Key::F6 => (1, 0x080),
            Key::C3 => (1, 0x100),
            Key::White => (1, 0x200),
        }
    }

    /// The key of a number, 1 to 8.
    fn number(n: u8) -> Key {
        [
            Key::A1,
            Key::B2,
            Key::C3,
            Key::D4,
            Key::E5,
            Key::F6,
            Key::G7,
            Key::H8,
        ][usize::from(n.clamp(1, 8) - 1)]
    }
}

/// The display: six lines (four digits, the files' LEDs, the ranks') of eight.
const LEDS: usize = 16 * 8;

/// Everything the CPU sees: memory and the VIA.
#[derive(Clone)]
struct Io {
    via: Via,
    /// The 74145's line: a file (0 to 7), the keys (8, 9); a digit (0 to 3) or the LEDs (4, 5).
    select: u8,
    /// The 74164's byte.
    led_data: u8,
    keys: [u16; 2],
    buttons: Buttons,
    now: u64,
    leds: Matrix<LEDS>,
}

impl Io {
    fn port_a(&self) -> u8 {
        let data = match self.select {
            file @ 0..8 => self.buttons.file(file),
            8 | 9 => (self.keys[usize::from(self.select - 8)] >> 2) as u8,
            _ => 0,
        };
        !data
    }

    fn port_b(&self) -> u8 {
        let data = match self.select {
            8 | 9 => ((self.keys[usize::from(self.select - 8)] & 3) << 4) as u8,
            _ => 0,
        };
        !data
    }

    fn update_leds(&mut self) {
        self.leds
            .set(self.now, 1 << self.select, u32::from(self.led_data));
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.now = mem.pins.now();
        let address = address & 0x7fff;
        let value = match address {
            0x0000..=0x07ff => mem.ram[usize::from(address & 0x7ff)],
            0x6000..=0x7fff => mem.rom[usize::from(address & 0x1fff)],
            0x2000..=0x200f => {
                let (a, b) = (self.port_a(), self.port_b());
                self.via.read(address, self.now, a, b)
            }
            _ => 0,
        };
        self.lines(mem.pins);
        value
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.now = mem.pins.now();
        let address = address & 0x7fff;
        match address {
            0x0000..=0x07ff => mem.ram[usize::from(address & 0x7ff)] = value,
            0x2000..=0x200f => {
                if let Output::B(data) = self.via.write(address, value, self.now) {
                    self.select = data & 0x0f;
                    self.update_leds();
                }
                // The shift register's byte, clocked into the 74164 by CB1 and CB2.
                if address & 0x0f == 0x0a
                    && let Some(byte) = self.via.shift_out()
                {
                    self.led_data = byte;
                    self.update_leds();
                }
                // The slice ends at the VIA's next event (a timer set).
                let pins = &mut *mem.pins;
                pins.set_deadline(pins.deadline.min(self.via.next_event()));
            }
            _ => {}
        }
        self.lines(mem.pins);
    }
}

impl Hardware for Io {
    fn next_event(&self) -> u64 {
        self.via.next_event().min(self.buttons.next_event())
    }

    fn advance(&mut self, _pins: &mut Pins, now: u64) {
        self.now = now;
        self.via.advance(now);
        self.buttons.advance(now);
    }

    /// The VIA's interrupt.
    fn lines(&self, pins: &mut Pins) {
        pins.set_irq(self.via.irq());
    }
}

/// An LED lit for this share of a look is on: six lines share the time.
const LIT: f32 = 0.02;

/// What the display showed over a look.
#[derive(Clone, Debug, PartialEq)]
pub struct Leds {
    duty: Duty<LEDS>,
}

impl Leds {
    /// The ranks lit beside the board.
    pub fn ranks(&self) -> Bitboard {
        (0..8u32)
            .filter(|&r| self.duty.lit(5, r, LIT))
            .fold(Bitboard::EMPTY, |b, r| {
                b | Bitboard::from_rank(Rank::new(r))
            })
    }

    /// The files lit below the board.
    pub fn files(&self) -> Bitboard {
        (0..8u32)
            .filter(|&f| self.duty.lit(4, f, LIT))
            .fold(Bitboard::EMPTY, |b, f| {
                b | Bitboard::from_file(File::new(f))
            })
    }

    /// The square shown: one rank and one file lit.
    pub fn square(&self) -> Option<Square> {
        (self.ranks() & self.files()).single_square()
    }

    /// The four digits, left to right, as 7-segment patterns (bit 7: the dot).
    pub fn digits(&self) -> [u8; 4] {
        [0u32, 1, 2, 3].map(|row| {
            (0..8u32)
                .filter(|&col| self.duty.lit(row, col, LIT))
                .fold(0, |d, col| d | 1 << col)
        })
    }
}

/// A Destiny Prodigy, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    core: Core<Io>,
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

impl Machine {
    /// The machine switched on, from its set's ROM (`rom::load_set`).
    pub fn new(set: &[u8]) -> Machine {
        let mut rom = [0xff; 0x2000];
        let n = set.len().min(0x2000);
        rom[..n].copy_from_slice(&set[..n]);
        let mut mem = Memory::new(Arc::new(rom), 0x800);
        // 15 address lines: the 32 KB seen twice.
        for base in [0x0000, 0x8000] {
            mem.map.ram(base, base + 0x07ff, |a| usize::from(a & 0x7ff));
            mem.map
                .rom(base + 0x6000, base + 0x7fff, |a| usize::from(a & 0x1fff));
        }
        let io = Io {
            via: Via::default(),
            select: 0,
            led_data: 0,
            keys: [0; 2],
            buttons: Buttons::default(),
            now: 0,
            leds: Matrix::new(8),
        };
        Machine {
            core: Core::new(Chip::Nmos, mem, io),
        }
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.core.cycles() as f64 / CLOCK as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        m6502::run(&mut self.core, (seconds * CLOCK as f64) as u64, stop)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (port, bit) = key.port_bit();
        self.core.io_mut().keys[port] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.io_mut().keys[port] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Presses the square `square`, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let io = self.core.io_mut();
        let now = io.now;
        io.buttons.press(square, now, CLOCK * 150 / 1000);
        self.run(seconds, stop)
    }

    /// The display since the last look.
    pub fn leds(&mut self) -> Leds {
        let now = self.core.cycles();
        Leds {
            duty: self.core.io_mut().leds.look(now),
        }
    }

    /// The display over a look.
    pub fn look_leds(&mut self, stop: &dyn Fn() -> bool) -> Result<Leds, Halt> {
        self.leds();
        self.run(LOOK * 2.0, stop)?;
        Ok(self.leds())
    }

    /// Sets the level: Level (unless the display shows it already: `L` first), its number's key
    /// (none for 0), Enter.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.look_leds(stop)?.digits()[0] & 0x7f != 0x38 {
            self.press(Key::Level, FINGER, stop)?;
        }
        if level > 0 {
            self.press(Key::number(level), FINGER, stop)?;
        }
        self.press(Key::Enter, FINGER, stop)
    }
}

impl Machine {
    /// The level the display shows after Level (`L` and its number), Enter pressed to close.
    pub fn shown_level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<u8>, Halt> {
        const DIGITS: [u8; 9] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f];
        self.press(Key::Level, FINGER, stop)?;
        let d = self.look_leds(stop)?.digits();
        let shown = (d[0] & 0x7f == 0x38)
            .then(|| DIGITS.iter().position(|&p| p == d[3] & 0x7f))
            .flatten()
            .map(|n| n as u8);
        self.press(Key::Enter, FINGER, stop)?;
        Ok(shown)
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Role};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, FINGER, LOOK, PressureBoard};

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

    /// Always a queen: nothing to press.
    fn press_promotion(&mut self, _role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (self.leds().square(), None)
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

/// The machine switched on and set to `level`.
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    m.set_level(level, stop)?;
    Ok(m)
}

/// A level, 0 to 8.
fn parse_level(level: &str) -> Option<u8> {
    level.trim().parse::<u8>().ok().filter(|&l| l <= 8)
}

/// A Destiny Prodigy playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Prodigy {
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl Prodigy {
    /// The machine from its set's ROM (`rom::load_set`), at `level` (0 to 8).
    pub fn new(set: &[u8], level: &str) -> Prodigy {
        Prodigy {
            fresh: Machine::new(set),
            level: parse_level(level).unwrap_or(1),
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

impl Engine for Prodigy {
    fn name(&self) -> &str {
        NAME
    }

    /// `Level`: 0 to 8.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = parse_level(value)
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
