//! Commodore's Chessmate (1978), Peter Jennings's MicroChess improved for it (also Novag's Chess
//! Champion MK II). The hardware follows MAME's driver (`src/mame/commodore/chessmate.cpp`,
//! BSD-3-Clause, copyright Peter Trauner, hap):
//!
//! - a 6504 (a 6502 with 13 address lines) at 1 MHz, 256 bytes of RAM, the program's 4 KB ROM at
//!   `$1000`;
//! - a 6530 RRIOT: 1 KB more of the program, 64 bytes of RAM, two ports and a timer whose
//!   interrupt is the program's time base (on PB7);
//! - four 7-segment digits that show the moves, selected with the keys' two lines by a 74145 on
//!   port B, the segments on port A; four LEDs; nineteen keys (a letter and a digit share each).
//!
//! Played as Sandro Ronco's `mame-chessengine` interface for the MK II plays it (BSD-3-Clause):
//! the level after Clear and the level key (F); a move typed as its two squares and Enter; to
//! start as White, Clear, H, Enter, G, Enter. It always promotes to a queen.
//!
//! The ROMs are the user's own (`engines/retro/chmate.zip` on the card), never in this
//! repository.

use std::sync::Arc;

use crate::cpu::bus65::{Io65, Mem, Memory, Pins};
use crate::devices::seg7;
use crate::opponent::{Program, number_in};
use crate::rom::VerifiedSet;
use shakmaty::Square;

use crate::cpu::run::m6502::{self, Chip, Core, Hardware};
use crate::devices::leds::{Duty, LedMatrix};
use crate::devices::riot6530::Riot6530;
pub use crate::follow::Halt;

/// The CPU clock: 1 MHz.
pub(crate) const CLOCK: u64 = 1_000_000;

models! {
    pub enum Model {
        Chessmate = "chmate",
    }
}

/// The keys: (74145 line 4 or 5, bit). A letter and a digit are the same key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    /// A to H, 1 to 8: a file or a rank, by its number (1 to 8).
    Square(u8),
    Enter,
    Clear,
}

impl Key {
    fn line_bit(self) -> (usize, u8) {
        match self {
            Key::Square(n) => match n {
                1 => (0, 0x20),
                2 => (0, 0x10),
                3 => (0, 0x08),
                4 => (0, 0x04),
                5 => (0, 0x02),
                6 => (0, 0x01),
                7 => (1, 0x40),
                _ => (1, 0x20),
            },
            Key::Enter => (1, 0x08),
            Key::Clear => (1, 0x10),
        }
    }

    /// The letter key of the file of `square`.
    fn file(square: Square) -> Key {
        Key::Square(u8::from(square.file()) + 1)
    }

    /// The digit key of the rank of `square`.
    fn rank(square: Square) -> Key {
        Key::Square(u8::from(square.rank()) + 1)
    }
}

/// Everything the CPU sees: memory and the 6530.
#[derive(Clone)]
struct Io {
    riot: Riot6530,
    /// The 74145's line: a digit (0 to 3), the keys (4, 5), the beeper (6, 7).
    mux: u8,
    keys: [u8; 2],
    now: u64,
    /// The digits' segments, a row a digit; the LEDs.
    digits: LedMatrix<32>,
    led_data: u8,
}

impl Io {
    /// Port A's pins: the keys of the selected line, low when held.
    fn keys_in(&self) -> u8 {
        match self.mux {
            4 | 5 => !self.keys[usize::from(self.mux - 4)],
            _ => 0xff,
        }
    }

    fn update_display(&mut self) {
        let (a, b) = (self.riot.port_a(), self.riot.port_b());
        self.mux = b & 7;
        self.digits
            .drive(self.now, 1 << self.mux, u32::from(a & 0x7f));
        self.led_data = (b >> 3 & 3) | (a >> 5 & 4);
    }

    /// A read of the 6530's I/O; a timer restarted ends the slice when it runs out.
    fn io_read(&mut self, pins: &mut Pins, offset: u16) -> u8 {
        let value = self.riot.read(offset, self.now, self.keys_in());
        pins.set_deadline(pins.deadline.min(self.riot.next_event()));
        value
    }

    /// A write to the 6530's I/O; the timer set ends the slice when it runs out.
    fn io_write(&mut self, pins: &mut Pins, offset: u16, value: u8) {
        self.riot.write(offset, value, self.now);
        pins.set_deadline(pins.deadline.min(self.riot.next_event()));
        self.update_display();
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.now = mem.pins.now();
        let address = address & 0x1fff;
        let value = match address {
            0x0000..=0x01ff => mem.ram[usize::from(address & 0xff)],
            0x0c00..=0x1fff => mem.rom[usize::from(address - 0x0c00)],
            0x0b80..=0x0bbf => self.riot.ram(address),
            0x0b00..=0x0b3f => self.io_read(mem.pins, address),
            _ => 0,
        };
        self.lines(mem.pins);
        value
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.now = mem.pins.now();
        let address = address & 0x1fff;
        match address {
            0x0000..=0x01ff => mem.ram[usize::from(address & 0xff)] = value,
            0x0b80..=0x0bbf => self.riot.set_ram(address, value),
            0x0b00..=0x0b3f => self.io_write(mem.pins, address, value),
            _ => {}
        }
        self.lines(mem.pins);
    }
}

impl Hardware for Io {
    fn next_event(&self) -> u64 {
        self.riot.next_event()
    }

    fn advance(&mut self, _pins: &mut Pins, now: u64) {
        self.now = now;
        self.riot.advance(now);
    }

    fn lines(&self, pins: &mut Pins) {
        pins.set_irq(self.riot.irq());
    }
}

/// A segment lit for this share of a look is on: four digits and the keys share the time.
const LIT: f32 = 0.03;

/// What the display showed over a look.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Display {
    duty: Duty<32>,
    leds: u8,
}

impl Display {
    /// The four digits, left to right, as 7-segment patterns (bit 0: segment a … bit 6: g).
    pub(crate) fn digits(&self) -> [u8; 4] {
        [0, 1, 2, 3].map(|row| self.duty.row(row, LIT) & 0x7f)
    }

    /// The move shown: its two squares.
    pub(crate) fn squares(&self) -> Option<(Square, Square)> {
        let d = self.digits();
        Some((seg7::square(d[0], d[1])?, seg7::square(d[2], d[3])?))
    }

    /// The LED `n` (0 and 1 on port B, 2 the LOSE LED on port A).
    pub(crate) fn led(&self, n: u8) -> bool {
        self.leds >> n & 1 != 0
    }
}

/// A Chessmate, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    core: Core<Io>,
}

debug_by_time!(Machine);

impl Machine {
    /// The machine switched on, from its set's ROMs in order (`rom::load_set`): the program's
    /// 4 KB, then the 6530's 1 KB.
    pub fn new(_: Model, set: &VerifiedSet) -> Machine {
        let mut rom = [0xff; 0x1400];
        if set.bytes().len() >= 0x1400 {
            rom[..0x400].copy_from_slice(&set.bytes()[0x1000..0x1400]);
            rom[0x400..].copy_from_slice(&set.bytes()[..0x1000]);
        }
        let mut mem = Memory::new(Arc::new(rom), 0x100);
        // 13 address lines: the 8 KB seen eight times; the RAM twice in them.
        for base in (0..=0xe000).step_by(0x2000) {
            mem.map.ram(base, base + 0x01ff, |a| usize::from(a & 0xff));
            mem.map.rom(base + 0x0c00, base + 0x1fff, |a| {
                usize::from((a & 0x1fff) - 0x0c00)
            });
        }
        let io = Io {
            riot: Riot6530::default(),
            mux: 7,
            keys: [0; 2],
            now: 0,
            digits: LedMatrix::new(8),
            led_data: 0,
        };
        Machine {
            core: Core::new(Chip::Nmos, mem, io),
        }
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub(crate) fn press(
        &mut self,
        key: Key,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let (line, bit) = key.line_bit();
        self.core.io_mut().keys[line] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.io_mut().keys[line] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// The display since the last look.
    pub(crate) fn display(&mut self) -> Display {
        let now = self.core.cycles();
        let io = self.core.io_mut();
        Display {
            duty: io.digits.look(now),
            leds: io.led_data,
        }
    }

    /// The display over a look.
    pub(crate) fn look_display(&mut self, stop: &dyn Fn() -> bool) -> Result<Display, Halt> {
        self.display();
        self.run(LOOK * 2.0, stop)?;
        Ok(self.display())
    }

    /// Sets the level: Clear, the level key (F), its digit, Enter.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Clear, FINGER, stop)?;
        self.press(Key::Square(6), FINGER, stop)?;
        self.press(Key::Square(level.clamp(1, 8)), 0.5, stop)?;
        self.press(Key::Enter, FINGER, stop)
    }

    /// The level in the machine's memory (at `$89`, less one).
    pub fn level(&self) -> u8 {
        self.core.mem().ram[0x89] + 1
    }

    /// Types `squares`: each square's letter and digit.
    fn type_squares(&mut self, squares: &[Square], stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        for &square in squares {
            self.press(Key::file(square), 0.5, stop)?;
            self.press(Key::rank(square), 0.5, stop)?;
        }
        Ok(())
    }
}

// ---- The machine as an engine ----

use shakmaty::{Chess, Move};

use crate::follow::{Clocked, FollowError, Hands, Shown, move_from_to, target};
use crate::player::keypad::{self, Keypad, LOOK};

/// How long a finger stays on a key.
const FINGER: f64 = 1.0;

impl Keypad for Machine {
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let (from, to) = self.display().squares()?;
        move_from_to(position, from, to, None)
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        m6502::run(&mut self.core, (seconds * CLOCK as f64) as u64, stop)
    }

    fn seconds(&self) -> f64 {
        self.core.cycles() as f64 / CLOCK as f64
    }
}

impl Hands for Machine {
    /// The move typed: its two squares (a castling's king's), Enter; Clear first if the first
    /// LED is lit (Ronco's interface).
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(from) = m.from() else {
            return Ok(());
        };
        if self.look_display(stop)?.led(0) {
            self.press(Key::Clear, FINGER, stop)?;
        }
        self.type_squares(&[from, target(position, m)], stop)?;
        self.press(Key::Enter, FINGER, stop)
    }

    /// Clear, H, Enter, G, Enter (Ronco's interface).
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Clear, FINGER, stop)?;
        self.press(Key::Square(8), FINGER, stop)?;
        self.press(Key::Enter, FINGER, stop)?;
        self.press(Key::Square(7), FINGER, stop)?;
        self.press(Key::Enter, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        keypad::answer(self, position, longest, stop)
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = u8;

    /// `Level`: 1 to 8.
    fn level(&self, text: &str) -> Option<u8> {
        number_in(text, 1..=8)
    }

    fn first_level(&self) -> u8 {
        4
    }

    /// The machine switched on (New Game) and set to `level`.
    fn begin(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1.0, stop)?;
        if level != 4 {
            self.set_level(level, stop)?;
        }
        Ok(())
    }
}
