//! Saitek Mephisto MM VI, H8/325 and the modular magnetic board. Wiring from
//! MAME's hegenerglaser/mm6.cpp, mboard.cpp, mdisplay3.cpp (BSD-3-Clause,
//! copyright Sandro Ronco, hap).
//! Level selector and rotated board follow Sandro Ronco's mm6.lua.
use crate::cpu::h8::{Board, Core, Part};
use crate::follow::{Clocked, Follower, Halt, Hands, Shown, move_from_to};
use crate::mephisto::Key;
use crate::run68k::{Leds, ranks_of};
use crate::sensors::{self, SensorBoard};
use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role, Square};
use std::time::Duration;

/// 93C56 in 16-bit mode. The Microwire command carries eight address bits,
/// the low seven select a word. The chip is part of the takeback snapshot.
/// Writes complete immediately. A new machine starts with an erased chip.
#[derive(Clone, Debug)]
struct Eeprom {
    words: Box<[u16; 128]>,
    enabled: bool,
    pins: u8,
    bits: u8,
    command: u16,
    data: u16,
    out: u8,
}

impl Eeprom {
    fn new() -> Self {
        Self {
            words: Box::new([0xffff; 128]),
            enabled: false,
            pins: 0,
            bits: 0,
            command: 0,
            data: 0,
            out: 1,
        }
    }

    fn drive(&mut self, pins: u8) {
        let old = std::mem::replace(&mut self.pins, pins);
        if pins & 8 == 0 {
            self.bits = 0;
            self.command = 0;
            self.out = 1;
            return;
        }
        // Clock rising while CS was already asserted.
        if old & 12 != 8 || pins & 4 == 0 {
            return;
        }
        let bit = u16::from(pins >> 1 & 1);
        if self.bits == 0 && bit == 0 {
            return;
        }
        if self.bits < 11 {
            self.command = self.command << 1 | bit;
            self.bits += 1;
            if self.bits == 11 {
                let address = usize::from(self.command & 127);
                match self.command >> 6 & 15 {
                    0 => self.enabled = false,
                    2 if self.enabled => self.words.fill(0xffff),
                    3 => self.enabled = true,
                    8..=11 => self.out = 0, // READ dummy bit
                    12..=15 if self.enabled => self.words[address] = 0xffff,
                    _ => {}
                }
            }
            return;
        }
        let address = usize::from(self.command & 127);
        if self.command >> 8 & 3 == 2 {
            self.out = (self.words[address] >> (26 - self.bits) & 1) as u8;
            self.bits += 1;
            if self.bits == 27 {
                self.command = (self.command & !127) | ((self.command + 1) & 127);
                self.bits = 11;
            }
        } else if self.bits < 27 {
            self.data = self.data << 1 | bit;
            self.bits += 1;
            if self.bits == 27 && self.enabled {
                match self.command >> 6 & 15 {
                    1 => self.words.fill(self.data),
                    4..=7 => self.words[address] = self.data,
                    _ => {}
                }
            }
        }
    }
}

#[test]
fn serial_memory_obeys_write_enable_and_survives_a_snapshot() {
    fn send(mem: &mut Eeprom, bits: u16, count: u8) -> u16 {
        let mut data = 0;
        for i in (0..count).rev() {
            let pins = 8 | ((bits >> i) as u8 & 1) << 1;
            mem.drive(pins);
            mem.drive(pins | 4);
            data = data << 1 | u16::from(mem.out);
        }
        data
    }
    let mut chip = Eeprom::new();
    for enabled in [false, true] {
        chip.drive(0);
        send(&mut chip, 0x52a, 11);
        send(&mut chip, 0x1234, 16);
        let mut copy = chip.clone();
        copy.drive(0);
        send(&mut copy, 0x62a, 11);
        assert_eq!(
            send(&mut copy, 0, 16),
            if enabled { 0x1234 } else { 0xffff }
        );
        assert_eq!(send(&mut copy, 0, 16), 0xffff);
        chip.drive(0);
        send(&mut chip, 0x4c0, 11);
    }
}

#[derive(Clone, Debug)]
struct Io {
    eeprom: Eeprom,
    data: u8,
    control: u8,
    rows: u8,
    latched: u8,
    sensors: u8,
    led: u8,
    keys: [u8; 2],
    mux: u8,
    board: u64,
    clock: bool,
    lcd: u32,
    symbols: u32,
}
impl Io {
    fn input(&self) -> u8 {
        let mut v = 0xff;
        for i in 0..8 {
            if self.rows & (1 << i) == 0 {
                v &= !(self.board >> (8 * i)) as u8;
            }
        }
        v
    }
    fn update(&mut self) {
        if self.control & 4 != 0 {
            self.rows = self.data;
        }
        if self.control & 8 != 0 {
            self.latched = self.data;
        }
        if self.control & 1 != 0 {
            self.sensors = self.input();
        } else {
            self.led = self.latched;
        }
    }
}
impl Board for Io {
    fn read_port(&mut self, _: u64, port: u8) -> u8 {
        match port {
            2 => match self.control & 3 {
                0 => self.sensors,
                1 => self.input(),
                _ => 0xff,
            },
            3 => {
                let mut result = 0xff;
                for (i, key) in self.keys.iter().enumerate() {
                    if self.mux & (1 << i) != 0 {
                        result &= !key;
                    }
                }
                result
            }
            4 => 0xfe | self.eeprom.out,
            _ => 0xff,
        }
    }
    fn write_port(&mut self, _: u64, port: u8, v: u8, _: u8) {
        match port {
            2 => {
                self.data = v;
                self.update();
            }
            4 => self.eeprom.drive(v),
            5 => {
                if v & 1 == 0 && self.control & 1 != 0 {
                    self.sensors = self.input();
                }
                self.control = v;
                self.update();
            }
            6 => self.mux = !v >> 2 & 3,
            7 => {
                let high = v & 2 != 0;
                if high && !self.clock {
                    self.lcd = self.lcd << 6 | u32::from(self.data & 63);
                }
                self.clock = high;
                match v >> 4 & 3 {
                    0 => self.symbols = self.lcd,
                    3 => self.symbols = !self.lcd,
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
#[derive(Clone, Debug)]
pub struct Machine {
    core: Core<Io>,
    invert: bool,
    seen: Leds,
}
impl Machine {
    pub fn new(rom: &[u8]) -> Self {
        let io = Io {
            eeprom: Eeprom::new(),
            data: 0,
            control: 0,
            rows: 255,
            latched: 0,
            sensors: 255,
            led: 0,
            keys: [0; 2],
            mux: 0,
            board: Chess::default().board().occupied().0,
            clock: false,
            lcd: 0,
            symbols: 0,
        };
        Self {
            core: Core::new(Part::H8325, rom, 10_000_000, io),
            invert: false,
            seen: Leds::default(),
        }
    }
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.core.cycles() + (seconds * 10_000_000.) as u64;
        while self.core.cycles() < end {
            let slice = (end - self.core.cycles()).min(10007);
            self.core.run((slice as f64 + 0.5) / 10_000_000., stop)?;
            let io = &self.core.board;
            let lit = ranks_of(io.rows) & (u64::from(io.led) * 0x0101010101010101);
            self.seen
                .sample(if self.invert { lit.reverse_bits() } else { lit });
        }
        Ok(())
    }
    fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (row, bit) = match key {
            Key::Lev => (0, 4),
            Key::Cl => (1, 8),
            Key::Ent => (1, 32),
            Key::F6 => (1, 64),
            Key::E5 => (1, 128),
            Key::D4 => (1, 4),
            Key::C3 => (1, 2),
            _ => return Err(Halt::Crashed),
        };
        self.core.board.keys[row] = bit;
        let r = self.run(seconds * 2. / 3., stop);
        self.core.board.keys[row] = 0;
        r?;
        self.run(seconds / 3., stop)
    }
    pub fn start(&mut self, level: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // Acknowledge the erased EEPROM before the power-on board test.
        self.run(2., stop)?;
        self.press(Key::Cl, 0.5, stop)?;
        self.run(5., stop)?;
        if level != Square::A4 {
            self.press(Key::Lev, 0.25, stop)?;
            // The selected level in the firmware's open LEV menu is a big-endian word.
            self.core.ram_mut()[0x3bc..0x3be]
                .copy_from_slice(&[0, 16 * (level.file() as u8) + 2 * (level.rank() as u8)]);
            self.press(Key::Ent, 0.25, stop)?;
            self.press(Key::Lev, 0.25, stop)?;
            self.run(1., stop)?;
            self.press(Key::Cl, 0.25, stop)?;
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
        let bit = 1u64 << if self.invert { 63 - s as u8 } else { s as u8 };
        if put {
            self.core.board.board |= bit;
        } else {
            self.core.board.board &= !bit;
        }
        self.run(seconds, stop)
    }
    fn press(&mut self, key: Key, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(key, s, stop)
    }
    fn display(&self) -> [u8; 4] {
        [0; 4]
    }
    fn display_text(&self) -> String {
        String::new()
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
    // The destination flashes for half a second in each one-second cycle.
    fn look(&self) -> f64 {
        1.05
    }
    fn shown_move(&mut self, pos: &Chess) -> Option<Move> {
        let lit = self.seen.take();
        let from = (lit & pos.us()).single_square()?;
        let to = (lit & !pos.us()).single_square()?;
        // LCD common 1, outputs 14, 16, 17, 19 after the display module wiring.
        let role = [2, 8, 9, 3]
            .into_iter()
            .zip([Role::Queen, Role::Rook, Role::Bishop, Role::Knight])
            .find_map(|(i, r)| (self.core.board.symbols & (1 << i) != 0).then_some(r));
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
        self.invert = true;
        self.press(Key::Ent, 0.5, stop)
    }
    fn play(&mut self, p: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        sensors::play(self, p, m, stop)
    }
    fn answer_within(&mut self, p: &Chess, longest: f64, stop: &dyn Fn() -> bool) -> Option<Shown> {
        sensors::answer(self, p, longest, stop)
    }
}
#[derive(Clone, Debug)]
pub struct Mm6 {
    fresh: Machine,
    level: Square,
    follower: Follower<Machine>,
}
fn level_number(level: &str) -> Option<Square> {
    level.trim().to_ascii_lowercase().parse().ok()
}
impl Mm6 {
    pub fn new(set: &[u8], level: &str) -> Self {
        Self {
            fresh: Machine::new(set),
            level: level_number(level).unwrap_or(Square::A4),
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
impl Engine for Mm6 {
    fn name(&self) -> &'static str {
        "Mephisto MM VI 1996"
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
