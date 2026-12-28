//! Atari VCS. The 6507 sees thirteen address lines. RIOT RAM is also
//! the stack and holds the board in the low nibbles of its first 64 bytes.
//! WSYNC and the RIOT countdown pace both display and joystick sampling.
use crate::cpu::m65::{Bus, Cpu, M6502};
use crate::devices::riot6530::Riot6530;
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown, target};
use crate::opponent::Program;
use crate::player::board_reply;
use crate::rom::VerifiedSet;
use shakmaty::{Chess, Color, Move, Position, Role, Square};
use std::sync::Arc;

models! {
    pub enum Model {
        Computer = "comchess",
        Video = "videochs",
        Pal = "videochse",
        PalTwo = "videochse1",
    }
}

impl Model {
    fn hz(self) -> u64 {
        match self {
            Self::Computer | Self::Video => 1_193_182,
            Self::Pal | Self::PalTwo => 1_182_298,
        }
    }

    fn poll(self) -> u16 {
        match self {
            Self::Computer => 0xfc8b,
            _ => 0xf46c,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stick {
    Free,
    Fire,
    Direction(u8),
}

#[derive(Clone)]
struct Memory {
    rom: Arc<[u8]>,
    ram: [u8; 128],
    timer: Riot6530,
    switches: u8,
    stick: Stick,
    clocks: u64,
    sync: bool,
}

impl Bus for Memory {
    fn read(&mut self, a: u16) -> u8 {
        if a & 0x1000 != 0 {
            self.rom[usize::from(a & 0xfff)]
        } else if a & 0x80 == 0 {
            // TIA only drives the high bits. The prototype's move picker
            // reads $20 with zero-page ORA and depends on D5 retaining
            // the operand byte from the preceding bus cycle.
            let floating = (a & 63) as u8;
            floating
                | match a & 15 {
                    12 | 13 if self.stick != Stick::Fire => 128,
                    _ => 0,
                }
        } else if a & 0x200 == 0 {
            self.ram[usize::from(a & 127)]
        } else {
            match a & 7 {
                0 => match self.stick {
                    Stick::Direction(bits) => !(bits | bits << 4),
                    _ => 255,
                },
                2 => self.switches,
                4..=7 => {
                    self.timer.advance(self.clocks);
                    self.timer.read(a, self.clocks, 255)
                }
                _ => 255,
            }
        }
    }

    fn write(&mut self, a: u16, v: u8) {
        if a & 0x1000 != 0 {
            return;
        }
        if a & 0x80 == 0 {
            self.sync |= a & 63 == 2;
        } else if a & 0x200 == 0 {
            self.ram[usize::from(a & 127)] = v;
        } else if a & 0x14 == 0x14 {
            self.timer.write(a, v, self.clocks);
        }
    }
}

#[derive(Clone)]
pub(crate) struct Machine {
    model: Model,
    cpu: Cpu<M6502>,
    mem: Memory,
    side: Color,
}
debug_by_time!(Machine);

impl Machine {
    pub(crate) fn new(model: Model, set: &VerifiedSet) -> Option<Self> {
        let rom = set.bytes();
        if rom.len() != 4096 {
            return None;
        }
        let mut cpu = Cpu::new();
        cpu.pc = u16::from_le_bytes([rom[0xffc], rom[0xffd]]);
        Some(Self {
            model,
            cpu,
            mem: Memory {
                rom: Arc::from(rom),
                ram: [0; 128],
                timer: Riot6530::default(),
                switches: 255,
                stick: Stick::Free,
                clocks: 0,
                sync: false,
            },
            side: Color::Black,
        })
    }

    fn step(&mut self) {
        self.mem.clocks += u64::from(self.cpu.step_uncounted(&mut self.mem));
        if self.mem.sync {
            self.mem.sync = false;
            self.mem.clocks = self.mem.clocks.next_multiple_of(76);
        }
    }

    fn reset(&mut self, side: Color, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.side = side;
        // The prototype's difficulty switch selects the computer's
        // controller. Video Chess uses it to give the computer White.
        let first = (side == Color::White) != (self.model == Model::Computer);
        self.mem.switches = if first { 0xbe } else { 0x3e };
        self.run(0.06, stop)?;
        self.mem.switches |= 1;
        Ok(())
    }

    fn poll(&mut self, end: u64, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        let pc = self.model.poll();
        while self.mem.clocks < end {
            if stop() {
                return Err(Halt::Stopped);
            }
            let until = end.min(self.mem.clocks + 4096);
            while self.mem.clocks < until {
                if self.cpu.pc == pc
                    && (self.model != Model::Computer || self.mem.ram[0x79] & 15 == 0)
                {
                    return Ok(true);
                }
                self.step();
            }
        }
        Ok(false)
    }

    fn press(&mut self, key: Stick) {
        self.mem.stick = key;
        // A poll samples both the trigger and the stick. Release well
        // before the next scan line frame.
        let end = self.mem.clocks + 1500;
        while self.mem.clocks < end {
            self.step();
        }
        self.mem.stick = Stick::Free;
    }

    fn select(
        &mut self,
        sq: Square,
        destination: bool,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let end = self.mem.clocks + self.model.hz() * 60;
        for _ in 0..18 {
            if !self.poll(end, stop)? {
                return Err(Halt::Refused);
            }
            let r = &self.mem.ram;
            let (x, y, gx, gy) = if self.model == Model::Computer {
                let base = 0x5c
                    + if self.side == Color::White { 8 } else { 0 }
                    + if destination { 3 } else { 0 };
                (
                    r[base] & 7,
                    r[base + 1] & 7,
                    u8::from(sq.file()),
                    u8::from(sq.rank()),
                )
            } else {
                let at = r[0x58];
                let goal = if self.side == Color::White {
                    sq
                } else {
                    sq.flip_vertical()
                };
                (
                    at & 7,
                    at >> 3,
                    u8::from(goal.file()),
                    u8::from(goal.rank()),
                )
            };
            if x == gx && y == gy {
                self.press(Stick::Fire);
                return Ok(());
            }
            let reverse_x = self.side == Color::White && self.model != Model::Computer;
            let right = (x < gx) != reverse_x;
            let up = (y < gy) == (self.model == Model::Computer);
            let mut bits = 0;
            if x != gx {
                bits |= if right { 8 } else { 4 };
            }
            if y != gy {
                bits |= if up { 1 } else { 2 };
            }
            self.press(Stick::Direction(bits));
        }
        Err(Halt::Refused)
    }

    fn reply(&self, position: &Chess) -> Result<Move, FollowError> {
        board_reply(position, |sq| {
            let sq = match (self.model, self.side) {
                (Model::Computer, _) => sq,
                (_, Color::White) => sq,
                (_, Color::Black) => sq.flip_vertical(),
            };
            let code = self.mem.ram[usize::from(sq)] & 15;
            let role = match code & 7 {
                1 => Role::King,
                2 => Role::Queen,
                3 => Role::Bishop,
                4 => Role::Knight,
                5 => Role::Rook,
                6 => Role::Pawn,
                _ => return None,
            };
            let low_white = self.model == Model::Computer || self.side == Color::White;
            Some(role.of(Color::from_white((code < 8) == low_white)))
        })
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = ();
    fn first_level(&self) {}
    fn level(&self, text: &str) -> Option<()> {
        (text == "default").then_some(())
    }
    fn begin(&mut self, (): (), _: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
}
impl Clocked for Machine {
    fn seconds(&self) -> f64 {
        self.mem.clocks as f64 / self.model.hz() as f64
    }
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self
            .mem
            .clocks
            .saturating_add((seconds * self.model.hz() as f64) as u64);
        while self.mem.clocks < end {
            if stop() {
                return Err(Halt::Stopped);
            }
            let until = end.min(self.mem.clocks + 4096);
            while self.mem.clocks < until {
                self.step();
            }
        }
        Ok(())
    }
}
impl Hands for Machine {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion()
            .is_some_and(|p| self.model == Model::Computer || p != Role::Queen)
        {
            return Err(Halt::Refused);
        }
        if position.fullmoves().get() == 1 && position.turn() == Color::White {
            self.reset(Color::Black, stop)?;
        }
        self.select(m.from().ok_or(Halt::Refused)?, false, stop)?;
        self.select(target(position, m), true, stop)
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.reset(Color::White, stop)
    }
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        let end = self
            .mem
            .clocks
            .saturating_add((longest * self.model.hz() as f64) as u64);
        if !self.poll(end, stop)? {
            return Err(FollowError::Silent);
        }
        if self.model != Model::Computer && self.mem.ram[0x67] & 0x80 != 0 {
            let square = |v: u8| {
                (v < 64).then(|| {
                    let s = Square::new(u32::from(v));
                    if self.side == Color::White {
                        s
                    } else {
                        s.flip_vertical()
                    }
                })
            };
            let m = crate::player::keypad::move_shown(
                position,
                square(self.mem.ram[0x54]),
                square(self.mem.ram[0x55]),
            )
            .ok_or(FollowError::Misread)?;
            return Ok(Shown {
                m,
                at: self.seconds(),
            });
        }
        Ok(Shown {
            m: self.reply(position)?,
            at: self.seconds(),
        })
    }
}
