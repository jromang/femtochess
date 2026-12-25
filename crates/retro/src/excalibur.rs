//! Mephisto Excalibur, including the 1983 WCCC program. Hardware from MAME
//! hegenerglaser/excalibur.cpp (BSD-3-Clause, hap). Keys and promotion follow
//! Sandro Ronco's excal.lua.
use crate::brikett::Lcd;
use crate::pia::{Pia, Written};
use crate::run68k::{Leds, ranks_of};
use std::sync::Arc;
use std::time::Duration;

use m68k::{Processor, Size};
use shakmaty::{Bitboard, Square};

use crate::bus68k::{self, Bus68k, Io68k, Pins};
pub use crate::follow::Halt;
use crate::mephisto::{Key, segment_char};
use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};
use crate::sensors::{self, FINGER, SensorBoard};
// MAME's effective clock, allowing for bus arbitration and wait states.
const CLOCK: u64 = 5_000_000;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Excal,
    Excaltm,
}
impl Model {
    pub const ALL: [Self; 2] = [Self::Excal, Self::Excaltm];
    pub fn of_set(set: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.set() == set)
    }
    pub fn set(self) -> &'static str {
        match self {
            Self::Excal => "excal",
            Self::Excaltm => "excaltm",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Excal => "Mephisto Excalibur 1983",
            Self::Excaltm => "Mephisto Excalibur WCCC 1983",
        }
    }
}
#[derive(Clone, Default)]
struct Io {
    now: u64,
    pia: Pia,
    lcd: Lcd,
    mux: u8,
    leds: u8,
    seen: Leds,
    occupied: Bitboard,
    keys: [u8; 4],
    // Both programs use PTM timer 3 in continuous mode, internal clock / 8.
    high: u8,
    tick: u64,
}
impl Io {
    fn sensors(&self) -> u8 {
        let mut data = 0xff;
        for rank in 0..8 {
            if self.mux & (1 << rank) == 0 {
                data &= !((self.occupied.0 >> (8 * rank)) as u8);
            }
        }
        data
    }
    fn read8(&self, a: u32) -> u8 {
        match a {
            0x05c000..=0x05ffff if a & 1 != 0 => self.pia.read((a >> 1) as u16, 0xff, 0xff),
            0x100000..=0x1fffff if a & 1 != 0 => self.sensors(),
            0x400000..=0x4fffff if a & 1 != 0 => {
                self.keys.iter().enumerate().fold(0, |bits, (i, &k)| {
                    if a & (2 << i) == 0 { bits | k } else { bits }
                })
            }
            _ => 0xff,
        }
    }
    fn write8(&mut self, pins: &mut Pins, a: u32, v: u8) {
        let now = self.now + u64::from(pins.elapsed);
        match a {
            0x04c000..=0x04ffff => match a & 15 {
                13 => self.high = v,
                15 => {
                    // Writing the low byte reloads the PTM and clears the interrupt.
                    let latch = u16::from_be_bytes([self.high, v]);
                    self.tick = now + (1 + u64::from(latch)) * (CLOCK * 8 / 800_000);
                    pins.ipl = 0;
                }
                _ => {}
            },
            0x05c000..=0x05ffff if a & 1 != 0 => {
                if let Written::A(out) = self.pia.write((a >> 1) as u16, v) {
                    self.lcd.set_common(now, out & 1 != 0);
                }
            }
            0x200000..=0x2fffff if a & 1 == 0 => self.mux = v,
            0x300000..=0x3fffff if a & 1 == 0 => self.leds = v,
            0x800000..=0x8fffff if a & 1 == 0 => self.lcd.write(now, v),
            _ => {}
        }
    }
}
impl Io68k for Io {
    fn read(&mut self, _: &mut Pins, a: u32, size: Size) -> u32 {
        (0..size.bytes()).fold(0, |v, i| v << 8 | u32::from(self.read8(a + i)))
    }
    fn write(&mut self, pins: &mut Pins, a: u32, size: Size, value: u32) {
        for i in 0..size.bytes() {
            self.write8(pins, a + i, (value >> (8 * (size.bytes() - 1 - i))) as u8);
        }
    }
}
#[derive(Clone)]
pub struct Machine {
    cpu: Processor,
    rom: Arc<[u8; 65536]>,
    ram: Vec<u8>,
    pins: Pins,
    io: Io,
}
impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("time", &self.seconds())
            .field("display", &self.display_text())
            .finish_non_exhaustive()
    }
}
impl Machine {
    pub fn new(set: &[u8]) -> Self {
        let mut bytes = Vec::with_capacity(65536);
        for pair in set.as_chunks::<0x8000>().0.iter().take(2) {
            let (even, odd) = pair.split_at(0x4000);
            bytes.extend(even.iter().zip(odd).flat_map(|(&e, &o)| [e, o]));
        }
        let mut m = Self {
            cpu: Processor::new(m68k::Model::M68000),
            rom: bus68k::rom(&bytes, 0xff),
            ram: vec![0; 0x20000],
            pins: Pins::default(),
            io: Io {
                mux: 0xff,
                occupied: Chess::default().board().occupied(),
                tick: u64::MAX,
                ..Io::default()
            },
        };
        let (cpu, mut bus) = m.bus();
        cpu.reset(&mut bus);
        m
    }
    fn bus(&mut self) -> (&mut Processor, Bus68k<'_>) {
        (
            &mut self.cpu,
            Bus68k::new(0xffffff, &mut self.pins, &mut self.io)
                .rom(0, &self.rom[..8], 0)
                .ram(0, &mut self.ram, 0)
                .rom(0x20000, &self.rom[..], 0),
        )
    }
    pub fn seconds(&self) -> f64 {
        self.io.now as f64 / CLOCK as f64
    }
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.io.now + (seconds * CLOCK as f64) as u64;
        while self.io.now < end {
            if self.io.now >= self.io.tick {
                self.pins.ipl = 4;
                self.io.tick = u64::MAX;
            }
            let count = (end.min(self.io.tick) - self.io.now).min(4099) as u32;
            let (cpu, mut bus) = self.bus();
            self.io.now += u64::from(bus68k::run_slice(cpu, &mut bus, count));
            self.io.seen.sample(
                ranks_of(self.io.mux) & u64::from(self.io.leds).wrapping_mul(0x0101010101010101),
            );
            if bus68k::halted(&self.cpu) {
                return Err(Halt::Crashed);
            }
            if stop() {
                return Err(Halt::Stopped);
            }
        }
        Ok(())
    }
    pub fn start(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1., stop)?;
        if level != 3 {
            for key in [Key::Lev, Key::digit(level), Key::Ent] {
                self.press(key, 0.5, stop)?;
            }
        }
        Ok(())
    }
    fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (bank, bit) = match key {
            Key::Cl => (0, 1),
            Key::A1 => (0, 2),
            Key::Ent => (0, 4),
            Key::B2 => (0, 8),
            Key::Info => (1, 1),
            Key::C3 => (1, 2),
            Key::Lev => (1, 4),
            Key::D4 => (1, 8),
            Key::Pos => (2, 1),
            Key::E5 => (2, 2),
            Key::Black => (2, 4),
            Key::F6 => (2, 8),
            Key::White => (3, 1),
            Key::G7 => (3, 2),
            Key::Mem => (3, 4),
            Key::H8 => (3, 8),
        };
        self.io.keys[bank] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io.keys[bank] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Lifts the piece on `square` (or puts one there), then waits `seconds`.
    pub fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.io.occupied.set(square, occupied);
        self.run(seconds, stop)
    }

    pub fn display(&self) -> [u8; 4] {
        self.io.lcd.digits(self.io.now)
    }
    /// The display as text: 7-segment patterns read as letters and digits, `?` otherwise.
    pub fn display_text(&self) -> String {
        self.display()
            .iter()
            .map(|&d| segment_char(d & 0x7f))
            .collect()
    }
}
impl SensorBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::press(self, key, seconds, stop)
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

    fn display_text(&self) -> String {
        Machine::display_text(self)
    }

    fn display(&self) -> [u8; 4] {
        Machine::display(self)
    }
    fn promotion_pages(&self) -> Option<(&'static [Key], Key, Key)> {
        Some((&[Key::Info, Key::A1], Key::White, Key::Info))
    }
    fn promotion_key(&self, role: Role) -> Key {
        match role {
            Role::Rook => Key::E5,
            Role::Bishop => Key::D4,
            Role::Knight => Key::C3,
            _ => Key::F6,
        }
    }

    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let lit = self.io.seen.take();
        let from = (lit & position.us()).single_square()?;
        let to = (lit & !position.us()).single_square()?;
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
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        sensors::play(self, position, m, stop)
    }

    /// ENT.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Ent, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        sensors::answer(self, position, longest, stop)
    }
}
#[derive(Clone, Debug)]
pub struct Excalibur {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}
fn level_number(level: &str) -> Option<u8> {
    level.parse().ok().filter(|n| (0..=9).contains(n))
}
impl Excalibur {
    pub fn new(model: Model, set: &[u8], level: &str) -> Self {
        Self {
            model,
            fresh: Machine::new(set),
            level: level_number(level).unwrap_or(0),
            follower: Follower::default(),
        }
    }
    pub fn find(
        &mut self,
        position: &Chess,
        history: &[Chess],
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        self.find_within(position, history, crate::follow::LONGEST, stop)
    }
    pub fn find_within(
        &mut self,
        position: &Chess,
        history: &[Chess],
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        self.follower.find(
            || {
                let mut machine = self.fresh.clone();
                machine.start(self.level, stop)?;
                Ok(machine)
            },
            position,
            history,
            longest,
            stop,
        )
    }
}
impl Engine for Excalibur {
    fn name(&self) -> &str {
        self.model.name()
    }
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if name.eq_ignore_ascii_case("level")
            && let Some(n) = level_number(value)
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
