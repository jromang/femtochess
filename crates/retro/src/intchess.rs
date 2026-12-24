//! Intelligent Games' Intelligent Chess (1980, made by SciSys), by the people behind the Super
//! System III and the Mark V. The hardware follows MAME's driver
//! (`src/mame/saitek/intchess.cpp`, BSD-3-Clause, copyright hap, thanks to Berger, Achim):
//!
//! - a 6502 at about 1.1 MHz (a 4.43 MHz PAL crystal divided by 4), 2 KB of RAM, the program's
//!   8 KB at `$4000`; a 6522 VIA whose timers interrupt the CPU;
//! - an MM74C923 encoder scanning twenty keys 500 times a second: a key's code read at `$1000`,
//!   its data-available line on CA2 and PB4;
//! - four 7-segment digits that show the moves, multiplexed on the VIA's ports;
//! - a television picture of the board, its frames on CB2 (50 a second; the picture itself is
//!   left out, as is the cassette).
//!
//! Played as Sandro Ronco's `mame-chessengine` interface plays it (BSD-3-Clause): Reset, New
//! Game, Level until the display shows the level, Enter; a move typed as its two squares and
//! Enter; Enter to start as White. It always promotes to a queen.
//!
//! The ROMs are the user's own (`engines/retro/intchess.zip` on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory, Pins};
use shakmaty::Square;

pub use crate::follow::Halt;
use crate::leds::{Duty, Matrix};
use crate::m6502::{self, Chip, Core, Every, Hardware};
use crate::via::{Output, Via};

/// The CPU clock: the PAL crystal (4.433619 MHz) divided by 4.
pub const CLOCK: u64 = 1_108_405;

/// The MAME set, the name on the card.
pub const SET: &str = "intchess";

/// The machine's name for the screens.
pub const NAME: &str = "Intelligent Chess 1980";

/// The keys: (the encoder's X line, its Y bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A to H, 1 to 8: a file or a rank, by its number (1 to 8); also the pieces and colours.
    Square(u8),
    /// Level, Clear Square.
    Level,
    Clear,
    Flash,
    /// New Game, Clear Board.
    NewGame,
    Enter,
    TakeBack,
    Mode,
    Find,
    NextBest,
    Record,
    Place,
    Step,
}

impl Key {
    fn x_y(self) -> (usize, u8) {
        match self {
            Key::Square(n) => {
                let n = n.clamp(1, 8) - 1;
                (usize::from(n & 3), 1 << (n >> 2))
            }
            Key::Level => (0, 0x04),
            Key::Clear => (0, 0x08),
            Key::Flash => (0, 0x10),
            Key::NewGame => (1, 0x04),
            Key::Enter => (1, 0x08),
            Key::TakeBack => (1, 0x10),
            Key::Mode => (2, 0x04),
            Key::Find => (2, 0x08),
            Key::NextBest => (2, 0x10),
            Key::Record => (3, 0x04),
            Key::Place => (3, 0x08),
            Key::Step => (3, 0x10),
        }
    }
}

/// The MM74C923 keyboard encoder: it scans one line of keys at each tick, and holds the first
/// key found until it is let go.
#[derive(Clone, Copy, Debug, Default)]
struct Encoder {
    x: u8,
    y: u8,
    inhibit: bool,
    data: u8,
    next_data: u8,
    da: bool,
    next_da: bool,
}

impl Encoder {
    /// A scan: the outputs latched from the last one, the next line looked at (`keys`: the keys
    /// held, by line, a bit each); whether data-available changed.
    fn scan(&mut self, keys: &[u8; 4]) -> bool {
        self.data = self.next_data;
        let changed = self.da != self.next_da;
        self.da = self.next_da;
        if !self.inhibit {
            self.x = (self.x + 1) & 3;
        }
        let held = keys[usize::from(self.x)];
        if self.inhibit {
            if held >> self.y & 1 == 0 {
                self.inhibit = false;
                self.next_da = false;
            }
        } else if let Some(y) = (0..5u8).rev().find(|&y| held >> y & 1 != 0) {
            self.inhibit = true;
            self.next_da = true;
            self.y = y;
            self.next_data = y << 2 | self.x;
        }
        changed
    }
}

/// Everything the CPU sees: memory, the VIA, the encoder.
#[derive(Clone)]
struct Io {
    vram: [u8; 0x100],
    via: Via,
    encoder: Encoder,
    keys: [u8; 4],
    scan: Every,
    frame: Every,
    now: u64,
    /// The digits: four rows (PB0–PB3) of segments (port A).
    digits: Matrix<32>,
}

impl Io {
    fn update_digits(&mut self) {
        let segments = (!self.via.port_a()).reverse_bits();
        let rows = self.via.port_b() & 0x0f;
        self.digits
            .set(self.now, u32::from(rows), u32::from(segments & 0x7f));
    }

    fn via_read(&mut self, address: u16) -> u8 {
        let pb = if self.encoder.da { 0x10 } else { 0 };
        self.via.read(address, self.now, 0xff, pb)
    }

    /// A write to the VIA: the slice ends at its next event (a timer set).
    fn via_write(&mut self, pins: &mut Pins, address: u16, value: u8) {
        if self.via.write(address, value, self.now) != Output::None {
            self.update_digits();
        }
        pins.set_deadline(pins.deadline.min(self.via.next_event()));
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.now = mem.pins.now();
        let address = address & 0x7fff;
        let value = match address {
            0x0000..=0x0fff => mem.ram[usize::from(address & 0x7ff)],
            0x4000..=0x7fff => mem.rom[usize::from(address & 0x1fff)],
            0x1000 => self.encoder.data,
            0x1800..=0x18ff => self.vram[usize::from(address & 0xff)],
            0x2800..=0x280f => self.via_read(address),
            _ => 0,
        };
        self.lines(mem.pins);
        value
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.now = mem.pins.now();
        let address = address & 0x7fff;
        match address {
            0x0000..=0x0fff => mem.ram[usize::from(address & 0x7ff)] = value,
            0x1800..=0x18ff => self.vram[usize::from(address & 0xff)] = value & 0x0f,
            0x2800..=0x280f => self.via_write(mem.pins, address, value),
            _ => {}
        }
        self.lines(mem.pins);
    }
}

impl Hardware for Io {
    fn next_event(&self) -> u64 {
        self.via
            .next_event()
            .min(self.scan.at())
            .min(self.frame.at())
    }

    fn advance(&mut self, _pins: &mut Pins, now: u64) {
        self.now = now;
        if self.via.advance(now) != Output::None {
            self.update_digits();
        }
        if self.scan.due(now) && self.encoder.scan(&self.keys) {
            self.via.set_ca2(self.encoder.da);
        }
        // A frame: the picture's vertical blank on CB2.
        if self.frame.due(now) {
            self.via.set_cb2(true);
            self.via.set_cb2(false);
        }
    }

    /// The VIA's interrupt.
    fn lines(&self, pins: &mut Pins) {
        pins.set_irq(self.via.irq());
    }
}

/// A segment lit for this share of a look is on: four digits share the time.
const LIT: f32 = 0.03;

/// What the display showed over a look.
#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    duty: Duty<32>,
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
}

/// An Intelligent Chess, its time counted in its own cycles.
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
    /// two 4 KB ROMs (the picture's sprites after them left out).
    pub fn new(set: &[u8]) -> Machine {
        let mut rom = [0xff; 0x2000];
        let n = set.len().min(0x2000);
        rom[..n].copy_from_slice(&set[..n]);
        let mut mem = Memory::new(Arc::new(rom), 0x800);
        // 15 address lines: the 32 KB seen twice.
        for base in [0x0000, 0x8000] {
            mem.map.ram(base, base + 0x0fff, |a| usize::from(a & 0x7ff));
            mem.map
                .rom(base + 0x4000, base + 0x7fff, |a| usize::from(a & 0x1fff));
        }
        let io = Io {
            vram: [0; 0x100],
            via: Via::default(),
            encoder: Encoder::default(),
            keys: [0; 4],
            scan: Every::new(CLOCK, 500.0),
            frame: Every::new(CLOCK, 50.0),
            now: 0,
            digits: Matrix::new(8),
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
        let (x, y) = key.x_y();
        self.core.io_mut().keys[x] |= y;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.io_mut().keys[x] &= !y;
        self.run(seconds / 3.0, stop)
    }

    /// Reset: the CPU and the VIA.
    pub fn reset(&mut self) {
        self.core.io_mut().via = Via::default();
        self.core.reset();
    }

    /// The display since the last look.
    pub fn display(&mut self) -> Display {
        let now = self.core.cycles();
        Display {
            duty: self.core.io_mut().digits.look(now),
        }
    }

    /// The display over a look.
    pub fn look_display(&mut self, stop: &dyn Fn() -> bool) -> Result<Display, Halt> {
        self.display();
        self.run(LOOK * 2.0, stop)?;
        Ok(self.display())
    }

    /// Level until the display shows `level` (`L`, then its number), then Enter.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        const DIGITS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x67];
        let tens = if level > 9 { 0x06 } else { 0 };
        let units = DIGITS[usize::from(level % 10)];
        let mut taken = false;
        for _ in 0..16 {
            self.press(Key::Level, FINGER, stop)?;
            let d = self.look_display(stop)?.digits();
            if d[0] == 0x38 && d[2] == tens && d[3] == units {
                taken = true;
                break;
            }
        }
        self.press(Key::Enter, FINGER, stop)?;
        Ok(taken)
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to, target};
use crate::keypad::{self, Keypad, LOOK, square_shown};

/// How long a finger stays on a key.
const FINGER: f64 = 0.5;

impl Keypad for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The move the display shows (its two squares); blank while it thinks.
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let d = self.display().digits();
        let from = square_shown(d[0], d[1])?;
        let to = square_shown(d[2], d[3])?;
        move_from_to(position, from, to, None)
    }
}

impl Machine {
    /// Types `square`: its file's key, its rank's.
    fn type_square(&mut self, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Square(u8::from(square.file()) + 1), FINGER, stop)?;
        self.press(Key::Square(u8::from(square.rank()) + 1), FINGER, stop)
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
    /// The move typed: its two squares (a castling's king's), Enter.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(from) = m.from() else {
            return Ok(());
        };
        self.type_square(from, stop)?;
        self.type_square(target(position, m), stop)?;
        self.press(Key::Enter, FINGER, stop)
    }

    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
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

/// The machine switched on, reset, New Game pressed and set to `level`.
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(0.5, stop)?;
    m.reset();
    m.run(0.5, stop)?;
    m.press(Key::NewGame, FINGER, stop)?;
    m.run(0.5, stop)?;
    if level != 1 {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A level, 1 to 13.
fn parse_level(level: &str) -> Option<u8> {
    level
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|l| (1..=13).contains(l))
}

/// An Intelligent Chess playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct IntelligentChess {
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl IntelligentChess {
    /// The machine from its set's ROMs in order (`rom::load_set`), at `level` (1 to 13).
    pub fn new(set: &[u8], level: &str) -> IntelligentChess {
        IntelligentChess {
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

impl Engine for IntelligentChess {
    fn name(&self) -> &str {
        NAME
    }

    /// `Level`: 1 to 13.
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
