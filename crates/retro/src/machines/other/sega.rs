//! Sega Chess on a PAL Master System. The options screen and the game
//! share the Z80 with the engine in bank 14. Let the original scheduler
//! deliver the command that the board cursor produces.
use crate::cpu::z80::{Bus, Cpu};
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown, target};
use crate::opponent::Program;
use crate::player::board_reply;
use crate::rom::VerifiedSet;
use shakmaty::{Chess, Color, Move, Role, Square};
use std::sync::Arc;

models! {pub enum Model { Chess = "segachss" }}
const HZ: u64 = 3_546_893;
const FRAME: u64 = 313 * 228;
const PAGE: usize = 0x4000;
const BOARD: usize = 0x1548;
const REQUEST: usize = 0x121;
const OPTIONS: usize = 0x284;
const EXIT: [u8; 2] = 0x59c3_u16.to_le_bytes();

#[derive(Clone, Copy, PartialEq, Eq)]
enum Button {
    Released,
    One,
}

#[derive(Clone)]
struct Memory {
    rom: Arc<[u8]>,
    pages: [usize; 3],
    ram: Box<[u8]>,
    button: Button,
    control: Option<u8>,
    interrupt_enabled: bool,
    vblank: bool,
}

impl Bus for Memory {
    fn read(&mut self, a: u16) -> u8 {
        let i = usize::from(a);
        match i {
            0..0x400 => self.rom[i],
            0x400..0xc000 => self.rom[self.pages[i / PAGE] + i % PAGE],
            _ => self.ram[i & 0x1fff],
        }
    }

    fn write(&mut self, a: u16, v: u8) {
        if a >= 0xc000 {
            self.ram[usize::from(a) & 0x1fff] = v;
            if a >= 0xfffd {
                self.pages[usize::from(a - 0xfffd)] = usize::from(v & 15) * PAGE;
            }
        }
    }

    fn input(&mut self, port: u16) -> u8 {
        match port as u8 {
            0xdc if self.button == Button::One => 0xef,
            0xbf => {
                self.control = None;
                u8::from(std::mem::take(&mut self.vblank)) << 7
            }
            _ => 0xff,
        }
    }

    fn output(&mut self, port: u16, value: u8) {
        // Only register 1's frame interrupt and the status latch are
        // needed. The cartridge keeps its own copy of the displayed board.
        match port as u8 {
            0xbe => self.control = None,
            0xbf => match self.control.take() {
                Some(first) if value == 0x81 => self.interrupt_enabled = first & 32 != 0,
                None => self.control = Some(value),
                _ => (),
            },
            _ => (),
        }
    }
}

#[derive(Clone)]
pub(crate) struct Machine {
    mem: Memory,
    cpu: Cpu,
    clocks: u64,
    next_frame: u64,
}
debug_by_time!(Machine);

impl Machine {
    pub(crate) fn new(_: Model, set: &VerifiedSet) -> Option<Self> {
        if set.bytes().len() != 16 * PAGE {
            return None;
        }
        Some(Self {
            mem: Memory {
                rom: Arc::from(set.bytes()),
                pages: [0, PAGE, 2 * PAGE],
                ram: vec![0; 8192].into_boxed_slice(),
                button: Button::Released,
                control: None,
                interrupt_enabled: false,
                vblank: false,
            },
            cpu: Cpu::new(),
            clocks: 0,
            next_frame: FRAME,
        })
    }

    fn advance(&mut self, end: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run_until(end, stop, |_| false)
    }

    fn run_until(
        &mut self,
        end: u64,
        stop: &dyn Fn() -> bool,
        done: impl Fn(&Self) -> bool,
    ) -> Result<(), Halt> {
        while self.clocks < end {
            if stop() {
                return Err(Halt::Stopped);
            }
            if self.clocks >= self.next_frame {
                self.next_frame += FRAME;
                self.mem.vblank = true;
            }
            let until = end.min(self.next_frame).min(self.clocks + 4096);
            while self.clocks < until {
                if done(self) {
                    return Ok(());
                }
                // A poll of the status latch can acknowledge a frame before
                // the CPU samples the interrupt line.
                let irq = self.mem.vblank
                    && self.mem.interrupt_enabled
                    && self.clocks + FRAME >= self.next_frame + 32;
                self.cpu.set_irq(irq);
                self.clocks += u64::from(self.cpu.step(&mut self.mem));
            }
        }
        Ok(())
    }

    fn wait(&mut self, stop: &dyn Fn() -> bool, done: impl Fn(&[u8]) -> bool) -> Result<(), Halt> {
        for _ in 0..600 {
            self.advance(self.clocks + FRAME, stop)?;
            if done(&self.mem.ram) {
                return Ok(());
            }
        }
        Err(Halt::Refused)
    }

    // The engine yields to the display even while generating legal
    // moves. Only its input loop resumes at $203b. The scheduler saves
    // the stack pointer at $d5ca after pushing IX and IY.
    fn awaiting_move(&self) -> bool {
        let r = &self.mem.ram;
        let sp = u16::from_le_bytes([r[0x15ca], r[0x15cb]]);
        let offset = usize::from(sp & 0x1fff) + 4;
        r.get(offset..offset + 2) == Some(&0x203b_u16.to_le_bytes()[..])
    }

    fn command(&mut self, command: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // The dispatcher clears unclaimed commands each frame.
        // Speech and move animation run before the next input loop.
        let end = self.clocks + HZ * 60;
        self.run_until(end, stop, |m| {
            m.cpu.program_counter() == 0x2fb3
                && m.mem.ram[REQUEST..REQUEST + 2] == [0, 0]
                && (command == b'Q' || m.awaiting_move())
        })?;
        if self.clocks >= end {
            return Err(Halt::Refused);
        }
        self.mem.ram[REQUEST] = command;
        Ok(())
    }

    fn reply(&self, position: &Chess) -> Result<Move, FollowError> {
        board_reply(position, |sq| {
            let code = self.mem.ram[BOARD + usize::from(sq.flip_vertical())];
            let role = Role::ALL.get(usize::from((code & 7).checked_sub(1)?))?;
            Some(role.of(Color::from_white(code & 8 != 0)))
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
    fn wake(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(2.0, stop)?;
        self.mem.button = Button::One;
        self.run(0.55, stop)?;
        self.mem.button = Button::Released;
        self.wait(stop, |r| r[OPTIONS..OPTIONS + 2] == EXIT)?;
        self.run(1.0, stop)?;
        self.mem.button = Button::One;
        self.run(1.1, stop)?;
        self.mem.button = Button::Released;
        self.wait(stop, |r| {
            r[OPTIONS..OPTIONS + 2] == [0x4b, 0x5a] && r[0x1300] == 0x64
        })?;
        Ok(())
    }

    fn begin(&mut self, (): (), _: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
}

impl Clocked for Machine {
    fn seconds(&self) -> f64 {
        self.clocks as f64 / HZ as f64
    }
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.advance(
            self.clocks.saturating_add((seconds * HZ as f64) as u64),
            stop,
        )
    }
}

fn coordinate(sq: Square) -> u8 {
    u8::from(sq.flip_vertical().rank()) * 16 + u8::from(sq.file())
}

impl Hands for Machine {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|p| p != Role::Queen) {
            return Err(Halt::Refused);
        }
        let from = coordinate(m.from().ok_or(Halt::Refused)?);
        let to = coordinate(target(position, m));
        self.command(13, stop)?;
        self.mem.ram[0x3c4..0x3c6].copy_from_slice(&[from, to]);
        Ok(())
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.command(b'M', stop)
    }
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        let end = self.clocks.saturating_add((longest * HZ as f64) as u64);
        while self.clocks < end {
            self.advance((self.clocks + FRAME).min(end), stop)?;
            if self.mem.ram[REQUEST..REQUEST + 2] != [0, 0] {
                continue;
            }
            if self.mem.ram[0x1546] != 0 {
                self.command(b'Q', stop)?;
            } else if self.mem.ram[0x3c1] & 0x40 == 0
                && let Ok(m) = self.reply(position)
            {
                return Ok(Shown {
                    m,
                    at: self.seconds(),
                });
            }
        }
        Err(FollowError::Silent)
    }
}
