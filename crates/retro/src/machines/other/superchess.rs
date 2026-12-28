//! ZX81 chess on 16 KiB machines. The tapes contain their own Z80 engines.
//! Super Chess uses a BASIC front end, Chess uses a BASIC input line
//! and the two Artic programs read individual keys from the system ROM.
use crate::cpu::z80::{Bus, Cpu};
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown, target};
use crate::opponent::{Program, number_in};
use crate::player::keypad::move_shown;
use crate::rom::VerifiedSet;
use shakmaty::{Chess, Move, Role, Square};

models! {
    pub enum Model {
        Super = "supchess" | "supchesss",
        Chess = "zxchess" | "zxchessmg" | "zxchessmgo" | "zxchesstx" | "zxchessty",
        Artic = "zxchess1",
        ArticTwo = "zxchess2" | "zxchess2i" | "zxchess2im",
    }
}
const BASE: u16 = 0x4000;
const RETURN: u16 = 0x8000;
const DECODE_KEY: u16 = 0x07bd;
const HZ: u64 = 3_250_000;
#[derive(Clone)]
struct Memory(Box<[u8]>);
impl Bus for Memory {
    fn read(&mut self, a: u16) -> u8 {
        match a {
            BASE..RETURN => self.0[usize::from(a - BASE)],
            // Return from PRINT, CLS and the keyboard services.
            0x10 | 0x0a2a | 0x0f35 | DECODE_KEY => 0xc9,
            _ => 0xff,
        }
    }
    fn write(&mut self, a: u16, v: u8) {
        if (BASE..RETURN).contains(&a) {
            self.0[usize::from(a - BASE)] = v;
        }
    }
}

// The final key starts the search. Send it under the same time limit
// and cancellation flag as the rest of the engine's turn.
#[derive(Clone, Copy)]
enum Request {
    Super,
    BasicLevel(u8),
    BasicMove([u8; 5]),
    Key(u8),
}

#[derive(Clone)]
pub(crate) struct Machine {
    request: Request,
    model: Model,
    cpu: Cpu,
    ram: Memory,
    cursor: usize,
    clocks: u64,
    level: u8,
}
debug_by_time!(Machine);

impl Machine {
    pub(crate) fn new(model: Model, set: &VerifiedSet) -> Option<Self> {
        // Offsets of the first program in the verified TZX blocks,
        // immediately after the variable-length tape name.
        let header = match model {
            Model::Super => 236,
            Model::Chess => 226,
            Model::Artic => 218,
            Model::ArticTwo => 230,
        };
        let data = set.bytes().get(header..)?;
        let mut ram = Memory(vec![0; 16384].into_boxed_slice());
        ram.0
            .get_mut(9..)?
            .get_mut(..data.len())?
            .copy_from_slice(data);
        Some(Self {
            request: Request::Super,
            model,
            cpu: Cpu::new(),
            ram,
            cursor: 0,
            clocks: 0,
            level: 1,
        })
    }

    fn call(&mut self, entry: u16, end: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.cpu = Cpu::at_entry(entry, 0x7ffc);
        self.ram.0[0x3ffc..0x3ffe].copy_from_slice(&RETURN.to_le_bytes());
        self.resume(end, stop)
    }

    // The tape's loading test includes the text it prints. The ZX81 stores
    // the screen in RAM, with a newline before each row of 32 characters.
    fn print(&mut self) -> Result<(), Halt> {
        let value = self.cpu.af().to_be_bytes()[0];
        if value == 0x76 {
            self.cursor = (self.cursor / 32 + 1) * 32;
        } else if self.cursor < 24 * 32 {
            let display = u16::from_le_bytes([self.ram.read(0x400c), self.ram.read(0x400d)]);
            let base = display.checked_sub(BASE).ok_or(Halt::Refused)?;
            let offset = usize::from(base) + 1 + self.cursor + self.cursor / 32;
            *self.ram.0.get_mut(offset).ok_or(Halt::Refused)? = value;
            self.cursor += 1;
        }
        Ok(())
    }

    fn resume(&mut self, end: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        while self.clocks < end {
            if stop() {
                return Err(Halt::Stopped);
            }
            let until = self.clocks + 4096;
            while self.clocks < until {
                match self.cpu.program_counter() {
                    RETURN | DECODE_KEY => return Ok(()),
                    0x10 => self.print()?,
                    0x0a2a => self.cursor = 0,
                    BASE..RETURN | 0x0f35 => (),
                    _ => return Err(Halt::Refused),
                }
                self.clocks += u64::from(self.cpu.step(&mut self.ram));
            }
        }
        Err(Halt::Refused)
    }

    fn basic_input(&mut self, keys: &[u8], end: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // A$ is a fixed-width, nine-character string.
        let line = &mut self.ram.0[0x3f7..0x400];
        line.fill(0);
        line.get_mut(..keys.len())
            .ok_or(Halt::Refused)?
            .copy_from_slice(keys);
        self.call(20224, end, stop)
    }

    fn type_keys(&mut self, keys: &[u8], end: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        for &key in keys {
            if self.cpu.program_counter() != DECODE_KEY {
                return Err(Halt::Refused);
            }
            // DECODE returns a pointer to a character in the keyboard table.
            self.ram.write(BASE, key);
            self.cpu.set_hl(BASE);
            self.clocks += u64::from(self.cpu.step(&mut self.ram));
            self.resume(end, stop)?;
        }
        Ok(())
    }

    fn submit(&mut self, end: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match self.request {
            Request::Super => self.call(16517, end, stop),
            Request::BasicLevel(level) => self.basic_input(&[level], end, stop),
            Request::BasicMove(line) => self.basic_input(&line, end, stop),
            Request::Key(key) => self.type_keys(&[key], end, stop),
        }
    }

    fn start(&mut self, side: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.clocks + HZ * 5;
        let player = if side == 0 { 39 } else { 60 }; // B or W
        let level = 28 + self.level;
        self.request = match self.model {
            Model::Chess => {
                self.call(24692, end, stop)?;
                // The loader stores the result next to the expected value.
                if self.ram.0[0x2070..0x2072] != self.ram.0[0x2072..0x2074] {
                    return Err(Halt::Refused);
                }
                self.basic_input(&[62], end, stop)?;
                self.basic_input(&[player], end, stop)?;
                Request::BasicLevel(level)
            }
            Model::Artic => {
                self.call(23296, end, stop)?;
                self.type_keys(&[53, player], end, stop)?;
                Request::Key(level)
            }
            Model::ArticTwo => {
                self.call(20480, end, stop)?;
                self.type_keys(&[53, 0, player, 0, level], end, stop)?;
                Request::Key(0)
            }
            Model::Super => return self.start_super(side, end, stop),
        };
        if side != 0 {
            self.submit(end, stop)?;
        }
        Ok(())
    }

    fn start_super(&mut self, side: u8, end: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.call(16541, end, stop)?;
        self.ram.write(16563, side);
        self.ram.write(16577, self.level);
        self.call(16529, end, stop)?;
        self.ram.write(16574, 1);
        // BASIC line 9330 prints the heading on the first display
        // line. The search waits for the title before updating it.
        let display = usize::from(u16::from_le_bytes([
            self.ram.read(0x400c),
            self.ram.read(0x400d),
        ]));
        let offset = display
            .checked_sub(usize::from(BASE))
            .ok_or(Halt::Refused)?;
        let heading = self
            .ram
            .0
            .get_mut(offset..)
            .and_then(|line| line.get_mut(16..26))
            .ok_or(Halt::Refused)?;
        for (cell, c) in heading.iter_mut().zip(b"SUPERCHESS") {
            *cell = c - b'A' + 38;
        }
        self.call(16535, end, stop)
    }
}
impl Program for Machine {
    type Model = Model;
    type Level = u8;
    fn first_level(&self) -> u8 {
        1
    }
    fn level(&self, text: &str) -> Option<u8> {
        number_in(text, 1..=if self.model == Model::Super { 9 } else { 6 })
    }
    fn begin(&mut self, level: u8, _: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.level = level;
        Ok(())
    }
}
impl Clocked for Machine {
    fn seconds(&self) -> f64 {
        self.clocks as f64 / HZ as f64
    }
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if stop() {
            return Err(Halt::Stopped);
        }
        self.clocks = self.clocks.saturating_add((seconds * HZ as f64) as u64);
        Ok(())
    }
}
fn code(s: Square) -> u8 {
    21 + u8::from(s.file()) + 10 * u8::from(s.rank())
}
fn square(value: u8) -> Option<Square> {
    let n = value.checked_sub(21)?;
    if n % 10 >= 8 || n / 10 >= 8 {
        return None;
    }
    Some(Square::new(u32::from(n / 10 * 8 + n % 10)))
}
impl Hands for Machine {
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.start(0, stop)
    }
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|p| p != Role::Queen) {
            return Err(Halt::Refused);
        }
        if position == &Chess::default() {
            self.start(128, stop)?;
        }
        let from = m.from().ok_or(Halt::Refused)?;
        let to = target(position, m);
        let coords = |sq: Square| [38 + u8::from(sq.file()), 29 + u8::from(sq.rank())];
        let [a, b] = coords(from);
        let [c, d] = coords(to);
        let end = self.clocks + HZ * 5;
        match self.model {
            Model::Chess => {
                self.request = Request::BasicMove([a, b, 22, c, d]);
                return Ok(());
            }
            Model::Artic | Model::ArticTwo => {
                let keys = [a, b, c, d, 0];
                let last = if self.model == Model::Artic { 3 } else { 4 };
                self.type_keys(&keys[..last], end, stop)?;
                self.request = Request::Key(keys[last]);
                return Ok(());
            }
            Model::Super => (),
        }
        self.ram.write(16565, code(from));
        self.ram.write(16566, code(to));
        self.call(16520, self.clocks + HZ * 5, stop)?;
        if self.ram.read(16567) == 1 {
            return Err(Halt::Refused);
        }
        Ok(())
    }
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        let end = self.clocks.saturating_add((longest * HZ as f64) as u64);
        self.submit(end, stop)?;
        let board = match self.model {
            Model::Chess => Some(0x4c9),
            Model::Artic => Some(0x1c9),
            Model::ArticTwo => Some(0x1115),
            Model::Super => None,
        };
        if let Some(base) = board {
            let m = crate::player::mailbox_reply(position, &self.ram.0[base..])?;
            return Ok(Shown {
                m,
                at: self.seconds(),
            });
        }
        let m = move_shown(
            position,
            square(self.ram.read(16578)),
            square(self.ram.read(16579)),
        )
        .ok_or(FollowError::Misread)?;
        let next = self.ram.read(16564).wrapping_add(1);
        self.ram.write(16564, next);
        Ok(Shown {
            m,
            at: self.seconds(),
        })
    }
}
