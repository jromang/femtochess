//! SciSys's Superstar 28K (1983) and Turbostar 432 (1985), Julio Kaplan and Craig Barnes's
//! programs (Heuristic Software). The hardware follows MAME's driver
//! (`src/mame/saitek/superstar.cpp`, BSD-3-Clause, copyright hap, thanks to Berger):
//!
//! - a 6502 at about 1.8 MHz (Superstar 28K), or an R65C02 at 4 MHz (Turbostar 432); 4 KB of
//!   RAM in two mirrored halves, the program's ROM at the top of memory;
//! - an NMI from a 4020 counter: every 0x2000 cycles (28K) or 0x4000 (432);
//! - a pressure-sensory board (a pressed square reads pressed for 150 ms) whose files are
//!   selected by a mux, the keys on the mux's next two lines;
//! - LEDs beside and below the board, one rank and one file showing a square, and status LEDs
//!   that show a promotion's piece.
//!
//! Played as Sandro Ronco's `mame-chessengine` interfaces play them (BSD-3-Clause): New Game,
//! the level as a square of the board pressed after Level (and Level again on the 432), Move to
//! start as White, the board then turned round.
//!
//! The ROMs are the user's own (`engines/retro/tstar432.zip`… on the card), never in this
//! repository.

use std::sync::Arc;

use crate::bus65::{Io65, Mem, Memory, Pins};
use crate::opponent::{Program, square_named};
use crate::rom::VerifiedSet;
use shakmaty::{Bitboard, File, Rank, Square};

use crate::devices::leds::{Duty, Matrix};
pub use crate::follow::Halt;
use crate::m6502::{self, Chip, Core, Every, Hardware};

models! {
    /// The machines of this family, by their MAME set.
    pub enum Model {
        Superstar28k = "sstar28k",
        Turbostar432 = "tstar432",
        /// The Turbostar 432's program dumped from a Superstar 36K.
        Turbostar432B = "tstar432a",
        /// Another dump, a byte apart in the opening book.
        Turbostar432C = "tstar432b",
    }
}

impl Model {
    fn turbostar(self) -> bool {
        self != Model::Superstar28k
    }

    /// The CPU clock.
    pub fn clock(self) -> u64 {
        if self.turbostar() {
            4_000_000
        } else {
            1_800_000
        }
    }

    /// Where its ROM starts.
    fn rom_start(self) -> u16 {
        if self.turbostar() { 0x8000 } else { 0xa000 }
    }

    /// The 64 KB its addresses read, from its set's ROMs in order (`rom::load_set`): the program
    /// at `$A000` (Superstar 28K) or `$8000` (Turbostar 432) and up.
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        let mut image = vec![0xff; 0x10000];
        let start = usize::from(self.rom_start());
        let n = set.len().min(0x10000 - start);
        image[start..start + n].copy_from_slice(&set[..n]);
        image
    }

    /// Seconds it needs after it is switched on (Ronco's interfaces).
    fn boot(self) -> f64 {
        if self.turbostar() { 6.0 } else { 9.0 }
    }
}

/// The keys, as MAME's `IN.0` and `IN.1` ports: (port, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Queen,
    Bishop,
    Pawn,
    Level,
    Sound,
    NewGame,
    DisplayMove,
    TakeBack,
    King,
    Rook,
    Knight,
    SetUp,
    MultiMove,
    Color,
    Replay,
    Move,
}

impl Key {
    fn port_bit(self) -> (usize, u8) {
        match self {
            Key::Queen => (0, 0x01),
            Key::Bishop => (0, 0x02),
            Key::Pawn => (0, 0x04),
            Key::Level => (0, 0x08),
            Key::Sound => (0, 0x10),
            Key::NewGame => (0, 0x20),
            Key::DisplayMove => (0, 0x40),
            Key::TakeBack => (0, 0x80),
            Key::King => (1, 0x01),
            Key::Rook => (1, 0x02),
            Key::Knight => (1, 0x04),
            Key::SetUp => (1, 0x08),
            Key::MultiMove => (1, 0x10),
            Key::Color => (1, 0x20),
            Key::Replay => (1, 0x40),
            Key::Move => (1, 0x80),
        }
    }
}

/// The LEDs: three a mux line (file, rank, status).
const LEDS: usize = 16 * 3;

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    turbostar: bool,
    rom_start: u16,
    /// The mux: a file of the board, or the keys (8 and 9); the LEDs' line.
    mux: u8,
    keys: [u8; 2],
    /// A pressed square, and when it lets go.
    pressed: Option<Square>,
    release: u64,
    tick: Every,
    now: u64,
    leds: Matrix<LEDS>,
}

impl Io {
    /// The 4 KB of RAM: 2 KB mirrored from 0, 2 KB from `$2000`.
    #[inline]
    fn ram_index(address: u16) -> usize {
        usize::from((address >> 2 & 0x0800) | (address & 0x07ff))
    }

    fn input(&self) -> u8 {
        match self.mux {
            file @ 0..8 => match self.pressed {
                Some(square) if u8::from(square.file()) == file => 1 << u8::from(square.rank()),
                _ => 0,
            },
            8 | 9 => self.keys[usize::from(self.mux & 1)],
            _ => 0,
        }
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.now = mem.pins.now();
        if address < 0x4000 {
            return mem.ram[Io::ram_index(address) & 0x0fff];
        }
        if address >= self.rom_start {
            return mem.rom[usize::from(address)];
        }
        match address {
            0x6000 => self.input(),
            0x4000..=0x5fff if self.turbostar => 0xff,
            _ => 0,
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.now = mem.pins.now();
        if address < 0x4000 {
            mem.ram[Io::ram_index(address) & 0x0fff] = value;
        } else if address == 0x4000 {
            self.mux = value & 0x0f;
            self.leds
                .set(self.now, 1 << self.mux, u32::from(!value >> 4 & 7));
        }
    }
}

impl Hardware for Io {
    fn next_event(&self) -> u64 {
        let tick = self.tick.at();
        if self.pressed.is_some() {
            tick.min(self.release)
        } else {
            tick
        }
    }

    fn advance(&mut self, pins: &mut Pins, now: u64) {
        self.now = now;
        if self.tick.due(now) {
            pins.set_nmi(true);
        }
        if self.pressed.is_some() && now >= self.release {
            self.pressed = None;
        }
    }
}

/// An LED lit for this share of a look is on: ten mux lines share the time.
const LIT: f32 = 0.02;

/// What the LEDs showed over a look.
#[derive(Clone, Debug, PartialEq)]
pub struct Leds {
    duty: Duty<LEDS>,
}

impl Leds {
    /// The ranks lit beside the board.
    pub fn ranks(&self) -> Bitboard {
        (0..8u32)
            .filter(|&r| self.duty.lit(r, 1, LIT))
            .fold(Bitboard::EMPTY, |b, r| {
                b | Bitboard::from_rank(Rank::new(r))
            })
    }

    /// The files lit below the board.
    pub fn files(&self) -> Bitboard {
        (0..8u32)
            .filter(|&f| self.duty.lit(f, 0, LIT))
            .fold(Bitboard::EMPTY, |b, f| {
                b | Bitboard::from_file(File::new(f))
            })
    }

    /// The square shown: one rank and one file lit.
    pub fn square(&self) -> Option<Square> {
        (self.ranks() & self.files()).single_square()
    }

    /// The promotion's piece the status LEDs show.
    pub fn promotion(&self) -> Option<Role> {
        [
            (9, 1, Role::Queen),
            (9, 2, Role::Rook),
            (8, 0, Role::Bishop),
            (8, 1, Role::Knight),
        ]
        .into_iter()
        .find(|&(row, col, _)| self.duty.lit(row, col, LIT))
        .map(|(_, _, role)| role)
    }
}

/// A Superstar or Turbostar, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
    /// The board turned round: the machine plays White from the top.
    inverted: bool,
}

debug_by_time!(Machine);

impl Machine {
    /// The machine switched on, from its set's ROMs in order (`rom::load_set`).
    pub fn new(model: Model, set: &VerifiedSet) -> Machine {
        let image: Box<[u8; 0x10000]> = crate::image::exact(model.image(set.bytes()), 0xff);
        let period = if model.turbostar() { 0x4000 } else { 0x2000 };
        let mut mem = Memory::new(Arc::<[u8; 0x10000]>::from(image), 0x1000);
        mem.map.ram(0x0000, 0x3fff, |a| Io::ram_index(a) & 0x0fff);
        mem.map.rom(model.rom_start(), 0xffff, usize::from);
        // The NMI a pulse: the tick's.
        mem.pins.nmi_pulse = true;
        let io = Io {
            turbostar: model.turbostar(),
            rom_start: model.rom_start(),
            mux: 0,
            keys: [0; 2],
            pressed: None,
            release: 0,
            tick: Every::cycles(period),
            now: 0,
            leds: Matrix::new(3),
        };
        let chip = if model.turbostar() {
            Chip::Rockwell
        } else {
            Chip::Nmos
        };
        Machine {
            model,
            core: Core::new(chip, mem, io),
            inverted: false,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (port, bit) = key.port_bit();
        self.core.io_mut().keys[port] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.io_mut().keys[port] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// The square of the machine's board where the player's `square` is.
    fn on_board(&self, square: Square) -> Square {
        if self.inverted {
            square.rotate_180()
        } else {
            square
        }
    }

    /// Presses the square `square`, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let square = self.on_board(square);
        let delay = self.model.clock() * 150 / 1000;
        let io = self.core.io_mut();
        io.pressed = Some(square);
        io.release = io.now + delay;
        self.run(seconds, stop)
    }

    /// The LEDs since the last look, as the machine shows them.
    pub fn leds(&mut self) -> Leds {
        let now = self.core.cycles();
        Leds {
            duty: self.core.io_mut().leds.look(now),
        }
    }
}

// ---- The machine as an engine ----

use shakmaty::{Chess, Move, Role};

use crate::follow::{Clocked, Hands, Shown};
use crate::player::pressure::{self, FINGER, LOOK, PAUSE, PressureBoard};

impl Machine {
    /// Sets the level after New Game: Level, its square pressed (and Level again on the
    /// Turbostar).
    pub fn set_level(&mut self, level: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Level, 0.75, stop)?;
        self.press_square(level, 0.75, stop)?;
        if self.model.turbostar() {
            self.press(Key::Level, 0.75, stop)?;
        }
        self.run(0.5, stop)
    }

    /// The level shown after Level is pressed (its square), Level pressed again to close.
    pub fn shown_level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<Square>, Halt> {
        self.press(Key::Level, 0.75, stop)?;
        self.leds();
        self.run(LOOK * 2.0, stop)?;
        let shown = self.leds().square();
        self.press(Key::Level, 0.75, stop)?;
        Ok(shown)
    }
}

impl PressureBoard for Machine {
    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::press_square(self, square, seconds, stop)
    }

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = match role {
            Role::Rook => Key::Rook,
            Role::Bishop => Key::Bishop,
            Role::Knight => Key::Knight,
            _ => Key::Queen,
        };
        self.press(key, FINGER, stop)
    }

    /// Its own promotion's piece told on its key, which it waits for before it goes on
    /// (Ronco's interface).
    fn own_promotion(
        &mut self,
        _to: Square,
        role: Role,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.run(PAUSE, stop)?;
        self.press_promotion(role, stop)
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let leds = self.leds();
        (leds.square().map(|s| self.on_board(s)), leds.promotion())
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let cycles = (seconds * self.model.clock() as f64) as u64;
        m6502::run(&mut self.core, cycles, stop)
    }

    fn seconds(&self) -> f64 {
        self.core.cycles() as f64 / self.model.clock() as f64
    }
}

impl Hands for Machine {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        pressure::play(self, position, m, stop)?;
        // A second after the piece is put (Ronco's interface).
        self.run(1.0, stop)
    }

    /// Move: the machine takes White, the board turned round.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.inverted = true;
        self.press(Key::Move, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let m = pressure::answer(self, position, longest, stop)?;
        // A while for its announcements (a check flashes and beeps): a move pressed sooner is
        // lost.
        self.run(3.0, stop).ok()?;
        Some(m)
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = Square;

    /// `Level`: a square of the board, `a1` to `h8`.
    fn level(&self, text: &str) -> Option<Square> {
        square_named(text)
    }

    fn first_level(&self) -> Square {
        Square::A1
    }

    /// The machine switched on, New Game pressed and set to `level`.
    fn begin(&mut self, level: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(self.model.boot(), stop)?;
        self.press(Key::NewGame, FINGER, stop)?;
        self.run(1.0, stop)?;
        self.set_level(level, stop)?;
        Ok(())
    }

    fn insert(&mut self, cartridge: &VerifiedSet) -> bool {
        self.core.mem_mut().cartridge(0x4000, cartridge.bytes());
        true
    }
}
