//! Sargon II on the VIC-20. The cartridge contains the full program.
//! Supply the KERNAL keyboard calls and discard terminal output.
use crate::cpu::m65::{Bus, Cpu, M6502};
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown, target};
use crate::opponent::{Program, number_in};
use crate::rom::VerifiedSet;
use shakmaty::{Chess, Move, Role};
use std::sync::Arc;

models! {pub enum Model { Sargon = "vicsarg2" }}
const HZ: u64 = 1_108_405;
const GETIN: u16 = 0xffe4;

#[derive(Clone)]
struct Memory {
    rom: Arc<[u8]>,
    ram: Box<[u8]>,
}
impl Bus for Memory {
    fn read(&mut self, a: u16) -> u8 {
        match a {
            0xa000..=0xbfff => self.rom[usize::from(a - 0xa000)],
            0..=0x1fff => self.ram[usize::from(a)],
            0x9000..=0x97ff => self.ram[usize::from(a - 0x7000)],
            _ => 0,
        }
    }
    fn write(&mut self, a: u16, v: u8) {
        match a {
            0..=0x1fff => self.ram[usize::from(a)] = v,
            0x9000..=0x97ff => self.ram[usize::from(a - 0x7000)] = v,
            _ => (),
        }
    }
    fn fetch(&mut self, a: u16) -> u8 {
        match a {
            // The VIC display, editor, I/O and BASIC initialisation calls
            // have no result consumed by the cartridge.
            0xfd8d | 0xff8a | 0xfdf9 | 0xe518 | 0xe45b | 0xe3a4 | 0xfff0 | 0xffd2 | GETIN => 0x60,
            _ => self.read(a),
        }
    }
}
#[derive(Clone)]
pub(crate) struct Machine {
    cpu: Cpu<M6502>,
    mem: Memory,
    level: u8,
}
debug_by_time!(Machine);
impl Machine {
    pub(crate) fn new(_: Model, set: &VerifiedSet) -> Option<Self> {
        let rom = set.bytes();
        if rom.len() != 8192 {
            return None;
        }
        let mut cpu = Cpu::new();
        cpu.pc = u16::from_le_bytes([rom[0], rom[1]]);
        Some(Self {
            cpu,
            mem: Memory {
                rom: Arc::from(rom),
                ram: vec![0; 0x2800].into_boxed_slice(),
            },
            level: 0,
        })
    }

    fn until_key(&mut self, end: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        while self.cpu.cycles() < end && self.cpu.pc != GETIN {
            if stop() {
                return Err(Halt::Stopped);
            }
            let until = end.min(self.cpu.cycles() + 4096);
            while self.cpu.cycles() < until && self.cpu.pc != GETIN {
                self.cpu.step(&mut self.mem);
            }
        }
        Ok(())
    }

    fn type_keys(&mut self, keys: &[u8], stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles() + HZ * 10;
        for &key in keys {
            self.until_key(end, stop)?;
            if self.cpu.pc != GETIN {
                return Err(Halt::Refused);
            }
            self.cpu.a = key;
            self.cpu.set_p(self.cpu.p() & 0x7d | key & 0x80);
            self.cpu.step(&mut self.mem);
        }
        Ok(())
    }

    fn start(&mut self, colour: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // F1, game (as opposed to setup), player's colour, level.
        self.type_keys(&[0x85, b'G', colour, b'0' + self.level], stop)
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = u8;
    fn first_level(&self) -> u8 {
        0
    }
    fn level(&self, text: &str) -> Option<u8> {
        number_in(text, 0..=6)
    }
    fn begin(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.level = level;
        self.until_key(HZ, stop)
    }
}
impl Clocked for Machine {
    fn seconds(&self) -> f64 {
        self.cpu.cycles() as f64 / HZ as f64
    }
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self
            .cpu
            .cycles()
            .saturating_add((seconds * HZ as f64) as u64);
        self.until_key(end, stop)?;
        self.cpu.idle(end.saturating_sub(self.cpu.cycles()));
        Ok(())
    }
}
impl Hands for Machine {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|p| p != Role::Queen) {
            return Err(Halt::Refused);
        }
        if position == &Chess::default() {
            self.start(b'W', stop)?;
        }
        let from = m.from().ok_or(Halt::Refused)?;
        let to = target(position, m);
        self.type_keys(
            &[
                from.file().char().to_ascii_uppercase() as u8,
                from.rank().char() as u8,
                b'-',
                to.file().char().to_ascii_uppercase() as u8,
                to.rank().char() as u8,
                13,
            ],
            stop,
        )
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.start(b'B', stop)
    }
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        let end = self
            .cpu
            .cycles()
            .saturating_add((longest * HZ as f64) as u64);
        self.until_key(end, stop)?;
        if self.cpu.pc != GETIN {
            return Err(FollowError::Silent);
        }
        // Mailbox stride ten. The high bit denotes black and bit 6
        // records a piece that has moved.
        let m = crate::player::mailbox_reply(position, &self.mem.ram[0x1483..])?;
        Ok(Shown {
            m,
            at: self.seconds(),
        })
    }
}
