//! Applied Concepts Great Game Machine chess cartridges. Hardware after
//! MAME's `appliedconcepts/ggm.cpp` (BSD-3-Clause, hap, thanks to bataais
//! and Berger). Key sequences and VFD characters after Sandro Ronco's
//! `ggm_boris25`, `ggm_morphy` and `ggm_steinitz` interfaces.
//!
//! A 2 MHz 6502 with 2 KB of battery RAM. The VIA scans the keyboard and
//! multiplexes the eight digits, sending their segments through two 74164s.
//! The program and any additional memory are on the cartridge.

use std::sync::Arc;

use shakmaty::{Chess, Color, File, Move, Position, Rank, Role, Square};

use crate::cpu::bus65::{Io65, Mem, Memory, Pins};
use crate::cpu::run::m6502::{self, Chip, Core, Hardware};
use crate::devices::leds::LedMatrix;
use crate::devices::via6522::{Output, Via6522};
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown};
use crate::opponent::Program;
use crate::player::keypad::{self, KEY, Keypad};
use crate::rom::VerifiedSet;

const CLOCK: u64 = 2_000_000;

models! {
    pub enum Model {
        Boris = "boris25",
        Morphy = "morphy",
        Sandy = "sandy",
        Steinitz = "steinitz",
    }
}

impl Model {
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
    let max = match model {
        Model::Boris => 6,
        Model::Morphy | Model::Sandy => 8,
        Model::Steinitz => 9,
    };
    crate::opponent::number_in(level, 0..=max)
}

#[derive(Clone)]
struct Io {
    via: Via6522,
    digits: LedMatrix<128>,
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
            .drive(now, u32::from(self.via.port_a()), u32::from(segments));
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
pub(crate) struct Machine {
    model: Model,
    core: Core<Io>,
}

debug_by_time!(Machine);

impl Machine {
    pub(crate) fn new(model: Model, set: &VerifiedSet) -> Machine {
        let mut mem = Memory::new(Arc::from(set.bytes()), 0x1000);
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
            via: Via6522::default(),
            digits: LedMatrix::new(16),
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
                .filter(|&bit| duty.lit(row, bit, 0.02))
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
        m6502::run(&mut self.core, (seconds * CLOCK as f64) as u64, stop)
    }

    fn seconds(&self) -> f64 {
        self.core.cycles() as f64 / CLOCK as f64
    }
}

impl Hands for Machine {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Refused);
        }
        let from = m.from().ok_or(Halt::Refused)?;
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
    ) -> Result<Shown, FollowError> {
        keypad::answer(self, position, longest, stop)
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = u8;

    fn level(&self, text: &str) -> Option<u8> {
        level_number(self.model, text)
    }

    fn first_level(&self) -> u8 {
        self.model.first()
    }

    fn begin(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let boot = match self.model {
            Model::Boris => 12.0,
            Model::Morphy | Model::Sandy => 4.0,
            Model::Steinitz => 3.0,
        };
        self.run(boot, stop)?;
        if level != 1 {
            self.press(Key::Level, stop)?;
            self.run(KEY, stop)?;
            self.press(Key::Number(level), stop)?;
            self.press(Key::Enter, stop)?;
            self.run(KEY, stop)?;
        }
        Ok(())
    }
}
