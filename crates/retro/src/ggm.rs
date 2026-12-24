//! Applied Concepts Great Game Machine chess cartridges. Hardware after
//! MAME's `appliedconcepts/ggm.cpp` (BSD-3-Clause, hap, thanks to bataais
//! and Berger). Key sequences and VFD characters after Sandro Ronco's
//! `ggm_boris25`, `ggm_morphy` and `ggm_steinitz` interfaces.
//!
//! A 2 MHz 6502 with 2 KB of battery RAM. The VIA scans the keyboard and
//! multiplexes the eight digits, sending their segments through two 74164s.
//! The program and any additional memory are on the cartridge.

use std::sync::Arc;
use std::time::Duration;

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Color, File, Move, Position, Rank, Role, Square};

use crate::bus65::{Io65, Mem, Memory, Pins};
use crate::follow::{Clocked, Follower, Halt, Hands, Shown};
use crate::keypad::{self, KEY, Keypad};
use crate::leds::Matrix;
use crate::m6502::{self, Chip, Core, Hardware};
use crate::via::{Output, Via};

const CLOCK: u64 = 2_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Boris,
    Morphy,
    Sandy,
    Steinitz,
}

impl Model {
    pub const ALL: [Model; 4] = [Self::Boris, Self::Morphy, Self::Sandy, Self::Steinitz];

    pub fn set(self) -> &'static str {
        match self {
            Self::Boris => "boris25",
            Self::Morphy => "morphy",
            Self::Sandy => "sandy",
            Self::Steinitz => "steinitz",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Boris => "Boris 2.5 1980",
            Self::Morphy => "Morphy 1981",
            Self::Sandy => "Sandy 1981",
            Self::Steinitz => "Steinitz 1982",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Self::ALL.into_iter().find(|m| m.set() == set)
    }

    fn first(self) -> u8 {
        match self {
            Self::Boris | Self::Morphy => 0,
            Self::Sandy | Self::Steinitz => 1,
        }
    }
}

fn level_number(model: Model, level: &str) -> Option<u8> {
    let level = level.trim();
    if level.is_empty() {
        return Some(model.first());
    }
    let n: u8 = level.parse().ok()?;
    let max = match model {
        Model::Boris => 6,
        Model::Morphy | Model::Sandy => 8,
        Model::Steinitz => 9,
    };
    (n <= max).then_some(n)
}

#[derive(Clone)]
struct Io {
    via: Via,
    digits: Matrix<128>,
    shifted: u16,
    ca1_falls: u64,
    keys: [u8; 4],
}

impl Io {
    fn display(&mut self, now: u64) {
        let segments = [15, 7, 2, 11, 10, 3, 1, 9, 6, 14, 12, 5, 0, 4, 13, 8]
            .into_iter()
            .fold(0u16, |out, bit| out << 1 | (self.shifted >> bit & 1));
        self.digits
            .set(now, u32::from(self.via.port_a()), u32::from(segments));
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        if !(0x8000..0xc000).contains(&address) {
            return 0;
        }
        let rows = self.via.port_a();
        let pressed = self
            .keys
            .iter()
            .enumerate()
            .filter(|(i, _)| rows & (1 << i) != 0)
            .fold(0, |bits, (_, key)| bits | key);
        // PB1..5 active low, PB6 low for the Applied Concepts version.
        let value = self
            .via
            .read(address, mem.pins.now(), 0xff, 0xbf & !(pressed << 1));
        self.lines(mem.pins);
        value
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        if !(0x8000..0xc000).contains(&address) {
            return;
        }
        let now = mem.pins.now();
        let output = self.via.write(address, value, now);
        // Each transfer shifts a byte MSB first. The program blanks the
        // display between digits, so the intermediate bit patterns are dark.
        if address & 15 == 10
            && let Some(byte) = self.via.shift_out()
        {
            self.shifted = self.shifted << 8 | u16::from(byte);
            self.display(now);
        } else if matches!(output, Output::A(_)) {
            self.display(now);
        }
        mem.pins
            .set_deadline(mem.pins.deadline.min(self.via.next_event()));
        self.lines(mem.pins);
    }
}

impl Hardware for Io {
    fn next_event(&self) -> u64 {
        self.via.next_event().min(self.ca1_falls)
    }
    fn advance(&mut self, _: &mut Pins, now: u64) {
        self.via.advance(now);
        if now >= self.ca1_falls {
            self.via.ca1_edge(false);
            self.ca1_falls = u64::MAX;
        }
    }
    fn lines(&self, pins: &mut Pins) {
        pins.set_irq(self.via.irq());
    }
}

enum Key {
    Number(u8),
    Level,
    Colour,
    Enter,
}

#[derive(Clone)]
struct Machine {
    model: Model,
    core: Core<Io>,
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
    fn new(model: Model, set: &[u8]) -> Machine {
        let mut mem = Memory::new(Arc::from(set), 0x1000);
        for base in [0x0000, 0x1000, 0x2000, 0x3000] {
            mem.map.ram(base, base + 0x7ff, |a| usize::from(a & 0x7ff));
            if model == Model::Steinitz {
                mem.map
                    .ram(base + 0x800, base + 0xfff, |a| usize::from(a & 0xfff));
            }
        }
        if model == Model::Steinitz {
            mem.map.rom(0x4000, 0x7fff, |a| usize::from(a - 0x4000));
            mem.map.rom(0xe000, 0xffff, |a| usize::from(a - 0xa000));
        } else {
            for base in [0x4000, 0xc000] {
                mem.map
                    .rom(base, base + 0x3fff, |a| usize::from(a & 0x1fff));
            }
        }
        let io = Io {
            via: Via::default(),
            digits: Matrix::new(16),
            shifted: 0,
            // The cold-start pulse distinguishes a new game from the MEM switch.
            ca1_falls: CLOCK / 100,
            keys: [0; 4],
        };
        Machine {
            model,
            core: Core::new(Chip::Nmos, mem, io),
        }
    }

    fn seconds(&self) -> f64 {
        self.core.cycles() as f64 / CLOCK as f64
    }
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        m6502::run(&mut self.core, (seconds * CLOCK as f64) as u64, stop)
    }

    fn press(&mut self, key: Key, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (row, bit) = match key {
            Key::Number(n) => (usize::from(n / 5), n % 5),
            Key::Level => (3, 0),
            Key::Colour => (2, 1),
            Key::Enter => (3, 4),
        };
        self.core.io_mut().keys[row] = 1 << bit;
        let held = self.run(KEY, stop);
        self.core.io_mut().keys[row] = 0;
        held?;
        self.run(KEY, stop)
    }

    fn digits(&mut self) -> [u16; 8] {
        let now = self.core.cycles();
        let duty = self.core.io_mut().digits.look(now);
        std::array::from_fn(|row| {
            (0..14)
                .filter(|&bit| duty.lit(row as u32, bit, 0.02))
                .fold(0, |mask, bit| mask | (1 << bit))
        })
    }
}

fn square(file: u16, rank: u16) -> Option<Square> {
    let f = [0x0f7, 0x3cf, 0x039, 0x30f, 0x0f9, 0x0f1, 0x0bd, 0x0f6]
        .iter()
        .position(|&n| n == file)?;
    let r = [0x300, 0x0db, 0x0cf, 0x0e6, 0x0ed, 0x0fd, 0x007, 0x0ff]
        .iter()
        .position(|&n| n == rank)?;
    Some(Square::from_coords(
        File::new(f as u32),
        Rank::new(r as u32),
    ))
}

impl Keypad for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(seconds, stop)
    }
    fn seconds(&self) -> f64 {
        self.seconds()
    }
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let d = self.digits();
        let colour = if position.turn() == Color::White {
            1
        } else {
            8
        };
        if self.model != Model::Steinitz && d[5] != colour {
            return None;
        }
        keypad::move_shown(position, square(d[7], d[6]), square(d[4], d[3]))
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(seconds, stop)
    }
    fn seconds(&self) -> f64 {
        self.seconds()
    }
}

impl Hands for Machine {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Stopped);
        }
        let from = m.from().ok_or(Halt::Stopped)?;
        for sq in [from, crate::follow::target(position, m)] {
            self.press(Key::Number(u8::from(sq.file()) + 1), stop)?;
            self.press(Key::Number(u8::from(sq.rank()) + 1), stop)?;
        }
        self.press(Key::Enter, stop)?;
        self.run(0.25, stop)
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Colour, stop)?;
        self.run(0.25, stop)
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

fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    let boot = match m.model {
        Model::Boris => 12.0,
        Model::Morphy | Model::Sandy => 4.0,
        Model::Steinitz => 3.0,
    };
    m.run(boot, stop)?;
    if level != 1 {
        m.press(Key::Level, stop)?;
        m.run(KEY, stop)?;
        m.press(Key::Number(level), stop)?;
        m.press(Key::Enter, stop)?;
        m.run(KEY, stop)?;
    }
    Ok(m)
}

#[derive(Clone, Debug)]
pub struct Ggm {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl Ggm {
    pub fn new(model: Model, set: &[u8], level: &str) -> Ggm {
        let n = level_number(model, level).unwrap_or(model.first());
        Ggm {
            model,
            fresh: Machine::new(model, set),
            level: n,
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

impl Engine for Ggm {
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
        if let Some(n) = level_number(self.model, value)
            && n != self.level
        {
            self.level = n;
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
