//! Philips C7010. The NSC800 runs the chess program. A pair of byte
//! latches connects it to the Videopac keyboard and display cartridge.
use crate::cpu::z80::{Bus, Cpu};
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown, target};
use crate::opponent::{Program, number_in};
use crate::player::keypad::move_shown;
use crate::rom::VerifiedSet;
use shakmaty::{Chess, Color, Move, Position, Role, Square};
use std::sync::Arc;

models! { pub enum Model { Chess = "c7010" } }
const HZ: u64 = 4_433_619;
const RELEASE: u8 = 0xff;

#[derive(Clone)]
struct Module {
    rom: Arc<[u8]>,
    ram: Box<[u8; 2048]>,
    input: u8,
    output: Option<u8>,
    reads: u32,
}

impl Bus for Module {
    fn read(&mut self, a: u16) -> u8 {
        match a {
            0..=0x1fff => self.rom[usize::from(a)],
            0xe000.. => self.ram[usize::from(a & 0x7ff)],
            _ => 0xff,
        }
    }
    fn write(&mut self, a: u16, v: u8) {
        if a >= 0xe000 {
            self.ram[usize::from(a & 0x7ff)] = v;
        }
    }
    fn input(&mut self, _: u16) -> u8 {
        self.reads = self.reads.saturating_add(1);
        self.input
    }
    fn output(&mut self, _: u16, v: u8) {
        self.output = Some(v);
    }
}

#[derive(Clone)]
pub(crate) struct Machine {
    cpu: Cpu,
    bus: Module,
    clocks: u64,
    level: u8,
    side: Option<Color>,
}

debug_by_time!(Machine);

impl Machine {
    pub(crate) fn new(_: Model, set: &VerifiedSet) -> Option<Self> {
        // The first chip runs on the console, whose end of the link we drive.
        let (_, image) = set.bytes().split_at_checked(2048)?;
        if image.len() != 8192 {
            return None;
        }
        Some(Self {
            cpu: Cpu::new(),
            bus: Module {
                rom: Arc::from(image),
                ram: Box::new([0; 2048]),
                input: 0,
                output: None,
                reads: 0,
            },
            clocks: 0,
            level: 1,
            side: None,
        })
    }

    fn step(&mut self) {
        self.clocks += u64::from(self.cpu.step(&mut self.bus));
    }

    fn key(&mut self, value: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.bus.input = value;
        self.run(0.003, stop)
    }

    fn select(&mut self, side: Color, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.side = Some(side);
        self.key(if side == Color::White { 0x2d } else { 0x2c }, stop)?;
        self.key(self.level, stop)?;
        self.bus.input = RELEASE;
        Ok(())
    }

    fn ready(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.bus.reads = 0;
        for _ in 0..5000 {
            self.run(0.001, stop)?;
            if self.bus.reads >= 32 {
                return Ok(());
            }
        }
        Err(Halt::Refused)
    }

    fn receive(&mut self, ack: u8, end: u64, stop: &dyn Fn() -> bool) -> Result<u8, FollowError> {
        self.bus.input = ack;
        while self.clocks < end {
            if stop() {
                return Err(Halt::Stopped.into());
            }
            let until = self.clocks + 4096;
            while self.clocks < until {
                if let Some(byte) = self.bus.output.take() {
                    return Ok(byte);
                }
                self.step();
            }
        }
        Err(FollowError::Silent)
    }

    fn packet(&mut self, end: u64, stop: &dyn Fn() -> bool) -> Result<[u8; 2], FollowError> {
        loop {
            match self.receive(RELEASE, end, stop)? {
                // Score and tentative move, or just a tentative move.
                code @ (9 | 10) => {
                    if code == 9 {
                        self.receive(0x19, end, stop)?;
                        self.receive(0x29, end, stop)?;
                    }
                    self.receive(9, end, stop)?;
                    self.receive(8, end, stop)?;
                    self.bus.input = 7;
                    self.run(0.00005, stop)?;
                }
                1 => {
                    let from = self.receive(1, end, stop)?;
                    let to = self.receive(0xf3, end, stop)?;
                    let mut status = self.receive(0xf4, end, stop)?;
                    // Castling sends a second pair for the other piece.
                    if status == 2 {
                        self.receive(1, end, stop)?;
                        self.receive(0xf3, end, stop)?;
                        status = self.receive(0xf4, end, stop)?;
                    }
                    if status != 0 {
                        return Err(FollowError::Misread);
                    }
                    self.receive(0xf7, end, stop)?;
                    self.bus.input = RELEASE;
                    return Ok([from, to]);
                }
                0x10 => self.key(0x10, stop)?,
                RELEASE => (),
                _ => return Err(FollowError::Misread),
            }
        }
    }
}

fn square(code: u8, side: Color) -> Option<Square> {
    let n = code.checked_sub(0xb2)?;
    if n % 10 >= 8 || n / 10 >= 8 {
        return None;
    }
    let sq = Square::new(u32::from(n / 10 * 8 + n % 10));
    Some(if side == Color::White {
        sq.flip_horizontal()
    } else {
        sq.flip_vertical()
    })
}

impl Clocked for Machine {
    fn seconds(&self) -> f64 {
        self.clocks as f64 / HZ as f64
    }
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.clocks.saturating_add((seconds * HZ as f64) as u64);
        while self.clocks < end {
            if stop() {
                return Err(Halt::Stopped);
            }
            let until = end.min(self.clocks + 4096);
            while self.clocks < until {
                self.step();
            }
        }
        Ok(())
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = u8;
    fn first_level(&self) -> u8 {
        1
    }
    fn level(&self, text: &str) -> Option<u8> {
        number_in(text, 1..=6)
    }
    fn begin(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.level = level;
        self.ready(stop)
    }
}

impl Hands for Machine {
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.select(Color::White, stop)
    }
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.side.is_none() {
            self.select(Color::Black, stop)?;
        }
        if m.promotion().is_some_and(|r| r != Role::Queen) {
            return Err(Halt::Refused);
        }
        self.ready(stop)?;
        for sq in [m.from().ok_or(Halt::Refused)?, target(position, m)] {
            let file = [32, 37, 35, 26, 18, 27, 28, 29][usize::from(sq.file())];
            for key in [file, 1 + u8::from(sq.rank())] {
                self.key(key, stop)?;
                self.key(RELEASE, stop)?;
            }
        }
        self.key(0x2f, stop)?;
        // The console must acknowledge the player's move before search starts.
        self.packet(self.clocks + HZ * 8, stop)
            .map_err(|error| match error {
                FollowError::Halted(h) => h,
                other => {
                    log::warn!("C7010 input: {other}");
                    Halt::Refused
                }
            })?;
        Ok(())
    }
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        let end = self.clocks.saturating_add((longest * HZ as f64) as u64);
        let [from, to] = self.packet(end, stop)?;
        let m = move_shown(
            position,
            square(from, position.turn()),
            square(to, position.turn()),
        )
        .ok_or(FollowError::Misread)?;
        Ok(Shown {
            m,
            at: self.seconds(),
        })
    }
}
