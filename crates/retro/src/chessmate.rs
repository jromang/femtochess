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
use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory, Pins};
use shakmaty::Square;

pub use crate::follow::Halt;
use crate::leds::{Duty, Matrix};
use crate::m6502::{self, Chip, Core, Hardware};

/// The CPU clock: 1 MHz.
pub const CLOCK: u64 = 1_000_000;

/// The MAME set, the name on the card.
pub const SET: &str = "chmate";

/// The machine's name for the screens.
pub const NAME: &str = "Chessmate 1978";

/// The keys: (74145 line 4 or 5, bit). A letter and a digit are the same key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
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

/// The 6530's timer: a count down by 1, 8, 64 or 1024 cycles, then by 1 while it waits.
#[derive(Clone, Copy, Debug)]
struct Timer {
    /// The cycle it next reaches zero.
    end: u64,
    shift: u8,
    counting: bool,
    irq: bool,
    enabled: bool,
    /// When it last reached zero counting.
    timeout: u64,
}

impl Timer {
    fn new() -> Timer {
        Timer {
            end: 256 << 10,
            shift: 10,
            counting: true,
            irq: false,
            enabled: false,
            timeout: 0,
        }
    }

    fn start(&mut self, now: u64, value: u8) {
        self.counting = true;
        self.end = now + 1 + (u64::from(value) << self.shift);
    }

    /// Its count at cycle `now`.
    fn value(&self, now: u64) -> u8 {
        let shift = if self.counting { self.shift } else { 0 };
        let remain = self.end.saturating_sub(now);
        let value = (remain >> shift) as u8;
        // It times out at 255: rounded down.
        if remain & ((1 << shift) - 1) != 0 {
            value
        } else {
            value.wrapping_sub(1)
        }
    }

    /// It reaches zero at `now`.
    fn expire(&mut self, now: u64) {
        if self.counting {
            self.timeout = now;
            self.irq = true;
        }
        self.counting = false;
        self.end = now + 256;
    }

    /// The count read, the interrupt enabled or not.
    fn read(&mut self, now: u64, enable: bool) -> u8 {
        let value = self.value(now);
        if self.timeout < now {
            self.irq = false;
            if !self.counting {
                self.start(now, value);
            }
        }
        self.enabled = enable;
        value
    }

    /// The count written at `offset` (its divider in bits 0 and 1), the interrupt enabled or not.
    fn write(&mut self, now: u64, offset: u16, value: u8, enable: bool) {
        self.shift = [0, 3, 6, 10][usize::from(offset & 3)];
        self.start(now, value);
        self.irq = false;
        self.enabled = enable;
    }
}

/// Everything the CPU sees: memory and the 6530.
#[derive(Clone)]
struct Io {
    riot_ram: [u8; 0x40],
    pa_out: u8,
    pa_ddr: u8,
    pb_out: u8,
    pb_ddr: u8,
    timer: Timer,
    /// The 74145's line: a digit (0 to 3), the keys (4, 5), the beeper (6, 7).
    mux: u8,
    keys: [u8; 2],
    now: u64,
    /// The digits' segments, a row a digit; the LEDs.
    digits: Matrix<32>,
    led_data: u8,
}

impl Io {
    fn pa(&self) -> u8 {
        (self.pa_out & self.pa_ddr) | !self.pa_ddr
    }

    fn pb(&self) -> u8 {
        (self.pb_out & self.pb_ddr) | !self.pb_ddr
    }

    /// Port A's pins: the keys of the selected line, low when held.
    fn keys_in(&self) -> u8 {
        match self.mux {
            4 | 5 => !self.keys[usize::from(self.mux - 4)],
            _ => 0xff,
        }
    }

    fn update_display(&mut self) {
        let segments = u32::from(self.pa() & 0x7f);
        self.digits.set(self.now, 1 << self.mux, segments);
        self.led_data = (self.pb() >> 3 & 3) | (self.pa() >> 5 & 4);
    }

    /// A read of the 6530's I/O; a timer restarted ends the slice when it runs out.
    fn io_read(&mut self, pins: &mut Pins, offset: u16) -> u8 {
        match offset & 0x0f {
            0x0 | 0x8 => (self.pa_out & self.pa_ddr) | (self.keys_in() & !self.pa_ddr),
            0x1 | 0x9 => self.pa_ddr,
            0x2 | 0xa => (self.pb_out & self.pb_ddr) | !self.pb_ddr,
            0x3 | 0xb => self.pb_ddr,
            reg @ (0x4 | 0x6 | 0xc | 0xe) => {
                // A read restarts the count once it has run out.
                let value = self.timer.read(self.now, reg & 8 != 0);
                pins.set_deadline(pins.deadline.min(self.timer.end));
                value
            }
            _ => {
                if self.timer.irq {
                    0x80
                } else {
                    0
                }
            }
        }
    }

    /// A write to the 6530's I/O; the timer set ends the slice when it runs out.
    fn io_write(&mut self, pins: &mut Pins, offset: u16, value: u8) {
        match offset & 0x0f {
            0x0 | 0x8 => self.pa_out = value,
            0x1 | 0x9 => self.pa_ddr = value,
            0x2 | 0xa => {
                self.pb_out = value;
                self.mux = self.pb() & 7;
            }
            0x3 | 0xb => {
                self.pb_ddr = value;
                self.mux = self.pb() & 7;
            }
            o @ 0x4..=0x7 => self.timer.write(self.now, o, value, false),
            o @ 0xc..=0xf => self.timer.write(self.now, o, value, true),
            _ => {}
        }
        pins.set_deadline(pins.deadline.min(self.timer.end));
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
            0x0b80..=0x0bbf => self.riot_ram[usize::from(address & 0x3f)],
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
            0x0b80..=0x0bbf => self.riot_ram[usize::from(address & 0x3f)] = value,
            0x0b00..=0x0b3f => self.io_write(mem.pins, address, value),
            _ => {}
        }
        self.lines(mem.pins);
    }
}

impl Hardware for Io {
    fn next_event(&self) -> u64 {
        self.timer.end
    }

    fn advance(&mut self, _pins: &mut Pins, now: u64) {
        self.now = now;
        if now >= self.timer.end {
            self.timer.expire(now);
        }
    }

    /// The timer's interrupt, on PB7 while it is an input.
    fn lines(&self, pins: &mut Pins) {
        pins.set_irq(if self.pb_ddr & 0x80 == 0 {
            self.timer.enabled && self.timer.irq
        } else {
            self.pb_out & 0x80 == 0
        });
    }
}

/// A segment lit for this share of a look is on: four digits and the keys share the time.
const LIT: f32 = 0.03;

/// What the display showed over a look.
#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    duty: Duty<32>,
    leds: u8,
}

impl Display {
    /// The four digits, left to right, as 7-segment patterns (bit 0: segment a … bit 6: g).
    pub fn digits(&self) -> [u8; 4] {
        [0u32, 1, 2, 3].map(|row| {
            (0..7u32)
                .filter(|&col| self.duty.lit(row, col, LIT))
                .fold(0, |d, col| d | 1 << col)
        })
    }

    /// The move shown: its two squares.
    pub fn squares(&self) -> Option<(Square, Square)> {
        let d = self.digits();
        Some((
            crate::keypad::square_shown(d[0], d[1])?,
            crate::keypad::square_shown(d[2], d[3])?,
        ))
    }

    /// The LED `n` (0 and 1 on port B, 2 the LOSE LED on port A).
    pub fn led(&self, n: u8) -> bool {
        self.leds >> n & 1 != 0
    }
}

/// A Chessmate, its time counted in its own cycles.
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
    /// The machine switched on, from its set's ROMs in order (`rom::load_set`): the program's
    /// 4 KB, then the 6530's 1 KB.
    pub fn new(set: &[u8]) -> Machine {
        let mut rom = [0xff; 0x1400];
        if set.len() >= 0x1400 {
            rom[..0x400].copy_from_slice(&set[0x1000..0x1400]);
            rom[0x400..].copy_from_slice(&set[..0x1000]);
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
            riot_ram: [0; 0x40],
            pa_out: 0,
            pa_ddr: 0,
            pb_out: 0,
            pb_ddr: 0,
            timer: Timer::new(),
            mux: 7,
            keys: [0; 2],
            now: 0,
            digits: Matrix::new(8),
            led_data: 0,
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
        let (line, bit) = key.line_bit();
        self.core.io_mut().keys[line] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.io_mut().keys[line] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// The display since the last look.
    pub fn display(&mut self) -> Display {
        let now = self.core.cycles();
        let io = self.core.io_mut();
        Display {
            duty: io.digits.look(now),
            leds: io.led_data,
        }
    }

    /// The display over a look.
    pub fn look_display(&mut self, stop: &dyn Fn() -> bool) -> Result<Display, Halt> {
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

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to, target};
use crate::keypad::{self, Keypad, LOOK};

/// How long a finger stays on a key.
const FINGER: f64 = 1.0;

impl Keypad for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let (from, to) = self.display().squares()?;
        move_from_to(position, from, to, None)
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
    ) -> Option<Shown> {
        keypad::answer(self, position, longest, stop)
    }
}

/// The machine switched on (New Game) and set to `level`.
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    if level != 4 {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A level, 1 to 8.
fn parse_level(level: &str) -> Option<u8> {
    level
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|l| (1..=8).contains(l))
}

/// A Chessmate playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Chessmate {
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl Chessmate {
    /// The machine from its set's ROMs in order (`rom::load_set`), at `level` (1 to 8; 4 when
    /// switched on).
    pub fn new(set: &[u8], level: &str) -> Chessmate {
        Chessmate {
            fresh: Machine::new(set),
            level: parse_level(level).unwrap_or(4),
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

impl Engine for Chessmate {
    fn name(&self) -> &str {
        NAME
    }

    /// `Level`: 1 to 8.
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
