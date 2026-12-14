//! Hegener + Glaser's Mephisto Roma II (1989), a cost-reduced Roma 68000 module, and Montreal
//! 68000 (1993), a stand-alone machine on the same hardware: both play Richard Lang's Roma
//! program of 1987. The hardware follows MAME's driver (`src/mame/hegenerglaser/roma2.cpp`,
//! `mboard.cpp`, `mdisplay1.cpp`; BSD-3-Clause, copyright hap, Sandro Ronco):
//!
//! - a 68000 at 9.8304 MHz (Roma II) or 12.288 MHz (Montreal), the program's two 32 KB ROMs
//!   interleaved (even and odd bytes) at 0, 16 KB of RAM at `$800000`;
//! - an interrupt at level 5, 120 times a second (150 on the Montreal), held until
//!   acknowledged;
//! - the modular sensor board of the 6502 machines ([`crate::mephisto`]): ranks selected with a
//!   low bit, a low bit per occupied square, the LEDs through the same selection;
//! - a 74HC259 latch whose first four outputs select a row of four keys (a low bit) and whose
//!   fifth drives the common of the 4-digit LCD module, fed through a 32-bit shift register.
//!
//! The ROMs come from MAME's sets (`engines/retro/roma2.zip`…), never from this repository.

use std::sync::Arc;
use std::time::Duration;

use m68k::m68000::Cpu;
use m68k::{Bus, BusFault, FunctionCode, IackResponse, Size};
use shakmaty::{Bitboard, File, Rank, Square};

pub use crate::follow::Halt;
use crate::mephisto::{Key, segment_char};
use crate::run68k::{Board68k, Leds, Timebase, load, ranks_of, store};

/// The machines of this family, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Roma2,
    Montreal,
}

impl Model {
    pub const ALL: [Model; 2] = [Model::Roma2, Model::Montreal];

    /// The MAME set, the name on the card (`roma2.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Roma2 => "roma2",
            Model::Montreal => "montreal",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Roma2 => "Roma II 1989",
            Model::Montreal => "Montreal 1993",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The CPU clock.
    pub fn clock(self) -> u64 {
        match self {
            Model::Roma2 => 9_830_400,
            Model::Montreal => 12_288_000,
        }
    }

    /// The 64 KB the CPU reads, from the set's two ROMs in order (`rom::load_set`): the even
    /// bytes', then the odd bytes'.
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        let (even, odd) = set.split_at(set.len() / 2);
        crate::mephisto68k::interleave(even, odd)
    }
}

/// The keys: (row, bit), the row chosen by a low bit of the latch.
fn row_bit(key: Key) -> (usize, u8) {
    match key {
        Key::Info => (0, 0x01),
        Key::Pos => (0, 0x02),
        Key::Lev => (0, 0x04),
        Key::Mem => (0, 0x08),
        Key::Cl => (1, 0x01),
        Key::Ent => (1, 0x02),
        Key::A1 => (1, 0x04),
        Key::B2 => (1, 0x08),
        Key::C3 => (2, 0x01),
        Key::D4 => (2, 0x02),
        Key::E5 => (2, 0x04),
        Key::F6 => (2, 0x08),
        Key::G7 => (3, 0x01),
        Key::H8 => (3, 0x02),
        Key::Black => (3, 0x04),
        Key::White => (3, 0x08),
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    /// The program's two ROMs, interleaved.
    rom: Arc<[u8]>,
    ram: Box<[u8; 0x4000]>,
    /// The 74HC259 latch: key rows (bits 0 to 3, a low bit selects), the LCD's common (bit 4).
    latch: u8,
    /// The board's rank selection (a low bit selects).
    mux: u8,
    /// The board LEDs' byte.
    leds: u8,
    /// The LCD's shift register.
    lcd: u32,
    /// The occupied squares, as the sensors see them.
    occupied: Bitboard,
    /// Keys held down, by row.
    keys: [u8; 4],
    /// Board LEDs seen at the looks.
    lit: Leds,
    /// The interrupt, until acknowledged.
    irq: bool,
}

impl Io {
    /// The board's sensors for the selected ranks: a low bit per occupied square.
    fn sensors(&self) -> u8 {
        let selected = self.occupied.0 & ranks_of(self.mux);
        let mut data = 0xff;
        for rank in 0..8 {
            data &= !((selected >> (8 * rank)) as u8);
        }
        data
    }

    /// The keys of the selected rows, a high bit each.
    fn keys(&self) -> u8 {
        let mut data = 0;
        for (row, keys) in self.keys.iter().enumerate() {
            if self.latch & (1 << row) == 0 {
                data |= keys;
            }
        }
        data
    }

    fn read_io(&self, a: u32) -> u8 {
        match a {
            0xd0_0000 => self.sensors(),
            0xd0_0001 => self.keys(),
            _ => 0,
        }
    }

    fn write_io(&mut self, a: u32, data: u8) {
        match a {
            0x90_0000..=0x90_000f if a & 1 == 0 => {
                let bit = 1 << ((a >> 1) & 7);
                if data & 1 != 0 {
                    self.latch |= bit;
                } else {
                    self.latch &= !bit;
                }
            }
            0xb0_0000 => self.leds = data,
            0xc0_0000 => self.mux = data,
            0xe0_0000 => self.lcd = (self.lcd >> 8) | (u32::from(data) << 24),
            _ => {}
        }
    }
}

impl Bus for Io {
    #[inline]
    fn read(&mut self, address: u32, size: Size, _fc: FunctionCode) -> Result<u32, BusFault> {
        let a = address & 0xff_ffff;
        if let Some(v) = load(&self.rom, a as usize, size) {
            return Ok(v);
        }
        if let Some(v) = load(&self.ram[..], a.wrapping_sub(0x80_0000) as usize, size) {
            return Ok(v);
        }
        Ok(match size {
            Size::Byte => u32::from(self.read_io(a)),
            _ => u32::from(self.read_io(a)) << 8 | u32::from(self.read_io(a + 1)),
        })
    }

    #[inline]
    fn write(
        &mut self,
        address: u32,
        size: Size,
        value: u32,
        _fc: FunctionCode,
    ) -> Result<(), BusFault> {
        let a = address & 0xff_ffff;
        if store(
            &mut self.ram[..],
            a.wrapping_sub(0x80_0000) as usize,
            size,
            value,
        ) {
            return Ok(());
        }
        match size {
            Size::Byte => self.write_io(a, value as u8),
            _ => {
                self.write_io(a, (value >> 8) as u8);
                self.write_io(a + 1, value as u8);
            }
        }
        Ok(())
    }

    /// The interrupt is acknowledged: the line drops (MAME's `irq5_line_hold`).
    fn iack(&mut self, _level: u8) -> IackResponse {
        self.irq = false;
        IackResponse::Autovector
    }
}

impl Board68k for Io {
    fn irq(&self) -> bool {
        self.irq
    }

    fn raise_irq(&mut self) {
        self.irq = true;
    }

    /// The board LEDs lit now: a selected rank and a set bit of the LED byte for the file.
    fn sample(&mut self) {
        let lit = if self.leds == 0 {
            0
        } else {
            (u64::from(self.leds) * 0x0101_0101_0101_0101) & ranks_of(self.mux)
        };
        self.lit.sample(lit);
    }
}

/// A Roma II or Montreal, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Cpu,
    io: Io,
    time: Timebase,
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
    /// The machine switched on, its pieces in the starting position (`rom`: the 64 KB the CPU
    /// reads, [`Model::image`]).
    pub fn new(model: Model, rom: &[u8]) -> Machine {
        let mut io = Io {
            rom: Arc::from(rom),
            ram: Box::new([0; 0x4000]),
            latch: 0,
            mux: 0xff,
            leds: 0,
            lcd: 0,
            occupied: Bitboard::from_rank(Rank::First)
                | Bitboard::from_rank(Rank::Second)
                | Bitboard::from_rank(Rank::Seventh)
                | Bitboard::from_rank(Rank::Eighth),
            keys: [0; 4],
            lit: Leds::default(),
            irq: false,
        };
        let mut cpu = Cpu::new();
        cpu.reset(&mut io);
        Machine {
            model,
            cpu,
            io,
            // 0x14000 cycles between two interrupts.
            time: Timebase::new(model.clock(), model.clock() / 0x1_4000, 5),
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.time.seconds()
    }

    /// The CPU's instructions since the machine was switched on.
    pub fn instructions(&self) -> u64 {
        self.time.instructions()
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.time.run(&mut self.cpu, &mut self.io, seconds, stop)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (row, bit) = row_bit(key);
        self.io.keys[row] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io.keys[row] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Lifts the piece on `square` (or puts one there), then waits `seconds`.
    pub fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.io.occupied.set(square, occupied);
        self.run(seconds, stop)
    }

    /// The board LEDs seen lit since the last call.
    pub fn take_lit(&mut self) -> Bitboard {
        self.io.lit.take()
    }

    /// The LCD's four digits, left to right, as 7-segment patterns.
    pub fn display(&self) -> [u8; 4] {
        let data = if self.io.latch & 0x10 != 0 {
            !self.io.lcd
        } else {
            self.io.lcd
        };
        [3, 2, 1, 0].map(|i| (data >> (i * 8)) as u8)
    }

    /// The display as text: 7-segment patterns read as letters and digits, `?` otherwise.
    pub fn display_text(&self) -> String {
        self.display()
            .iter()
            .map(|&d| segment_char(d & 0x7f))
            .collect()
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};
use crate::sensors::{self, FINGER, SensorBoard};

/// How long a finger stays on a key when typing a level.
const TYPING: f64 = 0.5;

/// The Montreal's kinds of levels as typed (`nor4`, `bli2`, `tou0`…), and the letter its
/// display shows for each, third from the left.
const MONTREAL_KINDS: [(&str, u8); 6] = [
    ("nor", 0x50),
    ("tou", 0x1c),
    ("bli", 0x30),
    ("beg", 0x3d),
    ("mat", 0x78),
    ("inf", 0x71),
];

impl Model {
    /// The level the machine starts at.
    fn first_level(self) -> &'static str {
        match self {
            Model::Roma2 => "02",
            Model::Montreal => "nor4",
        }
    }
}

/// A level as typed: Roma II's digits with spaces, colons and slashes (`03`, `50 00:00:30`),
/// the Montreal's kind and digits (`nor4`, `bli2`).
fn valid_level(model: Model, level: &str) -> bool {
    let typed = |c: char| c.is_ascii_digit() || matches!(c, ' ' | ':' | '/');
    match model {
        Model::Roma2 => !level.is_empty() && level.chars().all(typed),
        Model::Montreal => {
            level.len() >= 3
                && level.is_char_boundary(3)
                && MONTREAL_KINDS.iter().any(|(k, _)| level[..3] == **k)
                && level[3..].chars().all(typed)
        }
    }
}

impl Machine {
    /// Types the characters of a level after its kind as Sandro Ronco's interfaces do
    /// (BSD-3-Clause): its digits, ENT for a space, a colon or a slash, ENT once more where the
    /// display then asks for it (`n`, or `C` on the Montreal).
    fn type_digits(&mut self, digits: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        for c in digits.chars() {
            match c {
                ' ' | ':' | '/' => {
                    self.press(Key::Ent, TYPING, stop)?;
                    let again = match self.model {
                        Model::Roma2 => c == ' ' && self.display()[3] & 0x7f == 0x54,
                        Model::Montreal => self.display()[1] & 0x7f == 0x39,
                    };
                    if again {
                        self.press(Key::Ent, TYPING, stop)?;
                    }
                }
                _ => {
                    if let Some(d) = c.to_digit(10) {
                        self.press(Key::digit(d as u8), TYPING, stop)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Sets a level as Ronco's interfaces do: on the Roma II, LEV and the level typed; on the
    /// Montreal, LEV, ENT, LEV until the display shows the level's kind, its digits typed; ENT.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Lev, TYPING, stop)?;
        match self.model {
            Model::Roma2 => self.type_digits(level, stop)?,
            Model::Montreal => {
                let letter = MONTREAL_KINDS
                    .iter()
                    .find(|(k, _)| level.get(..3) == Some(*k))
                    .map_or(0, |&(_, letter)| letter);
                self.press(Key::Ent, TYPING, stop)?;
                for _ in 0..8 {
                    if self.display()[2] & 0x7f == letter {
                        break;
                    }
                    self.press(Key::Lev, TYPING, stop)?;
                }
                self.type_digits(level.get(3..).unwrap_or(""), stop)?;
            }
        }
        self.press(Key::Ent, TYPING, stop)
    }
}

impl SensorBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::press(self, key, seconds, stop)
    }

    fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::set_square(self, square, occupied, seconds, stop)
    }

    fn display_text(&self) -> String {
        Machine::display_text(self)
    }

    fn display(&self) -> [u8; 4] {
        Machine::display(self)
    }

    /// INFO, 1, then 0 to the next page, CL to close (Ronco's interfaces).
    fn promotion_pages(&self) -> Option<(&'static [Key], Key, Key)> {
        Some((&[Key::Info, Key::A1], Key::White, Key::Cl))
    }

    fn promotion_key(&self, role: Role) -> Key {
        match role {
            Role::Rook => Key::E5,
            Role::Bishop => Key::D4,
            Role::Knight => Key::C3,
            _ => Key::F6,
        }
    }

    /// The move on the display (`C2C4`), as Ronco's interfaces read it.
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let text: Vec<char> = self.display_text().to_ascii_lowercase().chars().collect();
        let square = |f: char, r: char| {
            Some(Square::from_coords(
                File::from_char(f)?,
                Rank::from_char(r)?,
            ))
        };
        let [f1, r1, f2, r2] = text[..] else {
            return None;
        };
        let (from, to) = (square(f1, r1)?, square(f2, r2)?);
        if !position.us().contains(from) {
            return None;
        }
        move_from_to(position, from, to, None)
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
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        sensors::play(self, position, m, stop)
    }

    /// ENT.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Ent, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        sensors::answer(self, position, longest, stop)
    }
}

/// The machine switched on and set to `level`, at the starting position.
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    if level != m.model.first_level() {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A Roma II or Montreal playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Roma2 {
    model: Model,
    fresh: Machine,
    /// As typed: `03`, `50 00:00:30`, `nor4`.
    level: String,
    follower: Follower<Machine>,
}

impl Roma2 {
    /// The machine from its MAME set's ROMs in order (`rom::load_set`, made into the CPU's 64 KB
    /// by [`Model::image`]), at `level` as typed (`03`, `50 00:00:30`; the Montreal's `nor4`).
    pub fn new(model: Model, set: &[u8], level: &str) -> Roma2 {
        Roma2 {
            model,
            fresh: Machine::new(model, &model.image(set)),
            // None given: the level the machine starts at.
            level: match level.trim() {
                "" => model.first_level().to_string(),
                level => level.to_string(),
            },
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

impl Engine for Roma2 {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: as typed, digits with spaces, colons and slashes (`03`, `50 00:00:30`); on the
    /// Montreal after the level's kind (`nor4`, `bli2`, `tou0`).
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        let value = value.trim();
        if name.eq_ignore_ascii_case("level")
            && valid_level(self.model, value)
            && value != self.level
        {
            self.level = value.to_string();
            self.follower.clear();
        }
    }

    fn new_game(&mut self) {
        self.follower.clear();
    }

    fn idle(&mut self) -> Option<Duration> {
        self.follower.idle()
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
