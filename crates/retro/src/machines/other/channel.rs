//! SABA Schach. The cartridge runs entirely on the Channel F's F8 once
//! the console jumps past the header. Its 2 KiB RAM holds the chessboard.
use crate::cpu::f8::{Bus, Cpu};
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown, target};
use crate::opponent::Program;
use crate::rom::VerifiedSet;
use shakmaty::{Chess, Move, Square};
use std::sync::Arc;

models! {pub enum Model {Schach="schach"}}
const HZ: u64 = 2_000_000;
const ORIGIN: u16 = 0x1b86;
const DESTINATION: u16 = 0x1bc9;
const PUSH: u8 = 128;

#[derive(Clone)]
struct Console {
    rom: Arc<[u8]>,
    ram: Box<[u8; 2048]>,
    panel: u8,
    stick: u8,
    latch: [u8; 6],
}
impl Bus for Console {
    fn read(&mut self, a: u16) -> u8 {
        match a {
            0x800..=0x1fff => self.rom[usize::from(a - 0x800)],
            0x2800..=0x2fff => self.ram[usize::from(a - 0x2800)],
            _ => 0xff,
        }
    }
    fn write(&mut self, a: u16, v: u8) {
        if (0x2800..=0x2fff).contains(&a) {
            self.ram[usize::from(a - 0x2800)] = v;
        }
    }
    fn port_read(&mut self, port: u8) -> u8 {
        // During video writes bit 6 disconnects the left controller
        // and the two axial contacts of the right controller.
        let video = self.latch[0] & 64 != 0;
        let pins = match port {
            0 => !self.panel & 15,
            1 => !self.stick & if video { 63 } else { 255 },
            4 if !video => 255,
            _ => 0,
        };
        if port == 1 {
            self.stick = 0;
        }
        pins | self
            .latch
            .get(usize::from(port))
            .copied()
            .unwrap_or_default()
    }
    fn port_write(&mut self, port: u8, value: u8) {
        if let Some(latch) = self.latch.get_mut(usize::from(port)) {
            *latch = value;
        }
    }
}

#[derive(Clone)]
pub(crate) struct Machine {
    cpu: Cpu,
    console: Console,
}
debug_by_time!(Machine);

impl Machine {
    pub(crate) fn new(_: Model, set: &VerifiedSet) -> Option<Self> {
        let rom = set.bytes();
        if rom.len() != 6144 {
            return None;
        }
        Some(Self {
            cpu: Cpu::at_entry(0x802),
            console: Console {
                rom: Arc::from(rom),
                ram: Box::new([0; 2048]),
                panel: 0,
                stick: 0,
                latch: [0; 6],
            },
        })
    }

    fn panel(&mut self, key: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.console.panel = key;
        self.run(0.075, stop)?;
        self.console.panel = 0;
        self.run(0.15, stop)
    }

    fn until(&mut self, pc: u16, end: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        loop {
            if stop() {
                return Err(Halt::Stopped);
            }
            let until = end.min(self.cpu.cycles + 4096);
            while self.cpu.cycles < until {
                self.cpu.step(&mut self.console);
                if self.cpu.program_counter() == pc {
                    return Ok(());
                }
            }
            if self.cpu.cycles >= end {
                return Err(Halt::Refused);
            }
        }
    }

    fn cursor(
        &mut self,
        from: Square,
        to: Square,
        prompt: u16,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let end = self.cpu.cycles + HZ * 12;
        let dx = i16::from(u8::from(to.file())) - i16::from(u8::from(from.file()));
        let dy = i16::from(u8::from(to.rank())) - i16::from(u8::from(from.rank()));
        for (delta, negative, positive) in [(dx, 2, 1), (dy, 4, 8)] {
            for _ in 0..delta.unsigned_abs() {
                // The second scan in each pass updates the cursor.
                self.until(0x1a2c, end, stop)?;
                self.console.stick = if delta < 0 { negative } else { positive };
                self.until(prompt, end, stop)?;
            }
        }
        self.console.stick = PUSH;
        Ok(())
    }
}
impl Program for Machine {
    type Model = Model;
    type Level = ();
    fn first_level(&self) {}
    fn level(&self, text: &str) -> Option<()> {
        (text == "default").then_some(())
    }
    fn begin(&mut self, (): (), stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.until(0x143d, HZ * 5, stop)
    }
}
impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles.saturating_add((seconds * HZ as f64) as u64);
        while self.cpu.cycles < end {
            if stop() {
                return Err(Halt::Stopped);
            }
            let until = end.min(self.cpu.cycles + 4096);
            while self.cpu.cycles < until {
                self.cpu.step(&mut self.console);
            }
        }
        Ok(())
    }
    fn seconds(&self) -> f64 {
        self.cpu.cycles as f64 / HZ as f64
    }
}
impl Hands for Machine {
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.panel(4, stop)?;
        self.panel(8, stop)
    }
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.cpu.program_counter() != ORIGIN {
            self.panel(8, stop)?;
            self.until(ORIGIN, self.cpu.cycles + HZ * 15, stop)?;
        }
        let from = m.from().ok_or(Halt::Refused)?;
        self.cursor(Square::D5, from, ORIGIN, stop)?;
        self.until(DESTINATION, self.cpu.cycles + HZ * 3, stop)?;
        self.cursor(from, target(position, m), DESTINATION, stop)?;
        // After the second push a twist confirms the blinking move.
        self.until(0x1c0e, self.cpu.cycles + HZ * 3, stop)?;
        self.console.stick = 16;
        Ok(())
    }
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        let end = self.cpu.cycles.saturating_add((longest * HZ as f64) as u64);
        self.until(ORIGIN, end, stop)?;
        let m = crate::player::mailbox_reply(position, &self.console.ram[0x1d..])?;
        Ok(Shown {
            m,
            at: self.seconds(),
        })
    }
}
