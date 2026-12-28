//! Cartridge chess on three Z80 home computers. The two Masterchess
//! editions share a command language and a ten-wide mailbox. Sony's
//! MSX program reads cursor keys and keeps a record for each piece.
use crate::cpu::z80::{Bus, Cpu};
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown, target};
use crate::opponent::{Program, number_in};
use crate::player::{board_reply, mailbox_reply};
use crate::rom::VerifiedSet;
use shakmaty::{Chess, Color, Move, Piece, Position, Role, Square};
use std::sync::Arc;

models! {
    pub enum Model {
        Spectrum = "spechess",
        Sord = "m5chess",
        Sony = "msxchess",
    }
}

impl Model {
    fn hz(self) -> u64 {
        match self {
            Self::Spectrum => 3_500_000,
            Self::Sord | Self::Sony => 3_579_545,
        }
    }

    fn keyboard(self) -> u16 {
        match self {
            Self::Spectrum => 0x2673, // keyboard scanner in the cartridge
            Self::Sord => 0x0845,     // monitor keyboard service
            Self::Sony => 0x009f,     // CHGET
        }
    }
}

#[derive(Clone)]
struct Memory {
    model: Model,
    rom: Arc<[u8]>,
    base: usize,
    ram: Box<[u8]>,
}

impl Bus for Memory {
    fn read(&mut self, address: u16) -> u8 {
        let i = usize::from(address);
        let start = 0x10000 - self.ram.len();
        if i >= start {
            self.ram[i - start]
        } else if (self.base..self.base + self.rom.len()).contains(&i) {
            self.rom[i - self.base]
        } else {
            0xff
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        let start = 0x10000 - self.ram.len();
        if usize::from(address) >= start {
            self.ram[usize::from(address) - start] = value;
        }
    }

    fn fetch(&mut self, address: u16) -> u8 {
        // Service calls return through the cartridge's stack. Screen and
        // sound writes require no display or audio device to play.
        match self.model {
            Model::Spectrum if address == self.model.keyboard() => 0xc9,
            Model::Sord | Model::Sony if address < 0x2000 => 0xc9,
            _ => self.read(address),
        }
    }
}

#[derive(Clone)]
pub(crate) struct Machine {
    cpu: Cpu,
    mem: Memory,
    clocks: u64,
    level: u8,
}

debug_by_time!(Machine);

impl Machine {
    pub(crate) fn new(model: Model, set: &VerifiedSet) -> Option<Self> {
        let (base, size, ram, entry, stack) = match model {
            Model::Spectrum => (0, 16384, 0xc000, 0, 0xffff),
            Model::Sord => (0x2000, 12288, 0x9000, 0x2005, 0xffff),
            Model::Sony => (0x4000, 16384, 0x4000, 0x4334, 0xf380),
        };
        let rom = set.bytes();
        if rom.len() != size {
            return None;
        }
        Some(Self {
            cpu: Cpu::at_entry(entry, stack),
            mem: Memory {
                model,
                rom: Arc::from(rom),
                base,
                ram: vec![0; ram].into_boxed_slice(),
            },
            clocks: 0,
            level: u8::from(model == Model::Sony),
        })
    }

    fn step(&mut self) {
        self.clocks += u64::from(self.cpu.step(&mut self.mem));
    }

    // The MSX checks CHSNS both inside its cursor routine and while
    // drawing. Only offer the key once the cursor is accepting input.
    fn ready(&mut self, end: u64, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        let sony = self.mem.model == Model::Sony;
        loop {
            if stop() {
                return Err(Halt::Stopped);
            }
            if self.clocks >= end {
                return Ok(false);
            }
            let until = end.min(self.clocks + 4096);
            while self.clocks < until {
                let pc = self.cpu.program_counter();
                if pc == self.mem.model.keyboard() || (sony && pc == 0x77d0) {
                    return Ok(true);
                }
                if sony {
                    match pc {
                        0x9c => self.cpu.set_af(self.cpu.af() | 0x40),
                        0xd5 | 0xd8 => self.cpu.set_af(self.cpu.af() & 255),
                        _ => (),
                    }
                }
                self.step();
            }
        }
    }

    fn key(&mut self, key: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.clocks + self.mem.model.hz() * 10;
        if !self.ready(end, stop)? {
            return Err(Halt::Refused);
        }
        while self.cpu.program_counter() != self.mem.model.keyboard() {
            if self.clocks >= end {
                return Err(Halt::Refused);
            }
            if stop() {
                return Err(Halt::Stopped);
            }
            match self.cpu.program_counter() {
                0x9c => self.cpu.set_af(self.cpu.af() & !0x40),
                0xd5 | 0xd8 => self.cpu.set_af(self.cpu.af() & 255),
                _ => (),
            }
            self.step();
        }
        self.cpu.set_af((self.cpu.af() & 255) | u16::from(key) << 8);
        self.step();
        Ok(())
    }

    fn start(&mut self, colour: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.mem.model == Model::Sony {
            self.key(colour, stop)?;
            for _ in 1..self.level {
                self.key(0x1e, stop)?;
            }
            self.key(b' ', stop)
        } else {
            self.key(b'P', stop)?;
            self.key(colour, stop)?;
            self.key(b'0' + self.level, stop)
        }
    }

    fn select(&mut self, sq: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.mem.model != Model::Sony {
            self.key(sq.file().char().to_ascii_uppercase() as u8, stop)?;
            return self.key(sq.rank().char() as u8, stop);
        }
        for _ in 0..15 {
            if !self.ready(self.clocks + self.mem.model.hz() * 10, stop)? {
                return Err(Halt::Refused);
            }
            let goal = if self.mem.read(0xc13f) & 128 != 0 {
                119 - msx_square(sq)
            } else {
                msx_square(sq)
            };
            let at = self.mem.read(0xc141);
            if at == goal {
                return self.key(b' ', stop);
            }
            let key = if goal % 10 != at % 10 {
                if at % 10 < goal % 10 { 0x1c } else { 0x1d }
            } else if at < goal {
                0x1e
            } else {
                0x1f
            };
            self.key(key, stop)?;
        }
        Err(Halt::Refused)
    }

    fn msx_piece(&self, sq: Square) -> Option<Piece> {
        let value = msx_square(sq);
        let (pieces, _) = self.mem.ram[0x148..].as_chunks::<29>();
        pieces.iter().take(32).enumerate().find_map(|(i, piece)| {
            if piece[1] != value {
                return None;
            }
            let role = match piece[0] {
                4 => Role::Pawn,
                13 => Role::Knight,
                14 => Role::Bishop,
                20 => Role::Rook,
                36 => Role::Queen,
                40 => Role::King,
                _ => return None,
            };
            Some(role.of(Color::from_white(i < 16)))
        })
    }
}

fn msx_square(sq: Square) -> u8 {
    21 + u8::from(sq.file()) + 10 * u8::from(sq.rank())
}

impl Program for Machine {
    type Model = Model;
    type Level = u8;
    fn first_level(&self) -> u8 {
        self.level
    }
    fn level(&self, text: &str) -> Option<u8> {
        number_in(
            text,
            if self.mem.model == Model::Sony {
                1..=12
            } else {
                0..=9
            },
        )
    }
    fn begin(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.level = level;
        if self.ready(self.mem.model.hz() * 5, stop)? {
            Ok(())
        } else {
            Err(Halt::Refused)
        }
    }
}

impl Clocked for Machine {
    fn seconds(&self) -> f64 {
        self.clocks as f64 / self.mem.model.hz() as f64
    }

    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self
            .clocks
            .saturating_add((seconds * self.mem.model.hz() as f64) as u64);
        if self.ready(end, stop)? {
            self.clocks = end;
        }
        Ok(())
    }
}

impl Hands for Machine {
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.start(b'B', stop)
    }
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|p| p != Role::Queen) {
            return Err(Halt::Refused);
        }
        if position.fullmoves().get() == 1 && position.turn() == Color::White {
            self.start(b'W', stop)?;
        }
        self.select(m.from().ok_or(Halt::Refused)?, stop)?;
        self.select(target(position, m), stop)?;
        if m.promotion().is_some() {
            self.key(b'Q', stop)?;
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
            .clocks
            .saturating_add((longest * self.mem.model.hz() as f64) as u64);
        if !self.ready(end, stop)? {
            return Err(FollowError::Silent);
        }
        let m = match self.mem.model {
            Model::Sony => board_reply(position, |sq| self.msx_piece(sq)),
            Model::Spectrum => mailbox_reply(position, &self.mem.ram[0x28c9..]),
            Model::Sord => mailbox_reply(position, &self.mem.ram[0x18c9..]),
        }?;
        Ok(Shown {
            m,
            at: self.seconds(),
        })
    }
}
