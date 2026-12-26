//! Mephisto Excalibur, including the 1983 WCCC program. Hardware from MAME
//! hegenerglaser/excalibur.cpp (BSD-3-Clause, hap). Keys and promotion follow
//! Sandro Ronco's excal.lua.
use crate::devices::board::START;
use crate::devices::led_sampler::{BOARD_SHARE, LedSampler};
use crate::devices::pia6821::Pia6821;
use crate::devices::seg7;
use crate::machines::mephisto::brikett::Lcd;
use crate::machines::mephisto::panel::{Panel, Question};
use crate::opponent::{Program, number_in};
use crate::rom::VerifiedSet;
use std::sync::Arc;

use m68k::{Processor, Size};
use shakmaty::{Bitboard, Square};

use crate::cpu::bus68k::{self, Bus68k, Io68k, Pins};
pub use crate::follow::Halt;
use crate::machines::mephisto::panel::Key;
use shakmaty::{Chess, Move, Role};

use crate::follow::{Clocked, FollowError, Hands, Shown, move_from_to};
use crate::player::sensors::{self, FINGER, SensorBoard};
// MAME's effective clock, allowing for bus arbitration and wait states.
const CLOCK: u64 = 5_000_000;
models! {
    pub enum Model {
        Excal = "excal",
        Excaltm = "excaltm",
    }
}

#[derive(Clone, Default)]
struct Io {
    now: u64,
    pia: Pia6821,
    lcd: Lcd,
    mux: u8,
    leds: u8,
    seen: LedSampler<8, 64>,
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
    fn read8(&mut self, a: u32) -> u8 {
        match a {
            0x05c000..=0x05ffff if a & 1 != 0 => self.pia.read((a >> 1) as u16, 0xff, 0xff).0,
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
                if self.pia.write((a >> 1) as u16, v).a {
                    self.lcd.set_common(now, self.pia.port_a(0xff) & 1 != 0);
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
    pub fn new(_: Model, set: &VerifiedSet) -> Self {
        let mut bytes = Vec::with_capacity(65536);
        for pair in set.bytes().as_chunks::<0x8000>().0.iter().take(2) {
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
                occupied: START,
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
    pub(crate) fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.io.occupied.set(square, occupied);
        self.run(seconds, stop)
    }

    pub(crate) fn display(&self) -> [u8; 4] {
        self.io.lcd.digits(self.io.now)
    }
    /// The display as text: 7-segment patterns read as letters and digits, `?` otherwise.
    pub(crate) fn display_text(&self) -> String {
        self.display()
            .iter()
            .map(|&d| seg7::character(d & 0x7f))
            .collect()
    }
}
impl Panel for Machine {
    fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::press(self, key, seconds, stop)
    }

    fn display(&self) -> [u8; 4] {
        Machine::display(self)
    }
}

impl SensorBoard for Machine {
    fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::set_square(self, square, occupied, seconds, stop)
    }

    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let lit = self.io.seen.take(BOARD_SHARE).squares();
        let (from, to) = sensors::two_lit(position, lit)?;
        move_from_to(position, from, to, None)
    }

    fn before_move(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.clear_time(stop)
    }

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.tell_promotion(role, stop)
    }

    /// INFO, 1, then 0 to the next page, INFO to close (Ronco's interface).
    fn promotion_asked(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<Role>, Halt> {
        let question = Question {
            open: &[Key::Info, Key::A1],
            next: Key::White,
            close: Key::Info,
        };
        self.ask_promotion(&question, stop)
    }
}
impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.io.now + (seconds * CLOCK as f64) as u64;
        while self.io.now < end {
            if self.io.now >= self.io.tick {
                self.pins.ipl = 4;
                self.io.tick = u64::MAX;
            }
            let count = (end.min(self.io.tick) - self.io.now).min(4099) as u32;
            let (cpu, mut bus) = self.bus();
            self.io.now += u64::from(bus68k::run_slice(cpu, &mut bus, count));
            self.io
                .seen
                .sample(u32::from(!self.io.mux), u32::from(self.io.leds));
            if bus68k::halted(&self.cpu) {
                return Err(Halt::Crashed);
            }
            if stop() {
                return Err(Halt::Stopped);
            }
        }
        Ok(())
    }

    fn seconds(&self) -> f64 {
        self.io.now as f64 / CLOCK as f64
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
    ) -> Result<Shown, FollowError> {
        sensors::answer(self, position, longest, stop)
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = u8;

    fn level(&self, text: &str) -> Option<u8> {
        number_in(text, 0..=9)
    }

    fn first_level(&self) -> u8 {
        0
    }

    fn begin(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.start(level, stop)
    }
}
