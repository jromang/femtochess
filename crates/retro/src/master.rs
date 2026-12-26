//! Chess King Master (1983). Hardware and ROM wiring from MAME chessking/master.cpp
//! (BSD-3-Clause, hap). Keys and promotion follow Sandro Ronco's ckmaster.lua.
use crate::cpu::bus8::{Io80, Map, Memory, Pins80};
use crate::cpu::run::run80::{Line, Memories, Signal, Timebase};
use crate::cpu::z80;
use crate::devices::led_sampler::LedSampler;
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown};
use crate::opponent::{Program, number_in};
use crate::player::pressure::{self, PressureBoard};
use crate::rom::VerifiedSet;
use shakmaty::{Chess, Move, Role, Square};

// Approximate the extra M1 wait on the 4 MHz Z80 at eight T states per fetch.
models! {
    pub enum Model {
        Master = "master",
    }
}

const CLOCK: u32 = 4_000_000 * 8 / 9;
fn swap(value: usize, bits: &[u8]) -> usize {
    bits.iter()
        .fold(0, |out, bit| (out << 1) | ((value >> bit) & 1))
}
#[derive(Clone, Default)]
struct Io {
    control: u8,
    keys: [u8; 10],
    lamps: Box<LedSampler<32, 512>>,
}

impl Io80 for Io {
    // A15 (inverted), A13 and A14 select devices independently.
    fn read(&mut self, mem: &mut Memory<'_>, _: &mut Pins80, a: u16) -> u8 {
        let mut value = 0xff;
        if a & 0x8000 == 0 {
            value &= mem.rom()[usize::from(a & 0x1fff)];
        }
        if a & 0x2000 != 0 {
            value &= !self
                .keys
                .get(usize::from(self.control & 15))
                .copied()
                .unwrap_or_default();
        }
        if a & 0x4000 != 0 {
            value &= mem.ram[usize::from(a & 0x7ff)];
        }
        value
    }
    fn write(&mut self, mem: &mut Memory<'_>, _: &mut Pins80, a: u16, value: u8) {
        if a & 0x2000 != 0 {
            self.control = value;
        }
        if a & 0x4000 != 0 {
            mem.ram[usize::from(a & 0x7ff)] = value;
        }
    }
    fn sample(&mut self) {
        self.lamps
            .sample(1 << (self.control & 15), u32::from(self.control >> 4 & 3));
    }
}

#[derive(Clone)]
pub struct Machine {
    cpu: z80::Cpu,
    io: Io,
    memory: Memories,
    time: Timebase,
}

impl Machine {
    pub fn new(_: Model, set: &VerifiedSet) -> Self {
        let rom: Vec<_> = (0..8192)
            .map(|i| {
                let a = swap(i, &[12, 11, 3, 7, 9, 10, 8, 6, 5, 4, 2, 1, 0]);
                swap(
                    usize::from(set.bytes().get(a).copied().unwrap_or(0xff)),
                    &[4, 5, 0, 7, 6, 1, 3, 2],
                ) as u8
            })
            .collect();
        let map = Map::new()
            .rom(0..0x2000, 0, 0x1fff)
            .ram(0xc000..0xe000, 0, 0x7ff);
        Self {
            cpu: z80::Cpu::new(),
            io: Io::default(),
            memory: Memories::new(map, rom.into(), vec![0; 2048]),
            time: Timebase::new(CLOCK, Some(Signal::new(Line::Irq, CLOCK, 418, 81))),
        }
    }
    fn press(
        &mut self,
        row: usize,
        bit: u8,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.io.keys[row] = bit;
        let result = Clocked::run(self, seconds * 2. / 3., stop);
        self.io.keys[row] = 0;
        result?;
        Clocked::run(self, seconds / 3., stop)
    }
    pub fn start(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Clocked::run(self, 2., stop)?;
        // Change Position, New Game, Change Position.
        for bit in [1, 4, 1] {
            self.press(8, bit, 1., stop)?;
        }
        Clocked::run(self, 1., stop)?;
        if level == 2 {
            return Ok(());
        }
        for _ in 0..8 {
            self.press(9, 64, 1., stop)?;
            self.io.lamps.take_bright(100, 10);
            Clocked::run(self, 0.2, stop)?;
            let lit = self.io.lamps.take_bright(100, 10);
            if (0..8).filter(|&i| lit.row(i) & 1 != 0).count() == usize::from(level) {
                return Ok(());
            }
        }
        Err(Halt::Refused)
    }
    fn promote(&mut self, to: Square, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press_promotion(role, stop)?;
        self.press_square(to, 1., stop)
    }
}
impl Clocked for Machine {
    fn seconds(&self) -> f64 {
        self.time.seconds()
    }
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.time.run(
            &mut self.cpu,
            &mut self.memory.bus(&mut self.io),
            seconds,
            stop,
        )
    }
}
impl PressureBoard for Machine {
    fn press_square(
        &mut self,
        s: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.press(s.file() as usize, 128 >> s.rank() as u8, seconds, stop)
    }
    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (row, bit) = match role {
            Role::Queen => (8, 32),
            Role::Rook => (8, 64),
            Role::Bishop => (9, 1),
            Role::Knight => (9, 2),
            _ => return Err(Halt::Refused),
        };
        self.press(row, bit, 1., stop)
    }
    fn own_promotion(
        &mut self,
        to: Square,
        role: Role,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.promote(to, role, stop)
    }
    fn follows_extra_pieces(&self) -> bool {
        false
    }
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let lit = self.io.lamps.take_bright(100, 10);
        let single = |mask| {
            let mut rows = (0..8).filter(|&i| lit.row(i) & mask != 0);
            rows.next().filter(|_| rows.next().is_none())
        };
        (
            single(2u32)
                .zip(single(1u32))
                .map(|(f, r)| Square::new((f + 8 * (7 - r)) as u32)),
            None,
        )
    }
}

impl Hands for Machine {
    fn play(&mut self, pos: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        pressure::play(self, pos, m, stop)?;
        if m.is_promotion() {
            self.press_square(m.to(), 1., stop)?;
        }
        Ok(())
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(9, 32, 1., stop)
    }
    fn answer_within(
        &mut self,
        pos: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        pressure::answer(self, pos, longest, stop)
    }
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("time", &self.time)
            .finish_non_exhaustive()
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = u8;

    fn level(&self, text: &str) -> Option<u8> {
        number_in(text, 2..=8)
    }

    fn first_level(&self) -> u8 {
        2
    }

    fn begin(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.start(level, stop)
    }
}
