//! SciSys's President Chess (1982) and Sensor Chess (1981), Julio Kaplan and Craig Barnes's
//! programs (Heuristic Software). The hardware follows MAME's drivers
//! (`src/mame/saitek/prschess.cpp`, `schess.cpp`; BSD-3-Clause, copyright hap, thanks to Berger,
//! bataais):
//!
//! - a 6502 at 2 MHz; President Chess: 2 KB of RAM, the program's 16 KB at `$C000`, an NMI
//!   about 100 times a second; Sensor Chess: 1 KB of RAM (256 bytes on the first boards), its
//!   4 KB at `$F000` and optional cartridge at `$8000`, no interrupt (it counts time in loops);
//! - a board of magnets (President Chess) or of buttons (Sensor Chess, a pressed square reads
//!   pressed for half a second: the program looks at it twice a second), whose files are
//!   selected by a mux, the keys on the mux's next lines;
//! - an LED on each square, multiplexed with the mux; on the President Chess a ninth line of
//!   status LEDs, on the Sensor Chess two rows of the keys' LEDs driven directly; they show a
//!   promotion's piece. The level is shown on the h file's LEDs.
//!
//! Played as Sandro Ronco's `mame-chessengine` interfaces play them (BSD-3-Clause): Level until
//! the level's LED is lit, Move to start as White.
//!
//! The ROMs are the user's own (`engines/retro/prschess.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory, Pins};
use shakmaty::{Bitboard, File, Rank, Square};

use crate::board::{Buttons, Click, Magnets};
pub use crate::follow::Halt;
use crate::leds::{Duty, Matrix};
use crate::m6502::{self, Chip, Core, Every, Hardware};

/// The CPU clock, of both: 2 MHz.
pub const CLOCK: u64 = 2_000_000;

/// The machines, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    PresidentChess,
    Strong,
    Classical,
    HyperModern,
    SensorChess,
}

impl Model {
    pub const ALL: [Model; 5] = [
        Model::Strong,
        Model::Classical,
        Model::HyperModern,
        Model::PresidentChess,
        Model::SensorChess,
    ];

    /// The MAME set, the name on the card (`prschess.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::PresidentChess => "prschess",
            Model::Strong => "strong",
            Model::Classical => "csss",
            Model::HyperModern => "hmss",
            Model::SensorChess => "schess",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::PresidentChess => "President Chess 1982",
            Model::Strong => "Strong Play 1981",
            Model::Classical => "Classical Super Strong 1982",
            Model::HyperModern => "Hyper Modern Super Strong 1982",
            Model::SensorChess => "Sensor Chess 1981",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    fn president(self) -> bool {
        self == Model::PresidentChess
    }

    fn cartridge(self) -> bool {
        matches!(self, Model::Strong | Model::Classical | Model::HyperModern)
    }

    /// Sensor Chess with a cartridge runs a longer power-on sequence.
    pub fn waking(self) -> f64 {
        if self.cartridge() { 10.0 } else { 3.0 }
    }

    /// The 64 KB its addresses read, from its set's ROMs in order (`rom::load_set`): the
    /// program at the top of memory.
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        let mut image = vec![0xff; 0x10000];
        let start = if self.president() { 0xc000 } else { 0xf000 };
        let n = set.len().min(0x10000 - start);
        image[start..start + n].copy_from_slice(&set[..n]);
        // The Sensor Chess set starts with the built-in program, then the optional
        // cartridge. Strong Play fills only the first 2 KB of the slot.
        if self.cartridge() && set.len() > n {
            let size = (set.len() - n).min(0x1000);
            image[0x8000..0x8000 + size].copy_from_slice(&set[n..n + size]);
        }
        image
    }
}

/// The keys, as MAME's `IN.0` to `IN.2` ports: (port, bit), as each machine has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Interrupt,
    Move,
    TakeBack,
    Hint,
    Legal,
    Level,
    Reset,
    PlayerComputer,
    PlayerPlayer,
    ChangeSides,
    ClearBoard,
    /// Verify, Set Up.
    Verify,
    White,
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

impl Key {
    fn port_bit(self, model: Model) -> (usize, u8) {
        if model.president() {
            match self {
                Key::Interrupt => (0, 0x04),
                Key::Move => (0, 0x08),
                Key::TakeBack => (0, 0x10),
                Key::Hint => (0, 0x20),
                Key::Legal => (0, 0x40),
                Key::Level => (0, 0x80),
                Key::Reset => (1, 0x02),
                Key::PlayerComputer => (1, 0x04),
                Key::PlayerPlayer => (1, 0x08),
                Key::ChangeSides => (1, 0x10),
                Key::ClearBoard => (1, 0x20),
                Key::Verify => (1, 0x40),
                Key::White => (1, 0x80),
                Key::Pawn => (2, 0x04),
                Key::Knight => (2, 0x08),
                Key::Bishop => (2, 0x10),
                Key::Rook => (2, 0x20),
                Key::Queen => (2, 0x40),
                Key::King => (2, 0x80),
            }
        } else {
            match self {
                Key::PlayerComputer => (0, 0x04),
                Key::TakeBack => (0, 0x08),
                Key::Level => (0, 0x10),
                Key::White => (0, 0x20),
                Key::Knight => (0, 0x40),
                Key::King => (0, 0x80),
                Key::Reset => (1, 0x02),
                Key::ChangeSides => (1, 0x04),
                Key::Hint => (1, 0x08),
                Key::ClearBoard => (1, 0x10),
                Key::Legal => (1, 0x20),
                Key::Rook => (1, 0x40),
                Key::Queen => (1, 0x80),
                Key::PlayerPlayer => (2, 0x04),
                Key::Interrupt => (2, 0x08),
                Key::Move => (2, 0x10),
                Key::Verify => (2, 0x20),
                Key::Pawn => (2, 0x40),
                Key::Bishop => (2, 0x80),
            }
        }
    }
}

/// The LEDs: nine mux lines of 16 columns (the President Chess's status line is the ninth).
const LEDS: usize = 16 * 16;

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    president: bool,
    mux: u8,
    /// The President Chess's two LED latches.
    led_data: [u8; 2],
    /// The Sensor Chess's board LED latch.
    led_byte: u8,
    /// The Sensor Chess's keys' LEDs, driven directly.
    panel: [u8; 2],
    keys: [u8; 3],
    buttons: Buttons,
    magnets: Magnets,
    tick: Every,
    now: u64,
    leds: Matrix<LEDS>,
}

impl Io {
    fn update_leds(&mut self) {
        let data = if self.president {
            // A bit a rank: the second latch's low six bits, then the first's top two.
            let (a, b) = (u32::from(self.led_data[0]), u32::from(self.led_data[1]));
            (b & 0x3f) | (a & 0xc0) | (a & 0x3f) << 8 | (b & 0xc0) << 8
        } else {
            u32::from(schess_leds(self.led_byte))
        };
        self.leds.set(self.now, 1 << self.mux, data);
    }

    fn input(&self) -> u8 {
        let data = match self.mux {
            file @ 0..8 => {
                if self.president {
                    self.magnets.file(file)
                } else {
                    self.buttons.file(file)
                }
            }
            8..=10 if self.president => self.keys[usize::from(self.mux - 8)],
            8 | 9 => self.keys[usize::from(self.mux & 1)],
            _ if self.president => 0,
            _ => self.keys[2],
        };
        if self.president {
            data
        } else {
            schess_leds(data)
        }
    }
}

/// The Sensor Chess's bit order on its LED latch and its inputs: bits 4 to 7 reversed.
#[inline]
fn schess_leds(d: u8) -> u8 {
    (d & 0x0f) | (d >> 3 & 0x10) | (d >> 1 & 0x20) | (d << 1 & 0x40) | (d << 3 & 0x80)
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.now = mem.pins.now();
        if self.president {
            match address {
                0x0000..=0x07ff => mem.ram[usize::from(address & 0x7ff)],
                0xc000..=0xffff => mem.rom[usize::from(address)],
                0x4300 => self.input(),
                _ => 0,
            }
        } else {
            match address {
                0x0000..=0x03ff => mem.ram[usize::from(address & 0x3ff)],
                0xf000..=0xffff => mem.rom[usize::from(address)],
                0x6000 => self.input(),
                0x8000..=0x8fff => mem.rom[usize::from(address)],
                _ => 0,
            }
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.now = mem.pins.now();
        if self.president {
            match address {
                0x0000..=0x07ff => mem.ram[usize::from(address & 0x7ff)] = value,
                0x4000 | 0x4100 => {
                    self.led_data[usize::from(address >> 8 & 1)] = !value;
                    self.update_leds();
                }
                0x4200 => {
                    self.mux = value & 0x0f;
                    self.update_leds();
                }
                _ => {}
            }
        } else {
            match address {
                0x0000..=0x03ff => mem.ram[usize::from(address & 0x3ff)] = value,
                0x4000 => {
                    self.led_byte = !value;
                    self.update_leds();
                }
                0x4800 => {
                    self.mux = value & 0x0f;
                    self.update_leds();
                }
                0x5000 | 0x5800 => self.panel[usize::from(address >> 11 & 1)] = !value,
                _ => {}
            }
        }
    }
}

impl Hardware for Io {
    fn next_event(&self) -> u64 {
        let tick = if self.president {
            self.tick.at()
        } else {
            u64::MAX
        };
        tick.min(self.buttons.next_event())
    }

    fn advance(&mut self, pins: &mut Pins, now: u64) {
        self.now = now;
        if self.president && self.tick.due(now) {
            pins.set_nmi(true);
        }
        self.buttons.advance(now);
    }
}

/// An LED lit for this share of a look is on: up to eleven mux lines share the time.
const LIT: f32 = 0.02;

/// What the LEDs showed over a look.
#[derive(Clone, Debug, PartialEq)]
pub struct Leds {
    president: bool,
    duty: Duty<LEDS>,
    panel: [u8; 2],
}

impl Leds {
    /// The squares lit.
    pub fn squares(&self) -> Bitboard {
        let mut lit = Bitboard::EMPTY;
        for file in 0..8u32 {
            for rank in 0..8u32 {
                if self.duty.lit(file, rank, LIT) {
                    lit.add(Square::from_coords(File::new(file), Rank::new(rank)));
                }
            }
        }
        lit
    }

    /// The level shown on the h file's LEDs: the lowest rank lit, 1 to 8.
    pub fn level(&self) -> Option<u8> {
        (0..8u32)
            .find(|&rank| self.duty.lit(7, rank, LIT))
            .map(|rank| rank as u8 + 1)
    }

    /// The promotion's piece shown: on the President Chess's status line (queen 6, rook 2,
    /// bishop 4, knight 3), on the Sensor Chess's keys' LEDs (queen 4, rook 3, bishop 1, knight
    /// 2).
    pub fn promotion(&self) -> Option<Role> {
        let pieces = if self.president {
            [
                (6, Role::Queen),
                (2, Role::Rook),
                (4, Role::Bishop),
                (3, Role::Knight),
            ]
        } else {
            [
                (4, Role::Queen),
                (3, Role::Rook),
                (1, Role::Bishop),
                (2, Role::Knight),
            ]
        };
        pieces
            .into_iter()
            .find(|&(col, _)| {
                if self.president {
                    self.duty.lit(8, col, LIT)
                } else {
                    self.panel[0] >> col & 1 != 0
                }
            })
            .map(|(_, role)| role)
    }
}

/// A President Chess or Sensor Chess, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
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
    /// The machine switched on, its pieces in the starting position, from its set's ROMs in
    /// order (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let image: Box<[u8; 0x10000]> = model
            .image(set)
            .into_boxed_slice()
            .try_into()
            .unwrap_or_else(|_| Box::new([0xff; 0x10000]));
        let mut mem = Memory::new(Arc::<[u8; 0x10000]>::from(image), 0x800);
        if model.president() {
            mem.map.ram(0x0000, 0x07ff, usize::from);
            mem.map.rom(0xc000, 0xffff, usize::from);
        } else {
            mem.map.ram(0x0000, 0x03ff, usize::from);
            mem.map.rom(0x8000, 0x8fff, usize::from);
            mem.map.rom(0xf000, 0xffff, usize::from);
        }
        // The NMI a pulse: the tick's.
        mem.pins.nmi_pulse = true;
        let io = Io {
            president: model.president(),
            mux: 0,
            led_data: [0; 2],
            led_byte: 0,
            panel: [0; 2],
            keys: [0; 3],
            buttons: Buttons::default(),
            magnets: Magnets::start(),
            tick: Every::new(CLOCK, 100.0),
            now: 0,
            leds: Matrix::new(16),
        };
        Machine {
            model,
            core: Core::new(Chip::Nmos, mem, io),
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.core.cycles() as f64 / CLOCK as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        m6502::run(&mut self.core, (seconds * CLOCK as f64) as u64, stop)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (port, bit) = key.port_bit(self.model);
        self.core.io_mut().keys[port] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.io_mut().keys[port] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Presses the square `square`, then waits for the rest of `seconds`: a button pressed, or
    /// on the President Chess's magnets a piece lifted into the hand or put down from it.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let io = self.core.io_mut();
        if !io.president {
            let now = io.now;
            // MAME's delay: 1,115,000 cycles, for the program's slow look at its board.
            io.buttons.press(square, now, 1_115_000);
            return self.run(seconds, stop);
        }
        if io.magnets.click(square) == Click::Take {
            self.run(0.15, stop)?;
            self.core.io_mut().magnets.set(square, true);
            return self.run((seconds - 0.15).max(0.0), stop);
        }
        self.run(seconds, stop)
    }

    /// The LEDs since the last look.
    pub fn leds(&mut self) -> Leds {
        let now = self.core.cycles();
        let io = self.core.io_mut();
        Leds {
            president: io.president,
            duty: io.leds.look(now),
            panel: io.panel,
        }
    }

    /// The level the h file's LEDs show over a look.
    pub fn shown_level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<u8>, Halt> {
        self.leds();
        self.run(LOOK * 2.0, stop)?;
        Ok(self.leds().level())
    }

    /// Level until the level's LED is lit (Ronco's interfaces).
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        let finger = if self.model.president() { 0.5 } else { 1.0 };
        for _ in 0..10 {
            if self.shown_level(stop)? == Some(level) {
                return Ok(true);
            }
            self.press(Key::Level, finger, stop)?;
        }
        Ok(false)
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, FINGER, LOOK, PAUSE, PressureBoard};

impl PressureBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::press_square(self, square, seconds, stop)
    }

    /// The President Chess takes the piece's key; the Sensor Chess always takes a queen.
    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if !self.model.president() {
            return Ok(());
        }
        let key = match role {
            Role::Rook => Key::Rook,
            Role::Bishop => Key::Bishop,
            Role::Knight => Key::Knight,
            _ => Key::Queen,
        };
        self.press(key, FINGER, stop)
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let (lit, promotion) = self.look_squares();
        (lit.single_square(), promotion)
    }

    fn look_squares(&mut self) -> (Bitboard, Option<Role>) {
        let leds = self.leds();
        (leds.squares(), leds.promotion())
    }

    /// The Sensor Chess moves a castling's rook by itself.
    fn follows_castling_rook(&self) -> bool {
        self.model.president()
    }
}

impl Machine {
    /// A pawn taken en passant, lifted from the President Chess's board, is put aside: the
    /// hand empty.
    fn taken_en_passant(&mut self, m: Move) {
        if let Move::EnPassant { .. } = m {
            self.core.io_mut().magnets.drop_hand();
        }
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
    /// A move pressed (or lifted and put); a promotion's piece told after it, then the piece
    /// changed on the President Chess's board: lifted and put back.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // Sensor Chess promotes to a queen. Its piece keys select a piece
        // for verification, leaving the queen on the board.
        if self.model.cartridge() && m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Stopped);
        }
        pressure::play(self, position, m, stop)?;
        self.taken_en_passant(m);
        if m.is_promotion() && self.model.president() {
            self.run(PAUSE, stop)?;
            Machine::press_square(self, m.to(), FINGER, stop)?;
            Machine::press_square(self, m.to(), FINGER, stop)?;
        }
        Ok(())
    }

    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Move, FINGER, stop)
    }

    /// The machine's move; its promotion's piece changed on the board after it (Ronco's
    /// interfaces): lifted and put back, or its square pressed again.
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        // The cartridges light the checked king before showing the reply.
        // Pressing the king then would lose the actual move's starting square.
        if position.is_check() && self.model.cartridge() {
            self.run(2.0, stop).ok()?;
        }
        let Shown { m, at } = pressure::answer(self, position, longest, stop)?;
        self.taken_en_passant(m);
        if m.is_promotion() {
            self.run(PAUSE, stop).ok()?;
            Machine::press_square(self, m.to(), FINGER, stop).ok()?;
            if self.model.president() {
                Machine::press_square(self, m.to(), FINGER, stop).ok()?;
            }
        }
        self.until_dark(stop).ok()?;
        Some(Shown { m, at })
    }
}

impl Machine {
    /// Lets the machine run until its board's LEDs are dark, five seconds at most: a check
    /// lights the king's square for two seconds, and a square pressed meanwhile is lost.
    fn until_dark(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.leds();
        for _ in 0..20 {
            self.run(LOOK, stop)?;
            if self.leds().squares().is_empty() {
                break;
            }
        }
        Ok(())
    }
}

/// The machine switched on and set to `level`: wait for its power-on sequence.
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(m.model.waking(), stop)?;
    if level != 1 {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A level, 1 to 8.
fn parse_level(level: &str) -> Option<u8> {
    level
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|l| (1..=8).contains(l))
}

/// A President Chess or Sensor Chess playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct SciSys {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl SciSys {
    /// The machine from its set's ROMs in order (`rom::load_set`), at `level` (1 to 8).
    pub fn new(model: Model, set: &[u8], level: &str) -> SciSys {
        SciSys {
            model,
            fresh: Machine::new(model, set),
            level: parse_level(level).unwrap_or(1),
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

impl Engine for SciSys {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: 1 to 8.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = parse_level(value)
            && level != self.level
        {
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
