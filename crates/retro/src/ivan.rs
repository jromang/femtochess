//! Excalibur's H8 chess computers by Ron Nelson. Wiring from MAME's excalibur/
//! ivant.cpp, ivanto.cpp and grandmaster.cpp (BSD-3-Clause, hap). Display
//! decoding and keys follow Sandro Ronco's mame-chessengine interfaces.
//! The first Ivan executes code from its speech ROM too. Speech is not played.
use crate::cpu::h8::{Board, Core, Part};
use crate::follow::{Clocked, Follower, Halt, Hands, Shown, move_from_to};
use crate::keypad::square_shown;
use crate::mephisto::{Key, segment_char};
use crate::sensors::{self, SensorBoard};
use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role, Square};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Ivanto,
    Ivant,
    Igor,
    Egrandmas,
}
impl Model {
    pub const ALL: [Self; 4] = [Self::Ivanto, Self::Ivant, Self::Igor, Self::Egrandmas];
    pub fn of_set(set: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.set() == set)
    }
    pub fn set(self) -> &'static str {
        match self {
            Self::Ivanto => "ivanto",
            Self::Ivant => "ivant",
            Self::Igor => "igor",
            Self::Egrandmas => "egrandmas",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Ivanto => "Ivan the Terrible 1996",
            Self::Ivant => "Ivan the Terrible 1997",
            Self::Igor => "Igor 1997",
            Self::Egrandmas => "Grandmaster 1997",
        }
    }
}
#[derive(Clone)]
struct Io {
    bank: std::sync::Arc<[u8]>,
    model: Model,
    port: [u8; 8],
    lines: [u8; 10],
    latch: u32,
    lcd: [u32; 3],
    changed: u64,
    pins: (u32, u8, u8),
}
impl Io {
    fn inputs(&self) -> u8 {
        let p = self.port;
        let mux = match self.model {
            Model::Ivanto => {
                (!self.latch >> 22 & 0x1f0)
                    | (!self.latch >> 20 & 15)
                    | (u32::from(!p[5] & 32) << 4)
            }
            Model::Egrandmas => {
                u32::from(!p[4] & 0xbf) | (u32::from(!p[5] & 32) << 1) | (u32::from(!p[5] & 6) << 7)
            }
            _ => {
                u32::from(!p[2] >> 6 & 1)
                    | (u32::from(!p[7] & 0xfc) >> 1)
                    | (u32::from(!p[7] & 1) << 8)
                    | (u32::from(!p[7] & 2) << 6)
                    | (u32::from(!p[5] & 32) << 4)
            }
        };
        let mut data = 0xff;
        for (i, &line) in self.lines.iter().enumerate() {
            if mux & (1 << i) != 0 {
                data &= !line;
            }
        }
        if self.model == Model::Egrandmas {
            data & 0xf0 | data.reverse_bits() >> 4
        } else {
            data
        }
    }
    fn common(&mut self, now: u64, next: u32, value: u8, direction: u8) {
        let (segments, data, mask) = self.pins;
        if self.pins == (next, value, direction) {
            return;
        }
        // Ignore the transients while the firmware shifts in the next row.
        if now - self.changed >= 1000 {
            for (i, row) in self.lcd.iter_mut().enumerate() {
                if mask & (1 << i) != 0 {
                    *row = (if data & (1 << i) == 0 {
                        segments
                    } else {
                        !segments
                    }) & 0xffffff;
                }
            }
        }
        self.pins = (next, value, direction);
        self.changed = now;
    }
    fn digits(&self) -> [u8; 4] {
        // A segment number is 24 times its LCD common plus the output pin.
        let map = match self.model {
            Model::Ivanto => [
                [0, 21, 45, 46, 22, 24, 23],
                [4, 19, 43, 44, 20, 27, 3],
                [9, 14, 38, 39, 15, 32, 8],
                [11, 12, 36, 37, 13, 34, 10],
            ],
            Model::Egrandmas => [
                [32, 35, 11, 56, 10, 34, 8],
                [31, 30, 53, 54, 55, 7, 6],
                [28, 36, 12, 60, 52, 29, 4],
                [38, 39, 15, 62, 13, 37, 14],
            ],
            _ => [
                [47, 33, 9, 10, 34, 23, 35],
                [43, 30, 6, 8, 32, 20, 44],
                [38, 31, 7, 2, 26, 15, 39],
                [36, 24, 0, 1, 25, 13, 37],
            ],
        };
        map.map(|digit: [usize; 7]| {
            digit.iter().rev().fold(0, |bits, &i| {
                (bits << 1) | ((self.lcd[i / 24] >> (i % 24)) & 1) as u8
            })
        })
    }
}

impl Board for Io {
    fn read(&mut self, _: u64, a: u16) -> u8 {
        // Ivan's first version executes part of the program from the banked sound ROM.
        if (0x8000..0xc000).contains(&a) {
            let i = usize::from(!self.port[4] & 63) * 0x4000 + usize::from(a & 0x3fff);
            self.bank.get(i).copied().unwrap_or(0xff)
        } else {
            0xff
        }
    }
    fn read_port(&mut self, _: u64, port: u8) -> u8 {
        match port {
            3 => 0,
            4 if self.model == Model::Ivanto => self.inputs() | 0x7f,
            5 if self.model != Model::Ivanto => self.inputs() >> 7 | 0xfe,
            6 => self.inputs() | 0x80,
            _ => 0xff,
        }
    }
    fn write_port(&mut self, now: u64, port: u8, value: u8, mask: u8) {
        self.port[port as usize] = value;
        let p = self.port;
        match (self.model, port) {
            (Model::Ivanto, 7) => {
                let mut seg = 0;
                for i in 0..4 {
                    seg |= ((self.latch >> (8 * i + 2)) & 63) << (6 * i);
                }
                self.common(now, seg, value & 3, mask & 3);
            }
            (Model::Egrandmas, 7) => self.common(
                now,
                u32::from_le_bytes([p[1], p[2], p[3], 0]),
                value >> 5,
                mask >> 5,
            ),
            (Model::Ivant | Model::Igor, 5) => self.common(
                now,
                u32::from_le_bytes([p[7], p[2].reverse_bits(), p[1].reverse_bits(), 0]),
                value >> 3 & 3,
                mask >> 3 & 3,
            ),
            _ => {}
        }
    }
    fn write(&mut self, now: u64, address: u16, value: u8) {
        if self.model == Model::Ivanto {
            for i in 0..4 {
                let bit = 1 << ((address & 7) + 8 * i);
                if value & (1 << i) != 0 {
                    self.latch |= bit;
                } else {
                    self.latch &= !bit;
                }
            }
            self.write_port(now, 7, self.port[7], self.pins.2);
        }
    }
}

#[derive(Clone)]
pub struct Machine {
    core: Core<Io>,
}
impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("model", &self.core.board.model)
            .field("seconds", &self.core.seconds())
            .field("pc", &self.core.cpu.pc)
            .field("display", &self.display_text())
            .field("digits", &self.display())
            .field("lcd", &self.core.board.lcd)
            .field("latch", &self.core.board.latch)
            .field("port", &self.core.board.port)
            .finish_non_exhaustive()
    }
}
impl Machine {
    pub fn new(model: Model, set: &[u8]) -> Self {
        let (part, clock) = match model {
            Model::Ivanto => (Part::H83256, 10_000_000),
            Model::Ivant => (Part::H83216, 12_000_000),
            _ => (Part::H83214, 12_000_000),
        };
        let mut board = Io {
            bank: if model == Model::Ivanto {
                set.get(0x8000..).unwrap_or_default().into()
            } else {
                std::sync::Arc::default()
            },
            model,
            port: [0xff; 8],
            lines: [0; 10],
            latch: 0,
            lcd: [0; 3],
            changed: 0,
            pins: (0, 0, 0),
        };
        if model == Model::Egrandmas {
            board.lines[..8].copy_from_slice(&Chess::default().board().occupied().0.to_le_bytes());
        }
        Self {
            core: Core::new(
                part,
                if model == Model::Ivanto {
                    &set[..set.len().min(0x8000)]
                } else {
                    set
                },
                clock,
                board,
            ),
        }
    }
    fn model(&self) -> Model {
        self.core.board.model
    }
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model() == Model::Egrandmas {
            return self.core.run(seconds, stop);
        }
        // P64-P66 double as IRQ pins. MAME polls the input lines every millisecond.
        let ms = (seconds * 1000.).round() as u32;
        for _ in 0..ms {
            let inputs = self.core.board.inputs();
            for i in 0..3 {
                self.core.set_irq(i, inputs & (16 << i) == 0);
            }
            self.core.run(0.001, stop)?;
        }
        Ok(())
    }
    fn touch(
        &mut self,
        row: usize,
        bit: u8,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.core.board.lines[row] = bit;
        let r = self.run(seconds * 2. / 3., stop);
        self.core.board.lines[row] = 0;
        r?;
        self.run(seconds / 3., stop)
    }
    pub fn start(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1., stop)?;
        if self.model() != Model::Egrandmas {
            // Option, No: turn down the volume, disable effects and speech.
            // Zero in the sequence leaves the keypad untouched for a second.
            self.run(5., stop)?;
            for key in [8, 1, 1, 8, 0, 1, 0, 8, 0, 1, 0, 0] {
                self.touch(8, key, 1., stop)?;
            }
            self.touch(9, 16, 0.5, stop)?;
            self.run(1., stop)?;
            // New Game exits the clock display.
            self.touch(8, 16, 1., stop)?;
            self.run(1., stop)?;
        }
        if level != 6 {
            let grand = self.model() == Model::Egrandmas;
            let lev = if matches!(self.model(), Model::Ivanto | Model::Egrandmas) {
                128
            } else {
                64
            };
            self.touch(9, lev, 1.5, stop)?;
            // The arrows wrap at 100. Look at the LCD after every press. A
            // multiplexed digit may be in transition for one refresh.
            for _ in 0..60 {
                let [label, _, tens, units] = self.display();
                let digit = |pattern: u8| {
                    [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f]
                        .iter()
                        .position(|&s| s == pattern)
                        .map(|n| n as u8)
                };
                let current = digit(units).zip(if tens == 0 { Some(0) } else { digit(tens) });
                let Some((u, t)) = current.filter(|_| label == 0x38) else {
                    self.run(0.05, stop)?;
                    continue;
                };
                let n = 10 * t + u;
                if n == level % 100 {
                    let (row, bit) = if grand { (8, 32) } else { (9, 16) };
                    return self.touch(row, bit, 1.5, stop);
                }
                let key = if (level + 100 - n) % 100 <= 50 {
                    128
                } else if grand {
                    64
                } else {
                    1
                };
                self.touch(if grand { 9 } else { 8 }, key, 0.6, stop)?;
                self.run(0.55, stop)?;
            }
            return Err(Halt::Crashed);
        }
        Ok(())
    }
}
impl SensorBoard for Machine {
    fn run(&mut self, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(s, stop)
    }
    fn seconds(&self) -> f64 {
        self.core.seconds()
    }
    fn set_square(
        &mut self,
        s: Square,
        put: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        if self.model() == Model::Egrandmas {
            let line = &mut self.core.board.lines[s.rank() as usize];
            let bit = 1 << (s.file() as u8);
            if put {
                *line |= bit;
            } else {
                *line &= !bit;
            }
            self.run(seconds, stop)
        } else {
            self.touch(s.file() as usize, 128 >> (s.rank() as u8), 1.5, stop)
        }
    }
    fn display(&self) -> [u8; 4] {
        self.core.board.digits()
    }
    fn display_text(&self) -> String {
        self.display().into_iter().map(segment_char).collect()
    }
    fn promotion_key(&self, role: Role) -> Key {
        match role {
            Role::Rook => Key::E5,
            Role::Bishop => Key::D4,
            Role::Knight => Key::C3,
            _ => Key::F6,
        }
    }
    fn promotion_entered(&self) -> bool {
        false
    }
    fn promotion_pages(&self) -> Option<(&'static [Key], Key, Key)> {
        None
    }
    fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (row, bit) = match (self.model(), key) {
            (Model::Egrandmas, Key::Cl) => (8, 32),
            (_, Key::Cl) => (9, 16),
            (Model::Ivanto, Key::F6) => (9, 2),
            (Model::Egrandmas, Key::F6) => (9, 8),
            (_, Key::F6) => (8, 4),
            (Model::Egrandmas, Key::D4) => (9, 16),
            (_, Key::D4) => (9, 4),
            (Model::Ivant | Model::Igor, Key::C3) => (9, 128),
            (_, Key::C3) => (9, 64),
            (Model::Ivant | Model::Igor, Key::E5) => (9, 64),
            (_, Key::E5) => (9, 128),
            _ => return Err(Halt::Crashed),
        };
        self.touch(row, bit, seconds, stop)
    }
    fn promotion_after(
        &mut self,
        to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        self.run(0.5, stop)?;
        if self.model() == Model::Egrandmas {
            let addr = if to.rank() as u8 == 0 { 0x300 } else { 0x346 };
            let piece = self.core.ram()[addr + to.file() as usize] & 7;
            Ok(match piece {
                1 => Some(Role::Knight),
                2 => Some(Role::Bishop),
                3 => Some(Role::Rook),
                _ => Some(Role::Queen),
            })
        } else {
            Ok(None)
        }
    }
    fn shown_move(&mut self, pos: &Chess) -> Option<Move> {
        let [a, b, c, d] = self.display();
        let from = square_shown(a, b)?;
        let to = square_shown(c, d)?;
        let (row, bits) = match self.model() {
            Model::Ivanto => (1, [9, 7, 6, 4]),
            _ => (0, [14, 16, 17, 19]),
        };
        let role = if self.model() == Model::Egrandmas {
            None
        } else {
            bits.into_iter()
                .zip([Role::Queen, Role::Rook, Role::Bishop, Role::Knight])
                .find_map(|(i, r)| (self.core.board.lcd[row] & (1 << i) != 0).then_some(r))
        };
        move_from_to(pos, from, to, role)
    }
}
impl Clocked for Machine {
    fn run(&mut self, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(s, stop)
    }
    fn seconds(&self) -> f64 {
        self.core.seconds()
    }
}
impl Hands for Machine {
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.touch(9, 32, 1., stop)?;
        if self.model() != Model::Egrandmas {
            self.run(0.5, stop)?;
            self.touch(8, 1, 1., stop)?;
        }
        Ok(())
    }
    fn play(&mut self, p: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        sensors::play(self, p, m, stop)
    }
    fn answer_within(&mut self, p: &Chess, longest: f64, stop: &dyn Fn() -> bool) -> Option<Shown> {
        sensors::answer(self, p, longest, stop)
    }
}
#[derive(Clone, Debug)]
pub struct Ivan {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}
fn level_number(level: &str) -> Option<u8> {
    level.parse().ok().filter(|n| (1..=100).contains(n))
}
impl Ivan {
    pub fn new(model: Model, set: &[u8], level: &str) -> Self {
        Self {
            model,
            fresh: Machine::new(model, set),
            level: level_number(level).unwrap_or(6),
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
impl Engine for Ivan {
    fn name(&self) -> &str {
        self.model.name()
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
