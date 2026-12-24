//! The Soviet chess computers of Svetlana on the К1801ВМ1, a PDP-11 on a chip: the Elektronika
//! IM-01 (1986), the IM-01T (1991, its program improved, a level more) and the IM-05 (1993).
//! The hardware follows MAME's driver (`src/mame/ussr/im01.cpp`, BSD-3-Clause, copyright hap,
//! thanks to Radon17, RCgoff and Berger), which runs the CPU as a DEC T-11 ([`crate::cpu::t11`]):
//!
//! - the program starts at 0x2000 (the T-11's start mode 3); RAM from 0 (2 KB on the IM-01,
//!   4 KB on the others), the ROM at 0x2000 (16 KB; 24 KB on the IM-05);
//! - an interrupt on CP0, CP1 and CP3 (priority 6, vector 0100), 177 times a second (512 on
//!   the IM-05), dropped when acknowledged; a write to 0xFFE8 is a bus error, which the
//!   program expects;
//! - no board: a keypad of 24 keys on six lines (bits 8 to 11 of 0xE03E, the lines selected by
//!   bits 0 to 5 of 0xE030), and a 5-digit VFD, its digits selected by the same bits, their
//!   segments written to 0xE03C (in another order on the IM-05, whose keys come in reverse).
//!
//! A move is typed as Sandro Ronco's `mame-chessengine` interfaces type it (BSD-3-Clause):
//! its squares, file and rank, then the enter key; a castling is the king's move, an en
//! passant capture the pawn's; a promotion's piece is typed with the prefix key (the IM-05's
//! promotion key) held. The machine shows its own move on the display (`E2-E4`; a promotion
//! or an en passant capture shows the file it comes from, the square it goes to and the
//! piece). The IM-01 and IM-01T think with the interrupt masked: their levels' times follow
//! the CPU's speed (MAME's T-11 cycle counts, which MAME finds 1.1 times too fast); the IM-05
//! counts the interrupts.
//!
//! The ROMs are the user's own (`engines/retro/im01.zip`, `im01t.zip`, `im05.zip` on the
//! card), never in this repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Chess, File, Move, Rank, Role, Square};

use crate::cpu::t11::{Bus, Cpu};
pub use crate::follow::Halt;
use crate::r65c02::{Lamps, Leds};

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Im01,
    Im01t,
    Im05,
}

/// The CPU clock: 9.216 MHz halved.
pub const CLOCK: u64 = 4_608_000;

impl Model {
    pub const ALL: [Model; 3] = [Model::Im01, Model::Im01t, Model::Im05];

    /// The MAME set, the name on the card (`im01.zip` …).
    pub fn set(self) -> &'static str {
        match self {
            Model::Im01 => "im01",
            Model::Im01t => "im01t",
            Model::Im05 => "im05",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Im01 => "IM-01 1986",
            Model::Im01t => "IM-01T 1991",
            Model::Im05 => "IM-05 1993",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The address space's first 32 KB with the ROM at 0x2000, from the set's ROMs in order
    /// (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x8000]> {
        crate::r65c02::image(&[(0x2000, set)])
    }

    /// The end of RAM.
    fn ram_end(self) -> u16 {
        match self {
            Model::Im01 => 0x0800,
            _ => 0x1000,
        }
    }

    /// The end of ROM.
    fn rom_end(self) -> u16 {
        match self {
            Model::Im05 => 0x8000,
            _ => 0x6000,
        }
    }

    /// The periodic interrupt's rate (MAME's: measured on the IM-01, approximated on the
    /// IM-05).
    fn interrupts(self) -> u64 {
        match self {
            Model::Im05 => 512,
            _ => 177,
        }
    }

    fn im05(self) -> bool {
        self == Model::Im05
    }
}

/// The keys, by what they do in play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A file (1 to 8: a to h), a rank, a piece (1 pawn … 6 king), a level's digit; 9 and 0
    /// on the IM-05 only.
    Digit(u8),
    /// The IM-01's prefix key (Фиг), held for a piece; the IM-05's promotion key (Р).
    Prefix,
    /// Enters the player's move (↓ on the IM-01, СТА on the IM-05).
    Enter,
    /// The machine plays the side to move (ПХ on the IM-01; the IM-05's СТА).
    Move,
    /// The level key (≡ on the IM-01, held; Ур on the IM-05).
    Level,
    /// The IM-05's confirmation (↓).
    Confirm,
    /// A new game (НП: with the prefix held on the IM-01).
    NewGame,
}

impl Key {
    /// The key's line (0 to 5) and bit (0 to 3) as the program reads them.
    fn line_bit(self, im05: bool) -> (usize, u8) {
        if im05 {
            match self {
                Key::Digit(n @ 1..=4) => (0, n - 1),
                Key::Digit(n @ 5..=8) => (3, n - 5),
                Key::Digit(9) => (4, 1),
                Key::Digit(_) => (5, 1),
                Key::Prefix => (1, 0),
                Key::Enter | Key::Move => (2, 0),
                Key::Level => (5, 0),
                Key::Confirm => (2, 2),
                Key::NewGame => (5, 3),
            }
        } else {
            match self {
                Key::Digit(n @ 1..=4) => (0, 4 - n),
                Key::Digit(n) => (3, 8u8.saturating_sub(n) & 3),
                Key::Prefix => (4, 0),
                Key::Enter | Key::Confirm => (2, 3),
                Key::Move => (2, 1),
                Key::Level => (5, 3),
                Key::NewGame => (5, 0),
            }
        }
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    ram: [u8; 0x1000],
    ram_end: u16,
    rom: Arc<[u8; 0x8000]>,
    rom_end: u16,
    /// The key lines and digits selected (bits 0 to 5), the speaker (bit 7).
    mux: u16,
    /// The segments (bits 1 to 7, in the order of the board).
    digit: u16,
    im05: bool,
    /// The keys down on each line (bits 0 to 3, as the program reads them).
    keys: [u8; 6],
    bus_error: bool,
    digits: Lamps,
    now: u64,
}

impl Io {
    /// The keys of the selected lines, in bits 8 to 11.
    #[inline]
    fn input(&self) -> u16 {
        let mut data = 0;
        for line in 0..6 {
            if self.mux & (1 << line) != 0 {
                data |= self.keys[line];
            }
        }
        u16::from(data) << 8
    }

    /// The display after a write: the selected digits lit with the segments (bit 0 a … bit 6
    /// g), as MAME's PWM display has them.
    fn drive_digits(&mut self) {
        let d = self.digit as u8;
        let segments = if self.im05 {
            // MAME's bitswap<8>(data, 0,1,6,4,2,3,5,7).
            let bit = |b: u8| (d >> b) & 1;
            bit(0) << 7
                | bit(1) << 6
                | bit(6) << 5
                | bit(4) << 4
                | bit(2) << 3
                | bit(3) << 2
                | bit(5) << 1
                | bit(7)
        } else {
            d.reverse_bits()
        };
        self.digits
            .drive(self.now, self.mux & 0x1f, segments & 0x7f);
    }

    /// A write to the I/O page: `value` in the bits of `mask`.
    fn io_write(&mut self, address: u16, value: u16, mask: u16) {
        match address & !0x1801 {
            0xe030 => {
                self.mux = (self.mux & !mask) | (value & mask);
                self.drive_digits();
            }
            0xe03c => {
                self.digit = (self.digit & !mask) | (value & mask);
                self.drive_digits();
            }
            _ => {
                if address & !1 == 0xffe8 {
                    self.bus_error = true;
                }
            }
        }
    }
}

impl Bus for Io {
    #[inline]
    fn read_word(&mut self, address: u16) -> u16 {
        if address < self.ram_end {
            let a = usize::from(address) & 0xffe;
            return u16::from_le_bytes([self.ram[a], self.ram[a | 1]]);
        }
        if (0x2000..self.rom_end).contains(&address) {
            let a = usize::from(address) & 0x7ffe;
            return u16::from_le_bytes([self.rom[a], self.rom[a | 1]]);
        }
        match address & !0x1801 {
            0xe030 => self.mux,
            0xe03c => self.digit,
            0xe03e => self.input(),
            _ => 0,
        }
    }

    #[inline]
    fn write_word(&mut self, address: u16, value: u16) {
        if address < self.ram_end {
            let a = usize::from(address) & 0xffe;
            let [low, high] = value.to_le_bytes();
            self.ram[a] = low;
            self.ram[a | 1] = high;
        } else if address >= 0xe000 {
            self.io_write(address, value, 0xffff);
        }
    }

    #[inline]
    fn write_byte(&mut self, address: u16, value: u8) {
        if address < self.ram_end {
            self.ram[usize::from(address) & 0xfff] = value;
        } else if address >= 0xe000 {
            if address & 1 != 0 {
                self.io_write(address, u16::from(value) << 8, 0xff00);
            } else {
                self.io_write(address, u16::from(value), 0x00ff);
            }
        }
    }

    #[inline]
    fn take_bus_error(&mut self) -> bool {
        // A store only when there was one: this runs after every instruction.
        if self.bus_error {
            self.bus_error = false;
            true
        } else {
            false
        }
    }
}

/// The longest run of the CPU between two looks at `stop`, in cycles.
const SLICE: u32 = 1 << 15;
/// The longest stretch between two settings of the display's time, in cycles: the resolution
/// of the digits' duty.
const DISPLAY_SLICE: u32 = 256;

/// An IM-01, IM-01T or IM-05, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Cpu,
    io: Io,
    cycles: u64,
    /// When the next interrupt comes; the period in whole cycles and the rest over the rate.
    next_tick: u64,
    tick: u64,
    rest: u64,
    carry: u64,
    looked: u64,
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
    /// The machine switched on, from its set's ROMs (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let io = Io {
            ram: [0; 0x1000],
            ram_end: model.ram_end(),
            rom: model.image(set),
            rom_end: model.rom_end(),
            mux: 0,
            digit: 0,
            im05: model.im05(),
            keys: [0; 6],
            bus_error: false,
            digits: Lamps::default(),
            now: 0,
        };
        let rate = model.interrupts();
        Machine {
            model,
            cpu: Cpu::new(0x2000),
            io,
            cycles: 0,
            next_tick: CLOCK / rate,
            tick: CLOCK / rate,
            rest: CLOCK % rate,
            carry: 0,
            looked: 0,
        }
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cycles as f64 / CLOCK as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cycles + (seconds.max(0.0) * CLOCK as f64) as u64;
        let mut slices = 0u32;
        while self.cycles < end {
            if self.cycles >= self.next_tick {
                // CP0, CP1 and CP3: priority 6, vector 0100, dropped when acknowledged.
                self.cpu.hold_cp(0b1011);
                self.next_tick += self.tick;
                self.carry += self.rest;
                let rate = self.model.interrupts();
                if self.carry >= rate {
                    self.carry -= rate;
                    self.next_tick += 1;
                }
            }
            let budget = (end.min(self.next_tick) - self.cycles).min(u64::from(SLICE)) as u32;
            let mut done = 0u32;
            while done < budget {
                if self.cpu.waiting() && self.cpu.cp() == 0 {
                    done = budget;
                    break;
                }
                self.io.now = self.cycles + u64::from(done);
                let part = (budget - done).min(DISPLAY_SLICE);
                let mut run = 0u32;
                while run < part {
                    run += self.cpu.step(&mut self.io);
                }
                done += run;
            }
            self.cycles += u64::from(done);
            slices = slices.wrapping_add(1);
            if slices.is_multiple_of(16) && stop() {
                return Err(Halt::Stopped);
            }
        }
        Ok(())
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.hold(key, true);
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.hold(key, false);
        self.run(seconds / 3.0, stop)
    }

    /// Holds a key down, or lets it go.
    pub fn hold(&mut self, key: Key, down: bool) {
        let (line, bit) = key.line_bit(self.model.im05());
        if down {
            self.io.keys[line] |= 1 << bit;
        } else {
            self.io.keys[line] &= !(1 << bit);
        }
    }

    /// The digits' segments lit since the last look.
    fn leds(&mut self) -> Leds {
        let now = self.cycles;
        let since = std::mem::replace(&mut self.looked, now);
        self.io.digits.take(since, now)
    }

    /// The display since the last look: MAME's `digit0` to `digit4` (digit 4 the leftmost) as
    /// 7-segment patterns, a segment lit for a share of the look.
    pub fn display(&mut self) -> [u8; 5] {
        let leds = self.leds();
        std::array::from_fn(|digit| {
            (0..7).fold(0, |segments, s| {
                if leds.duty(digit, s) > LIT {
                    segments | 1 << s
                } else {
                    segments
                }
            })
        })
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};

/// A segment on for this share of a look is lit.
const LIT: f32 = 0.02;
/// How long a finger stays on a key (Ronco's interfaces).
const FINGER: f64 = 0.5;
/// How often the display is looked at while the machine thinks.
const LOOK: f64 = 0.25;
/// A move shown for this many looks is the machine's.
const STEADY: u32 = 3;
/// The files a to h and the ranks 1 to 8 on the display.
const FILES: [u8; 8] = [0x77, 0x7c, 0x39, 0x5e, 0x79, 0x71, 0x3d, 0x76];
const RANKS: [u8; 8] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f];

fn file_shown(segments: u8) -> Option<File> {
    FILES
        .iter()
        .position(|&d| d == segments)
        .map(|f| File::new(f as u32))
}

fn rank_shown(segments: u8) -> Option<Rank> {
    RANKS
        .iter()
        .position(|&d| d == segments)
        .map(|r| Rank::new(r as u32))
}

/// The move of the side to move in `position` the display shows (Ronco's interface): the
/// squares in digits 4, 3 (from) and 1, 0 (to); or, when digit 1 shows a rank, a promotion
/// (to the 1st or 8th: the file it comes from, the square it goes to, the piece's number in
/// digit 0) or an en passant capture (to the 3rd or 6th).
fn shown_move(position: &Chess, d: [u8; 5]) -> Option<Move> {
    let from_file = file_shown(d[4])?;
    if let Some(to_rank) = rank_shown(d[1]) {
        let to_file = file_shown(d[3])?;
        let from_rank = match to_rank {
            Rank::Eighth => Rank::Seventh,
            Rank::First => Rank::Second,
            Rank::Sixth => Rank::Fifth,
            Rank::Third => Rank::Fourth,
            _ => return None,
        };
        let promotion = match d[0] {
            0x6d => Some(Role::Queen),
            0x66 => Some(Role::Rook),
            0x4f => Some(Role::Bishop),
            0x5b => Some(Role::Knight),
            _ => None,
        };
        let from = Square::from_coords(from_file, from_rank);
        let to = Square::from_coords(to_file, to_rank);
        return move_from_to(position, from, to, promotion);
    }
    let from = Square::from_coords(from_file, rank_shown(d[3])?);
    let to = Square::from_coords(file_shown(d[1])?, rank_shown(d[0])?);
    move_from_to(position, from, to, None)
}

/// A level of the machine: its number (1 to 6 on the IM-01, 7 on the IM-01T; the IM-05's
/// digits, one or three).
fn level_digits(model: Model, level: &str) -> Option<Vec<u8>> {
    let level = level.trim();
    let digits: Vec<u8> = level
        .bytes()
        .map(|b| b.wrapping_sub(b'0'))
        .collect::<Vec<u8>>();
    if digits.is_empty() || digits.iter().any(|&d| d > 9) {
        return None;
    }
    match model {
        Model::Im01 if digits.len() == 1 && (1..=6).contains(&digits[0]) => Some(digits),
        Model::Im01t if digits.len() == 1 && (1..=7).contains(&digits[0]) => Some(digits),
        Model::Im05 if (digits.len() == 1 || digits.len() == 3) && digits[0] <= 7 => Some(digits),
        _ => None,
    }
}

/// The level the machine starts at (Ronco's interfaces).
fn first_level(model: Model) -> &'static str {
    match model {
        Model::Im01 => "1",
        _ => "2",
    }
}

impl Machine {
    /// Sets a level as Ronco's interfaces do: on the IM-01 and IM-01T, the level key held and
    /// the level's digit; on the IM-05, the level key, the digits (8 first for a one-digit
    /// level), the confirmation.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(digits) = level_digits(self.model, level) else {
            return Ok(());
        };
        if self.model.im05() {
            self.press(Key::Level, FINGER, stop)?;
            if digits.len() == 1 {
                self.press(Key::Digit(8), FINGER, stop)?;
            }
            for d in digits {
                self.press(Key::Digit(d), FINGER, stop)?;
            }
            self.press(Key::Confirm, FINGER, stop)?;
            self.run(0.5, stop)
        } else {
            self.hold(Key::Level, true);
            self.run(0.25, stop)?;
            self.press(Key::Digit(digits[0]), FINGER, stop)?;
            self.hold(Key::Level, false);
            self.run(0.25, stop)
        }
    }

    /// Types a square: its file, then its rank.
    fn type_square(&mut self, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Digit(u8::from(square.file()) + 1), FINGER, stop)?;
        self.press(Key::Digit(u8::from(square.rank()) + 1), FINGER, stop)
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }
}

impl Hands for Machine {
    /// The move's squares (a castling's king's, an en passant capture's pawn's), the
    /// promotion's piece with the prefix held, then enter.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(from) = m.from() else {
            return Ok(());
        };
        self.type_square(from, stop)?;
        self.type_square(crate::follow::target(position, m), stop)?;
        if let Some(role) = m.promotion() {
            let code = match role {
                Role::Rook => 4,
                Role::Bishop => 3,
                Role::Knight => 2,
                _ => 5,
            };
            self.hold(Key::Prefix, true);
            self.run(0.25, stop)?;
            self.press(Key::Digit(code), FINGER, stop)?;
            self.hold(Key::Prefix, false);
            self.run(0.25, stop)?;
        }
        self.press(Key::Enter, FINGER, stop)
    }

    /// The move key: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Move, FINGER, stop)?;
        self.run(0.5, stop)
    }

    /// The machine thinks until its display shows the same legal move for a few looks.
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let start = self.seconds();
        let mut steady = 0;
        let mut last = None;
        let mut since = start;
        self.display();
        while self.seconds() - start < longest {
            self.run(LOOK, stop).ok()?;
            let shown = shown_move(position, self.display());
            if shown.is_some() && shown == last {
                steady += 1;
            } else {
                steady = 0;
                since = self.seconds();
            }
            last = shown;
            if steady >= STEADY {
                return shown.map(|m| Shown { m, at: since });
            }
        }
        None
    }
}

/// The machine switched on, its game new (Ronco's interfaces: a new game, with the prefix held
/// on the IM-01 and IM-01T) and set to `level`.
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    if m.model.im05() {
        m.press(Key::NewGame, FINGER, stop)?;
        m.run(1.0, stop)?;
    } else {
        m.hold(Key::Prefix, true);
        m.run(0.25, stop)?;
        m.press(Key::NewGame, FINGER, stop)?;
        m.hold(Key::Prefix, false);
        m.run(1.25, stop)?;
    }
    if level != first_level(m.model) {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// An IM-01, IM-01T or IM-05 playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Im01 {
    model: Model,
    fresh: Machine,
    level: String,
    follower: Follower<Machine>,
}

impl Im01 {
    /// The machine from its set's ROMs (`rom::load_set`), at `level` (see
    /// [`Engine::set_option`]; the machine's own first level if `level` is not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> Im01 {
        let level = if level_digits(model, level).is_some() {
            level.trim().to_string()
        } else {
            first_level(model).to_string()
        };
        Im01 {
            model,
            fresh: Machine::new(model, set),
            level,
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
        let (fresh, level) = (&self.fresh, self.level.as_str());
        self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )
    }
}

impl Engine for Im01 {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: the IM-01's 1 to 6, the IM-01T's 1 to 7, the IM-05's 0 to 7 (or three digits).
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") || level_digits(self.model, value).is_none() {
            return;
        }
        let level = value.trim().to_string();
        if level != self.level {
            self.level = level;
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

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::CastlingMode;
    use shakmaty::fen::Fen;
    use shakmaty::uci::UciMove;

    fn position(fen: &str) -> Chess {
        fen.parse::<Fen>()
            .expect("fen")
            .into_position(CastlingMode::Standard)
            .expect("legal")
    }

    fn shown(fen: &str, digits: [u8; 5]) -> Option<String> {
        shown_move(&position(fen), digits).map(|m| UciMove::from_standard(m).to_string())
    }

    #[test]
    fn moves_on_the_display() {
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        // E2-E4: digits 4 to 0.
        assert_eq!(
            shown(start, [0x66, 0x79, 0x08, 0x5b, 0x79]),
            Some("e2e4".into())
        );
        // Not a legal move: none.
        assert_eq!(shown(start, [0x6d, 0x79, 0x08, 0x5b, 0x79]), None);
        // A castling is the king's move.
        let castle = "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1";
        assert_eq!(
            shown(castle, [0x06, 0x3d, 0x08, 0x06, 0x79]),
            Some("e1g1".into())
        );
        // A promotion: from the b-file to a8, a rook (4) in digit 0.
        let promotion = "r3k3/1P6/8/8/8/8/8/4K3 w - - 0 1";
        assert_eq!(
            shown(promotion, [0x66, 0x7f, 0x08, 0x77, 0x7c]),
            Some("b7a8r".into())
        );
        // A piece digit the display does not show: a queen.
        assert_eq!(
            shown(promotion, [0x00, 0x7f, 0x08, 0x77, 0x7c]),
            Some("b7a8q".into())
        );
        // En passant: from the e-file to d6.
        let en_passant = "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1";
        assert_eq!(
            shown(en_passant, [0x00, 0x7d, 0x08, 0x5e, 0x79]),
            Some("e5d6".into())
        );
    }

    #[test]
    fn levels_by_model() {
        assert_eq!(level_digits(Model::Im01, "6"), Some(vec![6]));
        assert_eq!(level_digits(Model::Im01, "7"), None);
        assert_eq!(level_digits(Model::Im01t, " 7 "), Some(vec![7]));
        assert_eq!(level_digits(Model::Im05, "0"), Some(vec![0]));
        assert_eq!(level_digits(Model::Im05, "712"), Some(vec![7, 1, 2]));
        assert_eq!(level_digits(Model::Im05, "12"), None);
        assert_eq!(level_digits(Model::Im05, "x"), None);
    }
}
