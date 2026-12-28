//! 1K ZX Chess. Enter the tape's search routine with the display file
//! populated from the position. The original tape opens with a pawn
//! already advanced. A fresh display file lets it search for either side.
use crate::cpu::z80::{Bus, Cpu};
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown};
use crate::opponent::Program;
use crate::player::keypad::move_shown;
use crate::rom::VerifiedSet;
use shakmaty::{Chess, Color, Move, Position, Role, Square};

models! {pub enum Model {Artic="zx1k",Sinclair="zx1ks"}}
const HZ: u64 = 3_250_000;
const STORE: u16 = 0x0724;
const DISPLAY: usize = 0x33f;
#[derive(Clone)]
struct Memory(Box<[u8; 1024]>);
impl Bus for Memory {
    fn read(&mut self, a: u16) -> u8 {
        match a {
            0x4000..=0x43ff => self.0[usize::from(a & 1023)],
            STORE => 0xc9, // RET from the host service
            _ => 0xff,
        }
    }
    fn write(&mut self, a: u16, v: u8) {
        if (0x4000..=0x43ff).contains(&a) {
            self.0[usize::from(a & 1023)] = v;
        }
    }
}

#[derive(Clone)]
pub(crate) struct Machine {
    model: Model,
    ram: Memory,
    clocks: u64,
}
debug_by_time!(Machine);

fn display_square(square: Square, turn: Color) -> Square {
    if turn == Color::White {
        square.flip_horizontal()
    } else {
        square.flip_vertical().flip_horizontal()
    }
}

impl Machine {
    pub(crate) fn new(model: Model, set: &VerifiedSet) -> Option<Self> {
        // Both verified TZX files start with the Queen pawn game. Only
        // the first program is needed, up to the end of the display file.
        let program = set.bytes().get(224..224 + 0x39c)?;
        let mut ram = Memory(Box::new([0; 1024]));
        ram.0[9..9 + program.len()].copy_from_slice(program);
        if model == Model::Artic {
            // The BASIC loader relocates the sixteen move offsets.
            ram.0.copy_within(0x5d..0x6d, 0x0e);
        }
        Some(Self {
            model,
            ram,
            clocks: 0,
        })
    }

    fn position(&mut self, position: &Chess) {
        for square in Square::ALL {
            let sq = display_square(square, position.turn());
            let i = DISPLAY + 11 * usize::from(sq.rank()) + usize::from(sq.file());
            self.ram.0[i] = match position.board().piece_at(square) {
                Some(piece) => {
                    let symbol = match piece.role {
                        Role::Pawn => 0x35,
                        Role::Knight => 0x33,
                        Role::Bishop => 0x27,
                        Role::Rook => 0x37,
                        Role::Queen => 0x36,
                        Role::King => 0x30,
                    };
                    symbol
                        | if piece.color == position.turn() {
                            0
                        } else {
                            128
                        }
                }
                None => {
                    if square.is_light() {
                        0
                    } else {
                        128
                    }
                }
            };
        }
        self.ram.0[0x337] = 0;
    }

    fn search(&mut self, end: u64, stop: &dyn Fn() -> bool) -> Result<(), FollowError> {
        let (entry, done) = match self.model {
            Model::Artic => (0x428f, 0x42bb),
            Model::Sinclair => (0x4296, 0x42d7),
        };
        let mut cpu = Cpu::at_entry(entry, 0x43fe);
        while self.clocks < end {
            if stop() {
                return Err(Halt::Stopped.into());
            }
            let until = self.clocks + 4096;
            while self.clocks < until {
                match cpu.program_counter() {
                    pc if pc == done => return Ok(()),
                    STORE => {
                        // The end of the ZX81 editor's line insertion
                        // routine writes a four-byte record backwards.
                        if cpu.hl() != 0x4040 {
                            return Err(FollowError::Misread);
                        }
                        self.ram.0[0x3d..0x3f].copy_from_slice(&cpu.de().to_be_bytes());
                        self.ram.0[0x3f..0x41].copy_from_slice(&cpu.bc().to_le_bytes());
                        cpu.set_hl(0x403d);
                        self.clocks += 46;
                    }
                    0x4000..=0x43ff => (),
                    _ => return Err(FollowError::Misread),
                }
                self.clocks += u64::from(cpu.step(&mut self.ram));
            }
        }
        Err(FollowError::Silent)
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
impl Hands for Machine {
    fn go(&mut self, _: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
    fn play(&mut self, _: &Chess, _: Move, _: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        self.position(position);
        let end = self.clocks.saturating_add((longest * HZ as f64) as u64);
        self.search(end, stop)?;
        let square = |i: usize| {
            let n = self.ram.0[i].checked_sub(0x3f)?;
            if n % 11 >= 8 || n / 11 >= 8 {
                return None;
            }
            Some(display_square(
                Square::new(u32::from(n / 11 * 8 + n % 11)),
                position.turn(),
            ))
        };
        if self.ram.0[0x41] == 0 {
            return Err(FollowError::Silent);
        }
        let m = move_shown(position, square(0x42), square(0x43)).ok_or(FollowError::Illegal)?;
        Ok(Shown {
            m,
            at: self.seconds(),
        })
    }
}
