//! Chess King Master (1983). Hardware and ROM wiring from MAME chessking/master.cpp
//! (BSD-3-Clause, hap). Keys and promotion follow Sandro Ronco's ckmaster.lua.
use crate::bus8::{Io80, Map, Memory, Pins80};
use crate::cpu::z80;
use crate::follow::{Clocked, Follower, Halt, Hands, Shown};
use crate::pressure::{self, PressureBoard};
use crate::run80::{Line, Memories, Sampler, Signal, Timebase};
use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Role, Square};
use std::time::Duration;

// Approximate the extra M1 wait on the 4 MHz Z80 at eight T states per fetch.
const CLOCK: u32 = 4_000_000 * 8 / 9;
fn swap(value: usize, bits: &[u8]) -> usize {
    bits.iter()
        .fold(0, |out, bit| (out << 1) | ((value >> bit) & 1))
}
#[derive(Clone, Default)]
struct Io {
    control: u8,
    keys: [u8; 10],
    lamps: Box<Sampler>,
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
    pub fn new(set: &[u8]) -> Self {
        let rom: Vec<_> = (0..8192)
            .map(|i| {
                let a = swap(i, &[12, 11, 3, 7, 9, 10, 8, 6, 5, 4, 2, 1, 0]);
                swap(
                    usize::from(set.get(a).copied().unwrap_or(0xff)),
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
            self.io.lamps.take(100, 10);
            Clocked::run(self, 0.2, stop)?;
            let lit = self.io.lamps.take(100, 10);
            if (0..8).filter(|&i| lit.row(i) & 1 != 0).count() == usize::from(level) {
                return Ok(());
            }
        }
        Err(Halt::Crashed)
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
    fn seconds(&self) -> f64 {
        Clocked::seconds(self)
    }
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Clocked::run(self, seconds, stop)
    }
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
            _ => return Err(Halt::Crashed),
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
        let lit = self.io.lamps.take(100, 10);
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
    ) -> Option<Shown> {
        pressure::answer(self, pos, longest, stop)
    }
}

#[derive(Clone, Debug)]
pub struct Master {
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}
fn level_number(level: &str) -> Option<u8> {
    level.parse().ok().filter(|n| (2..=8).contains(n))
}
impl Master {
    pub fn new(set: &[u8], level: &str) -> Self {
        Self {
            fresh: Machine::new(set),
            level: level_number(level).unwrap_or(2),
            follower: Follower::default(),
        }
    }
    pub fn find(
        &mut self,
        position: &Chess,
        history: &[Chess],
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        self.find_within(position, history, crate::follow::LONGEST, stop)
    }
    pub fn find_within(
        &mut self,
        position: &Chess,
        history: &[Chess],
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        self.follower.find(
            || {
                let mut machine = self.fresh.clone();
                machine.start(self.level, stop)?;
                Ok(machine)
            },
            position,
            history,
            longest,
            stop,
        )
    }
}
impl Engine for Master {
    fn name(&self) -> &'static str {
        "Chess King Master 1983"
    }
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if name.eq_ignore_ascii_case("level")
            && let Some(n) = level_number(value)
            && n != self.level
        {
            self.level = n;
            self.follower.clear();
        }
    }
    fn new_game(&mut self) {
        self.follower.clear();
    }

    fn idle(&mut self) -> Option<Duration> {
        self.follower.idle()
    }

    fn hurried_by(&mut self, hurry: &femtochess_engines::StopFlag) -> bool {
        self.follower.hurried_by(hurry)
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        let stop = || limits.stop.is_stopped();
        let longest = crate::follow::longest(limits, position);
        let best = self.find_within(position, history, longest, &stop)?;
        Some(SearchResult {
            best,
            ponder: None,
            score: None,
        })
    }
}
impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("time", &self.time)
            .finish_non_exhaustive()
    }
}
