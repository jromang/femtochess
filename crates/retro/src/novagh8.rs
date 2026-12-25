//! Novag H8/300 chess machines. Hardware after MAME's novag/{diamond,
//! sapphire,emerclp,zircon2}.cpp (BSD-3-Clause, hap). Key sequences,
//! Sapphire's move list and promotion indicators after Sandro Ronco's
//! mame-chessengine interfaces.
//!
//! The Diamonds and Sapphires have banked memory, and share the same
//! second-generation firmware. The Sapphires have a keypad instead of a
//! pressure board. The other models use rank and file LEDs to indicate moves.

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, File, Move, Rank, Role, Square};
use std::sync::Arc;
use std::time::Duration;

use crate::cpu::h8::{Board, Core, Part};
use crate::follow::{self, Clocked, Follower, Halt, Hands, Shown};
use crate::keypad::{self, Keypad};
use crate::leds::Matrix;
use crate::pressure::{self, PressureBoard};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Model {
    Sapphire,
    Sapphire2,
    Diamond,
    Diamond2,
    Zircon,
    Emerald,
    Obsidian,
}
use Model::{Diamond, Diamond2, Emerald, Obsidian, Sapphire, Sapphire2, Zircon};

impl Model {
    pub const ALL: [Model; 7] = [
        Sapphire, Sapphire2, Diamond, Diamond2, Zircon, Emerald, Obsidian,
    ];

    pub fn set(self) -> &'static str {
        match self {
            Sapphire => "sapphire",
            Sapphire2 => "sapphire2",
            Diamond => "diamond",
            Diamond2 => "diamond2",
            Zircon => "zircon2",
            Emerald => "emerclp",
            Obsidian => "obsidian",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Sapphire => "Sapphire 1994",
            Sapphire2 => "Sapphire II 1997",
            Diamond => "Diamond 1994",
            Diamond2 => "Diamond II 1997",
            Zircon => "Zircon II 1995",
            Emerald => "Emerald Classic Plus 1997",
            Obsidian => "Obsidian 2003",
        }
    }

    pub fn of_set(set: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.set() == set)
    }

    fn keypad(self) -> bool {
        matches!(self, Sapphire | Sapphire2)
    }
    fn banked(self) -> bool {
        matches!(self, Diamond | Diamond2 | Sapphire | Sapphire2)
    }

    fn level(self, name: &str) -> Option<Square> {
        let name = name.trim();
        if name.is_empty() {
            return Some(if matches!(self, Emerald | Obsidian) {
                Square::C1
            } else {
                Square::B2
            });
        }
        if matches!(self, Diamond | Diamond2 | Zircon) {
            return Square::from_ascii(name.as_bytes()).ok();
        }
        let (mode, n) = name.split_once(' ')?;
        let n = n.parse::<u8>().ok()?;
        let (modes, width): (&[&str], u8) = if self.keypad() {
            (&["TR", "AT", "SD"], 8)
        } else {
            (&["TR", "AT", "FT", "SD"], 16)
        };
        if !(1..=width).contains(&n) {
            return None;
        }
        let group = modes.iter().position(|&s| s.eq_ignore_ascii_case(mode))? as u8;
        let index = u32::from(group * width + n - 1);
        Some(Square::from_coords(
            File::new(index / 8),
            Rank::new(index % 8),
        ))
    }
}

#[derive(Clone)]
struct Io {
    model: Model,
    book: Arc<[u8]>,
    ram: Box<[u8]>,
    keys: [u8; 3],
    square: Option<Square>,
    ports: [u8; 8],
    leds: Matrix<16>,
    shift: u32,
    lcd: [Matrix<16>; 4],
}

impl Io {
    fn mux(&self) -> u8 {
        match self.model {
            Diamond | Diamond2 => ((!self.ports[4] >> 2) & 15) | ((!self.ports[5] << 2) & 0xf0),
            Sapphire | Sapphire2 => !self.ports[4] >> 3 & 7,
            _ => !self.ports[1],
        }
    }

    fn bank(&self) -> (bool, usize) {
        let cs = if self.model == Diamond {
            self.ports[4] & 2 != 0
        } else {
            self.ports[6] & 8 != 0
        };
        let bank = if self.model == Sapphire {
            self.ports[4] >> 1
        } else {
            self.ports[6] >> 4
        };
        (cs, usize::from(bank & 3) * 0x8000)
    }

    fn update_lcd(&mut self, now: u64) {
        let p = &self.ports;
        let (common, segments) = match self.model {
            Diamond | Sapphire => {
                let extra = if self.model == Diamond {
                    self.shift >> 16
                } else {
                    u32::from(p[6] >> 4)
                };
                (self.shift >> 8, self.shift & 255 | ((extra & 3) << 8))
            }
            Diamond2 | Sapphire2 => (self.shift >> 16, self.shift & 0xffff),
            Emerald | Obsidian => (
                u32::from(p[3]),
                u32::from(p[4] & 15) | u32::from(p[5] & 0x3c) << 2 | u32::from(p[7]) << 8,
            ),
            Zircon => (u32::from(p[2]), u32::from(p[3]) | u32::from(p[7]) << 8),
        };
        for (i, row) in self.lcd.iter_mut().enumerate() {
            let data = match common >> (2 * i) & 3 {
                0 => segments,
                3 => !segments,
                _ => 0,
            };
            row.set(now, 1, data & 0xffff);
        }
    }
}

impl Board for Io {
    #[cfg(feature = "h8-jit")]
    fn ram_window(&mut self) -> Option<&mut [u8; 32768]> {
        let (ram, bank) = self.bank();
        if self.model.banked() && ram {
            (&mut self.ram[bank..bank + 0x8000]).try_into().ok()
        } else {
            None
        }
    }

    fn read_port(&mut self, _now: u64, port: u8) -> u8 {
        let mux = self.mux();
        let pressed = self
            .square
            .filter(|sq| mux & (1 << u8::from(sq.rank())) != 0);
        let keys = self.keys.iter().enumerate().fold(0, |bits, (i, &k)| {
            if self.model.keypad() {
                if mux & (1 << i) != 0 { bits | k } else { bits }
            } else if mux & k != 0 {
                bits | 1 << i
            } else {
                bits
            }
        });
        match (self.model, port) {
            (Sapphire | Sapphire2 | Diamond2, 2) => 0x7f,
            (Sapphire | Sapphire2, 5) => !(keys << 2) | 0xc3,
            (Sapphire | Sapphire2, 7) => !(keys >> 4),
            (Diamond, 2) | (Diamond2, 4) => {
                if pressed.is_some() {
                    0x7f
                } else {
                    0xff
                }
            }
            (Diamond | Diamond2, 7) => {
                let file = pressed.map_or(0, |sq| 7 - u8::from(sq.file()));
                !((file | keys) << 1)
            }
            (Emerald | Obsidian, 2) => pressed.map_or(0xff, |sq| !(0x80 >> u8::from(sq.file()))),
            (Emerald | Obsidian, 4) => !(keys << 6),
            (Zircon, 4) => pressed.map_or(0xff, |sq| !(1 << u8::from(sq.file()))),
            (Zircon, 5) => !keys,
            (Diamond2, 6) => 0xbb,
            (_, 6) if self.model.banked() => 0xbf,
            (_, 6) => 0xef,
            _ => 0xff,
        }
    }

    fn write_port(&mut self, now: u64, port: u8, value: u8, _mask: u8) {
        let old = self.ports[usize::from(port)];
        self.ports[usize::from(port)] = value;
        let p = &self.ports;
        let select = match self.model {
            Diamond => !p[7] & 1 | (!p[6] >> 2) & 2,
            Diamond2 => !p[7] & 1 | !p[4] & 2,
            Emerald | Obsidian => !p[4] >> 4 & 3,
            Zircon => !p[6] >> 6 & 1 | (!p[6] >> 4) & 2,
            _ => 0,
        };
        self.leds.set(now, u32::from(select), u32::from(self.mux()));
        if self.model.banked() {
            if port != 6 {
                return;
            }
            if value & 1 != 0 && old & 1 == 0 {
                self.shift = self.shift << 1 | u32::from(value >> 1 & 1);
            }
            if matches!(self.model, Sapphire | Diamond) && value & 4 != 0 {
                self.shift = 0;
            }
        }
        self.update_lcd(now);
    }

    fn read(&mut self, _now: u64, address: u16) -> u8 {
        if address < 0x8000 || !self.model.banked() {
            return 0xff;
        }
        let (ram, bank) = self.bank();
        let offset = usize::from(address & 0x7fff);
        if ram {
            self.ram[bank + offset]
        } else {
            self.book[(bank + offset) % self.book.len()]
        }
    }

    fn write(&mut self, _now: u64, address: u16, value: u8) {
        let (ram, bank) = self.bank();
        if address >= 0x8000 && self.model.banked() && ram {
            self.ram[bank + usize::from(address & 0x7fff)] = value;
        }
    }
}

#[derive(Clone)]
struct Machine {
    model: Model,
    core: Core<Io>,
    ply: usize,
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("model", &self.model)
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

impl Machine {
    fn new(model: Model, set: &[u8]) -> Self {
        let (part, clock) = match model {
            Sapphire2 | Diamond2 => (Part::H8325, 16_000_000),
            Obsidian => (Part::H83214, 16_000_000),
            _ => (Part::H8325, 13_300_856),
        };
        let io = Io {
            model,
            book: Arc::from(&set[0x8000..]),
            ram: vec![0; if model.banked() { 0x20000 } else { 0 }].into_boxed_slice(),
            keys: [0; 3],
            square: None,
            ports: [0xff; 8],
            leds: Matrix::new(8),
            shift: 0,
            lcd: std::array::from_fn(|_| Matrix::new(16)),
        };
        let mut core = Core::new(part, &set[..0x8000], clock, io);
        core.set_irq(if model.banked() { 2 } else { 0 }, true);
        Self {
            model,
            core,
            ply: 0,
        }
    }

    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.run(seconds, stop)
    }
    fn seconds(&self) -> f64 {
        self.core.seconds()
    }

    /// Read the LCD over one scan interval. The older four-digit glass
    /// and the Zircon show a piece letter. The later glass has piece icons.
    fn promotion_shown(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<Role>, Halt> {
        let now = self.core.cycles();
        for row in &mut self.core.board.lcd {
            row.look(now);
        }
        self.run(0.35, stop)?;
        let now = self.core.cycles();
        let rows = self.core.board.lcd.each_mut().map(|r| r.look(now));
        let pins = match self.model {
            Diamond | Sapphire | Zircon => [(0, 1), (1, 1), (2, 1), (3, 0), (2, 0), (0, 0), (1, 0)],
            _ => {
                return Ok([7, 9, 12, 14]
                    .into_iter()
                    .zip([Role::Queen, Role::Rook, Role::Bishop, Role::Knight])
                    .find_map(|(bit, role)| rows[0].lit(0, bit, 0.07).then_some(role)));
            }
        };
        let digit = pins
            .into_iter()
            .enumerate()
            .fold(0, |bits, (i, (row, col))| {
                bits | (u8::from(rows[row].lit(0, col, 0.07)) << i)
            });
        Ok(match digit {
            0x67 => Some(Role::Queen),
            0x50 => Some(Role::Rook),
            0x7c => Some(Role::Bishop),
            0x54 => Some(Role::Knight),
            _ => None,
        })
    }

    fn press(&mut self, row: usize, mask: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = if self.model.keypad() { 0.6 } else { 0.5 };
        self.core.board.keys[row] = mask;
        let held = self.run(key, stop);
        self.core.board.keys[row] = 0;
        held?;
        self.run(0.25, stop)
    }

    fn enter_square(&mut self, sq: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(2, 0x80 >> u8::from(sq.file()), stop)?;
        self.press(2, 0x80 >> u8::from(sq.rank()), stop)
    }

    fn go_key(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match self.model {
            Sapphire | Sapphire2 => self.press(0, 0x80, stop),
            Diamond | Diamond2 => self.press(0, 1, stop),
            _ => self.press(1, 1, stop),
        }
    }

    /// The original Sapphire and Diamond have a firmware bug in the AT
    /// levels. Program TR 1 as one move per interval, as in the manual and
    /// Ronco's interfaces. Verify advances the blinking digit.
    fn timed_move(&mut self, level: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let seconds = [2, 5, 10, 15, 30, 60, 120, 180][usize::from(level.rank())];
        let (verify, inc, dec) = if self.model == Sapphire {
            ((0, 0x20), (0, 0x40), (1, 0x40))
        } else {
            ((2, 2), (1, 2), (1, 1))
        };
        self.select_level(Square::A1, stop)?;
        for (digit, want) in [
            (2, 0),
            (3, 1),
            (0, 0),
            (1, 0),
            (2, 0),
            (3, seconds / 60),
            (2, seconds % 60 / 10),
            (3, seconds % 10),
        ] {
            self.press(verify.0, verify.1, stop)?;
            let mut attempts = 0;
            loop {
                let current = self.read_digit(digit, stop)?;
                let Some(current) = current else {
                    return Err(Halt::Stopped);
                };
                if current == want {
                    break;
                }
                if attempts >= 10 {
                    return Err(Halt::Stopped);
                }
                let (row, mask) = if current < want { inc } else { dec };
                self.press(row, mask, stop)?;
                attempts += 1;
            }
        }
        self.go_key(stop)?;
        self.go_key(stop)?;
        self.run(1., stop)?;
        self.press(0, if self.model == Sapphire { 2 } else { 0x40 }, stop)
    }

    fn read_digit(&mut self, digit: u32, stop: &dyn Fn() -> bool) -> Result<Option<u8>, Halt> {
        let now = self.core.cycles();
        for row in &mut self.core.board.lcd {
            row.look(now);
        }
        self.run(1., stop)?;
        let now = self.core.cycles();
        let rows = self.core.board.lcd.each_mut().map(|r| r.look(now));
        let pins = [(0, 1), (1, 1), (2, 1), (3, 0), (2, 0), (0, 0), (1, 0)];
        let bits = pins
            .into_iter()
            .enumerate()
            .fold(0, |bits, (i, (row, col))| {
                bits | (u8::from(rows[row].lit(0, 2 * digit + col, 0.04)) << i)
            });
        Ok([0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f]
            .into_iter()
            .position(|v| v == bits)
            .map(|d| d as u8))
    }

    fn change_level(&mut self, level: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if matches!(self.model, Sapphire | Diamond) && level.file() == File::B {
            return self.timed_move(level, stop);
        }
        if level == Square::A1 {
            return Ok(());
        }
        self.select_level(level, stop)?;
        self.go_key(stop)
    }

    fn select_level(&mut self, level: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model.keypad() {
            for _ in 0..=u8::from(level.file()) {
                self.press(0, 8, stop)?;
            }
            self.press(2, 0x80 >> u8::from(level.rank()), stop)?;
        } else {
            self.press(usize::from(!self.model.banked()), 0x20, stop)?;
            self.run(1., stop)?;
            self.press_square(level, 1., stop)?;
        }
        Ok(())
    }
}

impl PressureBoard for Machine {
    fn seconds(&self) -> f64 {
        self.seconds()
    }
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(seconds, stop)
    }
    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.core.board.square = Some(square);
        let held = self.run(seconds / 2., stop);
        self.core.board.square = None;
        held?;
        self.run(seconds / 2., stop)
    }
    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let mask = match role {
            Role::Queen => 8u8,
            Role::Rook => 16,
            Role::Bishop => 32,
            Role::Knight => 64,
            _ => return Err(Halt::Stopped),
        };
        if self.model.keypad() {
            self.press(1, mask.reverse_bits(), stop)
        } else {
            self.press(if self.model.banked() { 2 } else { 0 }, mask, stop)
        }
    }
    fn promotion_after(
        &mut self,
        to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        // The Diamonds show the piece directly. The Zircon needs Verify
        // before selecting the square. Emerald and Obsidian show the icon
        // on the destination press and leave verification via Verify, Go.
        if self.model == Zircon {
            self.press(1, 4, stop)?;
            self.press_square(to, 1., stop)?;
        }
        let role = self.promotion_shown(stop)?;
        match self.model {
            Emerald | Obsidian => {
                self.press(1, 4, stop)?;
                self.go_key(stop)?;
            }
            Zircon => self.go_key(stop)?,
            _ => {}
        }
        Ok(role)
    }
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let now = self.core.cycles();
        let duty = self.core.board.leds.look(now);
        let line = |row| {
            let mut lit = (0..8u32).filter(|&bit| duty.lit(row, bit, 0.015));
            let one = lit.next()?;
            lit.next().is_none().then_some(one)
        };
        let sq = line(1).zip(line(0)).map(|(f, r)| {
            Square::from_coords(
                File::new(if self.model == Zircon { f } else { 7 - f }),
                Rank::new(r),
            )
        });
        (sq, None)
    }
}

impl Keypad for Machine {
    fn seconds(&self) -> f64 {
        self.seconds()
    }
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(seconds, stop)
    }
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        // Sapphire stores each played move as source then destination,
        // with rank 8 in the top row of its 0x88 board.
        let start = 0x6c90 + self.ply * 2;
        let ram = self.core.board.ram.get(start..start + 2)?;
        let square = |n: u8| {
            Square::from_coords(
                File::new(u32::from(n & 7)),
                Rank::new(u32::from(7 - (n >> 4 & 7))),
            )
        };
        keypad::move_shown(position, Some(square(ram[0])), Some(square(ram[1])))
    }
}

impl Clocked for Machine {
    fn seconds(&self) -> f64 {
        self.seconds()
    }
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(seconds, stop)
    }
}

impl Hands for Machine {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model.keypad() {
            self.enter_square(m.from().ok_or(Halt::Stopped)?, stop)?;
            self.enter_square(follow::target(position, m), stop)?;
            if let Some(role) = m.promotion() {
                self.press_promotion(role, stop)?;
            }
            self.ply += 1;
            Ok(())
        } else {
            pressure::play(self, position, m, stop)
        }
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.go_key(stop)
    }
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        if self.model.keypad() {
            let mut shown = keypad::answer(self, position, longest, stop)?;
            // The computer writes the move before its beeps have ended.
            // Wait until it accepts the next key.
            self.run(4., stop).ok()?;
            if shown.m.is_promotion() {
                self.press(0, 0x20, stop).ok()?;
                self.enter_square(shown.m.to(), stop).ok()?;
                let role = self.promotion_shown(stop).ok()?;
                self.go_key(stop).ok()?;
                shown.m = follow::move_from_to(position, shown.m.from()?, shown.m.to(), role)?;
            }
            self.ply += 1;
            Some(shown)
        } else {
            pressure::answer(self, position, longest, stop)
        }
    }
}

fn switched_on(fresh: &Machine, level: Square, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(6., stop)?;
    m.change_level(level, stop)?;
    Ok(m)
}

#[derive(Clone, Debug)]
pub struct Novag {
    model: Model,
    fresh: Machine,
    level: Square,
    follower: Follower<Machine>,
}

impl Novag {
    pub fn new(model: Model, set: &[u8], level: &str) -> Novag {
        let n = model.level(level).unwrap_or(Square::A1);
        Novag {
            model,
            fresh: Machine::new(model, set),
            level: n,
            follower: Follower::default(),
        }
    }

    /// The machine's move in `position` after the game `history`, or `None` if it cannot follow
    /// the game or was stopped.
    pub fn find(
        &mut self,
        position: &Chess,
        history: &[Chess],
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        self.find_within(position, history, crate::follow::LONGEST, stop)
    }

    /// [`Self::find`], the machine given up if it shows no move within `longest` seconds of its
    /// time.
    pub fn find_within(
        &mut self,
        position: &Chess,
        history: &[Chess],
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        let (fresh, level) = (&self.fresh, self.level);
        self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )
    }
}

impl Engine for Novag {
    fn name(&self) -> &str {
        self.model.name()
    }

    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(n) = self.model.level(value)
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
