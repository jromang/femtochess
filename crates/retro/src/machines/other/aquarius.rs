//! Mattel Aquarius. Boot the S2 system ROM with the Chess cartridge
//! attached. Only the keyboard, video timing and character cells are
//! needed to play. No character ROM or sound hardware is required.
use crate::cpu::z80::{Bus, Cpu};
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown, target};
use crate::opponent::{Program, number_in};
use crate::rom::VerifiedSet;
use shakmaty::{Chess, Color, Move, Piece, Role, Square};
use std::sync::Arc;

models! {pub enum Model {Chess="aqchess"}}
const HZ: u64 = 3_579_545;
const LINE: u64 = 229;
const FRAME: u64 = 262 * LINE;

#[derive(Clone, Copy)]
struct Key {
    column: u8,
    row: u8,
}
impl Key {
    const fn new(column: u8, row: u8) -> Self {
        Self { column, row }
    }
    const ENTER: Self = Self::new(0, 3);
    const FILES: [Self; 8] = [
        Self::new(6, 5),
        Self::new(3, 5),
        Self::new(4, 4),
        Self::new(5, 4),
        Self::new(6, 1),
        Self::new(4, 5),
        Self::new(4, 2),
        Self::new(3, 4),
    ];
    const NUMBERS: [Self; 8] = [
        Self::new(7, 2),
        Self::new(7, 0),
        Self::new(6, 0),
        Self::new(5, 2),
        Self::new(5, 0),
        Self::new(4, 0),
        Self::new(3, 2),
        Self::new(3, 0),
    ];
}

#[derive(Clone)]
struct Computer {
    rom: Arc<[u8]>,
    ram: Box<[u8; 4096]>,
    expansion: u8,
    clocks: u64,
    key: Option<Key>,
    scans: u32,
}
impl Bus for Computer {
    fn read(&mut self, a: u16) -> u8 {
        match a {
            0..=0x1fff => self.rom[usize::from(a)],
            0x3000..=0x3fff => self.ram[usize::from(a - 0x3000)],
            // The BIOS programs the external data bus through port FF.
            0xc000.. => self.rom[usize::from(a - 0xa000)] ^ self.expansion,
            _ => 0xff,
        }
    }
    fn write(&mut self, a: u16, v: u8) {
        if (0x3000..=0x3fff).contains(&a) {
            self.ram[usize::from(a - 0x3000)] = v;
        }
    }
    fn input(&mut self, p: u16) -> u8 {
        match p as u8 {
            0xfd => u8::from((16..216).contains(&(self.clocks % FRAME / LINE))),
            0xff => {
                self.scans = self.scans.saturating_add(1);
                match self.key {
                    Some(key) if p & (256 << key.column) == 0 => !(1 << key.row),
                    _ => 255,
                }
            }
            _ => 255,
        }
    }
    fn output(&mut self, p: u16, v: u8) {
        if p as u8 == 255 {
            self.expansion = v;
        }
    }
}

#[derive(Clone)]
pub(crate) struct Machine {
    cpu: Cpu,
    bus: Computer,
}
debug_by_time!(Machine);

impl Machine {
    pub(crate) fn new(_: Model, set: &VerifiedSet) -> Option<Self> {
        if set.bytes().len() != 0x6000 {
            return None;
        }
        Some(Self {
            cpu: Cpu::new(),
            bus: Computer {
                rom: Arc::from(set.bytes()),
                ram: Box::new([0; 4096]),
                clocks: 0,
                key: None,
                expansion: 0,
                scans: 0,
            },
        })
    }
    fn key(&mut self, key: Key, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.bus.key = Some(key);
        let held = self.run(0.10, stop);
        self.bus.key = None;
        held?;
        self.run(0.12, stop)
    }
    fn piece(&self, sq: Square) -> Option<Piece> {
        // Each square occupies three columns by three rows. The middle
        // row identifies its piece, the colour plane the side.
        let i = 0x58 + 120 * (7 - usize::from(sq.rank())) + 3 * usize::from(sq.file());
        let ram = &self.bus.ram;
        let role = match (ram[i], ram[i + 1]) {
            (0x20, 0x12) => Role::Pawn,
            (0xea, 0xc3) => Role::Knight,
            (0xcb, 0xff) => Role::Bishop,
            (0x1b, 0xff) => Role::Rook,
            (0xd7, 0x13) => Role::Queen,
            (0xd7, 0x0e) => Role::King,
            _ => return None,
        };
        Some(role.of(Color::from_white(ram[1024 + i] >> 4 == 7)))
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = u8;
    fn first_level(&self) -> u8 {
        1
    }
    fn level(&self, text: &str) -> Option<u8> {
        number_in(text, 1..=8)
    }
    fn begin(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(2.0, stop)?;
        let skill = *Key::NUMBERS
            .get(usize::from(level.checked_sub(1).ok_or(Halt::Refused)?))
            .ok_or(Halt::Refused)?;
        for key in [Key::ENTER, Key::NUMBERS[0], skill, Key::FILES[1]] {
            self.key(key, stop)?;
        }
        Ok(())
    }
}
impl Clocked for Machine {
    fn seconds(&self) -> f64 {
        self.bus.clocks as f64 / HZ as f64
    }
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.bus.clocks.saturating_add((seconds * HZ as f64) as u64);
        while self.bus.clocks < end {
            if stop() {
                return Err(Halt::Stopped);
            }
            let until = end.min(self.bus.clocks + 4096);
            while self.bus.clocks < until {
                self.bus.clocks += u64::from(self.cpu.step(&mut self.bus));
            }
        }
        Ok(())
    }
}
impl Hands for Machine {
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.key(Key::FILES[2], stop)
    }
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|p| p != Role::Queen) {
            return Err(Halt::Refused);
        }
        if position == &Chess::default() {
            self.key(Key::FILES[0], stop)?;
            self.run(10., stop)?;
        }
        for sq in [m.from().ok_or(Halt::Refused)?, target(position, m)] {
            self.key(Key::FILES[usize::from(sq.file())], stop)?;
            self.key(Key::NUMBERS[usize::from(sq.rank())], stop)?;
        }
        // A capture or a check can keep the cartridge busy redrawing
        // the board after the last digit. Wait for the keyboard again.
        for _ in 0..50 {
            self.bus.scans = 0;
            self.run(0.1, stop)?;
            if self.bus.scans >= 32 {
                return self.key(Key::ENTER, stop);
            }
        }
        Err(Halt::Refused)
    }
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        let end = self.seconds() + longest.min(600.);
        while self.seconds() < end {
            self.bus.scans = 0;
            self.run(0.1, stop)?;
            if self.bus.scans >= 32
                && let Ok(m) = crate::player::board_reply(position, |sq| self.piece(sq))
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
