//! Atari 800 chess cartridges. Both read a joystick. Parker Brothers
//! polls the PIA directly. Atari uses the OS joystick and keyboard shadows
//! and gates its input loop on ANTIC's vertical counter.
use crate::cpu::m65::{Bus, Cpu, M6502};
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown, target};
use crate::opponent::Program;
use crate::player::keypad::move_shown;
use crate::rom::VerifiedSet;
use shakmaty::{Chess, Color, Move, Square};
use std::sync::Arc;

models! {pub enum Model { Parker="a8chess", Computer="a8comp" }}
const HZ: u64 = 1_789_773;
const KEY: u16 = 0x2fc;
const STICK: u16 = 0x278;
const IDLE: u8 = 15;

#[derive(Clone)]
struct Memory {
    rom: Arc<[u8]>,
    ram: Box<[u8]>,
    fire: bool,
    console: u8,
    keyboard: u8,
}
impl Bus for Memory {
    fn read(&mut self, a: u16) -> u8 {
        match a {
            0..=0x3fff => self.ram[usize::from(a)],
            0xa000..=0xbfff => self.rom[usize::from(a - 0xa000)],
            0xd300 => self.ram[usize::from(STICK)] | 0xf0,
            0xd010 => u8::from(!self.fire),
            0xd01f => self.console,
            0xd209 => self.keyboard,
            0xd20f => 0xff,
            _ => 0,
        }
    }
    fn write(&mut self, a: u16, v: u8) {
        if a < 0x4000 {
            self.ram[usize::from(a)] = v;
        }
    }
}

#[derive(Clone)]
pub(crate) struct Machine {
    model: Model,
    cpu: Cpu<M6502>,
    mem: Memory,
    side: Color,
    previous: [u8; 16],
}
debug_by_time!(Machine);

impl Machine {
    pub(crate) fn new(model: Model, set: &VerifiedSet) -> Option<Self> {
        let rom = set.bytes();
        if rom.len() != 8192 {
            return None;
        }
        let mut cpu = Cpu::new();
        cpu.pc = u16::from_le_bytes([rom[0x1ffa], rom[0x1ffb]]);
        let mut mem = Memory {
            rom: Arc::from(rom),
            ram: vec![0; 0x4000].into_boxed_slice(),
            fire: false,
            console: 7,
            keyboard: 255,
        };
        mem.write(STICK, IDLE);
        mem.write(KEY, 0x0c);
        Some(Self {
            cpu,
            model,
            mem,
            side: Color::Black,
            previous: [0; 16],
        })
    }

    fn poll(&self) -> u16 {
        match self.model {
            Model::Parker => 0xb63f,
            Model::Computer => 0xb206,
        }
    }

    fn frame(&mut self, end: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let poll = self.poll();
        let start = self.cpu.cycles();
        while self.cpu.cycles() < end {
            if stop() {
                return Err(Halt::Stopped);
            }
            let until = self.cpu.cycles() + 4096;
            while self.cpu.cycles() < until {
                self.cpu.step(&mut self.mem);
                if self.cpu.pc == poll {
                    // The next scan starts at the top of a television frame.
                    if self.model == Model::Computer {
                        self.cpu
                            .idle((HZ / 60).saturating_sub(self.cpu.cycles() - start));
                    }
                    return Ok(());
                }
            }
        }
        Err(Halt::Refused)
    }

    fn scan(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.frame(self.cpu.cycles() + HZ * 5, stop)
    }

    fn release(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.mem.write(STICK, IDLE);
        self.mem.fire = false;
        self.mem.console = 7;
        self.scan(stop)?;
        if self.model == Model::Computer {
            for _ in 0..40 {
                if self.mem.ram[0xf4] == 0 {
                    return Ok(());
                }
                self.scan(stop)?;
            }
            return Err(Halt::Refused);
        }
        Ok(())
    }

    fn select(&mut self, sq: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (file, rank) = (u8::from(sq.file()), u8::from(sq.rank()));
        for _ in 0..16 {
            let ram = &self.mem.ram;
            let (x, y) = match self.model {
                Model::Parker => (ram[0x25], ram[0x27]),
                Model::Computer => (ram[0xd8] % 8, ram[0xd8] / 8),
            };
            let flipped = self.model == Model::Computer && self.side == Color::White;
            let y_goal = if self.model == Model::Computer && !flipped {
                7 - rank
            } else {
                rank
            };
            let direction = if x != file {
                if (x < file) ^ flipped { 8 } else { 4 }
            } else if y != y_goal {
                if (y < y_goal) ^ (self.model == Model::Computer) {
                    1
                } else {
                    2
                }
            } else {
                self.mem.fire = true;
                return Ok(());
            };
            self.mem.write(STICK, IDLE ^ direction);
            self.scan(stop)?;
            self.release(stop)?;
        }
        Err(Halt::Refused)
    }

    fn pieces(&self) -> &[u8] {
        let first = if self.side == Color::White {
            0x72
        } else {
            0x62
        };
        &self.mem.ram[first..first + 16]
    }

    fn remember(&mut self) {
        if self.model == Model::Parker {
            self.previous = std::array::from_fn(|i| self.pieces()[i]);
        }
    }

    fn parker_move(&self, position: &Chess) -> Option<Move> {
        // Piece lists store one square per piece, rank in the upper nibble.
        fn square(code: u8) -> Option<Square> {
            (code & 0x88 == 0).then(|| Square::new(u32::from((code >> 4) * 8 + (code & 7))))
        }
        self.previous
            .iter()
            .zip(self.pieces())
            .find_map(|(&a, &b)| {
                if a == b {
                    return None;
                }
                move_shown(position, square(a), square(b))
            })
    }

    fn computer_move(&self, position: &Chess) -> Option<Move> {
        let square = |code: u8| {
            (code < 64).then(|| {
                let sq = Square::new(u32::from(code));
                if self.side == Color::White {
                    sq
                } else {
                    sq.flip_vertical()
                }
            })
        };
        let r = &self.mem.ram;
        if self.side == Color::White && position == &Chess::default() {
            // START with OPTION selects the computer's opening pawn.
            let file = (0..8).find(|i| r[0x88 + i] & 15 == 0)?;
            let destination = [16, 24]
                .into_iter()
                .find(|rank| r[0x80 + rank + file] & 7 == 6)?;
            return move_shown(
                position,
                square(8 + file as u8),
                square((destination + file) as u8),
            );
        }
        move_shown(position, square(r[0xd4]), square(r[0xd5]))
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = ();
    fn level(&self, text: &str) -> Option<()> {
        (text == "default").then_some(())
    }
    fn first_level(&self) {}
    fn begin(&mut self, (): (), stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.scan(stop)?;
        self.mem.write(KEY, 255);
        self.release(stop)
    }
}
impl Clocked for Machine {
    fn seconds(&self) -> f64 {
        self.cpu.cycles() as f64 / HZ as f64
    }
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if stop() {
            return Err(Halt::Stopped);
        }
        self.cpu.idle((seconds * HZ as f64) as u64);
        Ok(())
    }
}
impl Hands for Machine {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.remember();
        self.select(m.from().ok_or(Halt::Refused)?, stop)?;
        self.scan(stop)?;
        self.release(stop)?;
        self.select(target(position, m), stop)
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.side = Color::White;
        self.remember();
        match self.model {
            Model::Parker => self.mem.keyboard = 0x25,
            Model::Computer => {
                self.mem.console = 3;
                self.scan(stop)?;
                self.mem.console = 6;
            }
        }
        Ok(())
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
        self.frame(end, stop)?;
        self.mem.fire = false;
        self.mem.console = 7;
        let m = match self.model {
            Model::Parker => self.parker_move(position),
            Model::Computer => {
                let opening = self.side == Color::White && position == &Chess::default();
                if !opening {
                    while self.mem.ram[0xf3] != 0x80 || self.mem.ram[0xf4] != 0 {
                        self.frame(end, stop)?;
                    }
                    self.mem.fire = true;
                    self.frame(end, stop)?;
                }
                self.computer_move(position)
            }
        }
        .ok_or(FollowError::Misread)?;
        let at = self.seconds();
        self.release(stop)?;
        Ok(Shown { m, at })
    }
}
