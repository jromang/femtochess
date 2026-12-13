//! Novag's Super Constellation (1984), David Kittinger's program, on a 6502. The hardware follows
//! MAME's driver (`src/mame/novag/const.cpp`, BSD-3-Clause, copyright hap, thanks to Berger):
//!
//! - a UM6502C (an NMOS 6502) at 4 MHz, 4 KB of battery-backed RAM, the program's two 32 KB
//!   ROMs seen from `$2000` up;
//! - an IRQ about 488 times a second (every 0x1000 ticks of a 2 MHz counter), held 10.2 µs;
//! - a pressure-sensory board: a pressed square reads as pressed for a moment, whatever stands
//!   on it; the program selects ranks with the mux byte and reads a low bit per pressed square;
//! - sixteen keys read through the same mux, two per mux bit;
//! - 24 LEDs, multiplexed: three rows chosen by the control byte, eight columns by the mux. The
//!   first row holds the status LEDs (the promotion pieces among them), the second the ranks
//!   beside the board, the third the files below it.
//!
//! The ROMs are the user's own (`engines/retro/supercon.zip` on the card), never in this
//! repository.

use std::sync::Arc;

use mos6502::cpu::CPU;
use mos6502::instruction::Nmos6502;
use mos6502::memory::Bus;
use shakmaty::{File, Rank, Square};

pub use crate::follow::Halt;

/// The CPU clock: 4 MHz.
pub const CLOCK: u64 = 4_000_000;
/// Cycles between two IRQs.
const TICK: u64 = 0x2000;
/// Cycles the IRQ line is held: 10.2 µs.
const PULSE: u64 = 41;
/// How long a pressed square reads pressed (MAME's sensor board delay), in cycles.
const PRESSED: u64 = CLOCK / 5;

/// The keys, as MAME's `IN.0` to `IN.7` ports: (port, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    NewGame,
    /// Multi Move, Player/Player, King.
    King,
    /// Verify, Set Up.
    Verify,
    /// Best Move, Random, Training Level, Queen.
    Queen,
    ChangeColor,
    /// Sound, Depth Search, Bishop.
    Bishop,
    ClearBoard,
    /// Solve Mate, Knight.
    Knight,
    PrintMoves,
    /// Print Board, Rook.
    Rook,
    FormSize,
    /// Print List, Acc. Time, Pawn.
    Pawn,
    /// Hint, Show Moves.
    Hint,
    SetLevel,
    Go,
    TakeBack,
}

impl Key {
    fn port_bit(self) -> (usize, u8) {
        match self {
            Key::NewGame => (0, 1),
            Key::King => (0, 2),
            Key::Verify => (1, 1),
            Key::Queen => (1, 2),
            Key::ChangeColor => (2, 1),
            Key::Bishop => (2, 2),
            Key::ClearBoard => (3, 1),
            Key::Knight => (3, 2),
            Key::PrintMoves => (4, 1),
            Key::Rook => (4, 2),
            Key::FormSize => (5, 1),
            Key::Pawn => (5, 2),
            Key::Hint => (6, 1),
            Key::SetLevel => (6, 2),
            Key::Go => (7, 1),
            Key::TakeBack => (7, 2),
        }
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    ram: [u8; 0x1000],
    /// Both ROMs, the 64 KB the program's addresses read.
    rom: Arc<[u8]>,
    /// Ranks and keys selected; the LEDs' columns.
    mux: u8,
    /// Bits 4 to 6: the LEDs' rows; bit 7: the beeper.
    control: u8,
    /// Keys held down, by port.
    keys: [u8; 8],
    /// The square pressed now.
    pressed: Option<Square>,
    irq: bool,
    /// The CPU's cycle count at the instruction running.
    now: u64,
    /// When the LEDs' on-times were last brought up to date.
    since: u64,
    /// Cycles each LED was on since the last look: row × 8 + column.
    on: [u64; 24],
}

impl Io {
    /// The board for the selected ranks: a low bit per pressed square, file a in bit 7.
    fn squares(&self) -> u8 {
        let mut data = 0;
        if let Some(square) = self.pressed {
            let line = 7 - u32::from(square.rank());
            if u32::from(self.mux) & (1 << line) != 0 {
                data |= 0x80 >> u32::from(square.file());
            }
        }
        !data
    }

    /// The keys of the selected ports: the first in bit 6, the second in bit 7, low when held.
    fn panel(&self) -> u8 {
        let mut data = 0;
        for (port, keys) in self.keys.iter().enumerate() {
            if self.mux & (1 << port) != 0 {
                data |= keys << 6;
            }
        }
        !data
    }

    /// Adds the time since the last change to the LEDs that were on.
    fn settle(&mut self) {
        let elapsed = self.now.saturating_sub(self.since);
        self.since = self.now;
        if elapsed == 0 {
            return;
        }
        for row in 0..3 {
            if self.control & (0x10 << row) != 0 {
                for column in 0..8 {
                    if self.mux & (1 << column) != 0 {
                        self.on[row * 8 + column] += elapsed;
                    }
                }
            }
        }
    }
}

impl Bus for Io {
    fn get_byte(&mut self, address: u16) -> u8 {
        match address {
            0x0000..=0x0fff => self.ram[usize::from(address)],
            0x1e00 => self.panel(),
            0x1f00 => self.squares(),
            0x2000..=0xffff => self.rom.get(usize::from(address)).copied().unwrap_or(0xff),
            _ => 0xff,
        }
    }

    fn set_byte(&mut self, address: u16, value: u8) {
        match address {
            0x0000..=0x0fff => self.ram[usize::from(address)] = value,
            0x1e00 => {
                self.settle();
                self.mux = value;
            }
            0x1f00 => {
                self.settle();
                self.control = value;
            }
            _ => {}
        }
    }

    fn nmi_pending(&mut self) -> bool {
        false
    }

    fn irq_pending(&mut self) -> bool {
        self.irq
    }
}

/// The LEDs over a look: the share of the time each was on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leds {
    duty: [f32; 24],
}

/// An LED on for this share of a look is lit (a third at most: three rows share the time).
const LIT: f32 = 0.02;

impl Leds {
    /// The share of the look the LED of `row` and `column` was on.
    pub fn duty(&self, row: usize, column: usize) -> f32 {
        self.duty[row * 8 + column]
    }

    fn lit(&self, row: usize, column: usize) -> bool {
        self.duty(row, column) > LIT
    }

    /// The ranks lit beside the board.
    pub fn ranks(&self) -> Vec<Rank> {
        (0..8)
            .filter(|&c| self.lit(1, c))
            .map(|c| Rank::new(7 - c as u32))
            .collect()
    }

    /// The files lit below the board.
    pub fn files(&self) -> Vec<File> {
        (0..8)
            .filter(|&c| self.lit(2, c))
            .map(|c| File::new(c as u32))
            .collect()
    }

    /// The square shown: one rank and one file lit.
    pub fn square(&self) -> Option<Square> {
        match (self.ranks().as_slice(), self.files().as_slice()) {
            ([rank], [file]) => Some(Square::from_coords(*file, *rank)),
            _ => None,
        }
    }

    /// The status LEDs lit (the first row's columns).
    pub fn status(&self) -> Vec<usize> {
        (0..8).filter(|&c| self.lit(0, c)).collect()
    }
}

/// A Super Constellation, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    cpu: CPU<Io, Nmos6502>,
    next_tick: u64,
    irq_until: u64,
    pressed_until: u64,
    /// When the LEDs were last looked at.
    looked: u64,
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

impl Machine {
    /// The machine switched on for the first time (its memory blank), from its two ROMs: 64 KB,
    /// `novag_8443` then `novag_8442`.
    pub fn new(rom: &[u8]) -> Machine {
        let io = Io {
            // Battery-backed RAM, all ones at the first power-on (MAME's NVRAM default).
            ram: [0xff; 0x1000],
            rom: Arc::from(rom),
            mux: 0,
            control: 0,
            keys: [0; 8],
            pressed: None,
            irq: false,
            now: 0,
            since: 0,
            on: [0; 24],
        };
        let mut cpu = CPU::new(io, Nmos6502);
        cpu.reset();
        Machine {
            cpu,
            next_tick: TICK,
            irq_until: 0,
            pressed_until: 0,
            looked: 0,
        }
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cpu.cycles as f64 / CLOCK as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles + (seconds * CLOCK as f64) as u64;
        let mut count = 0u32;
        while self.cpu.cycles < end {
            let now = self.cpu.cycles;
            if now >= self.next_tick {
                self.irq_until = self.next_tick + PULSE;
                self.next_tick += TICK;
            }
            let io = &mut self.cpu.memory;
            io.now = now;
            io.irq = now < self.irq_until;
            if io.pressed.is_some() && now >= self.pressed_until {
                io.pressed = None;
            }
            if !self.cpu.single_step() {
                return Err(Halt::Crashed);
            }
            count = count.wrapping_add(1);
            if count.is_multiple_of(50_000) && stop() {
                return Err(Halt::Stopped);
            }
        }
        Ok(())
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (port, bit) = key.port_bit();
        self.cpu.memory.keys[port] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.cpu.memory.keys[port] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Presses a piece down on `square`, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.cpu.memory.pressed = Some(square);
        self.pressed_until = self.cpu.cycles + PRESSED;
        self.run(seconds, stop)
    }

    /// The LEDs since the last look.
    pub fn look(&mut self) -> Leds {
        let io = &mut self.cpu.memory;
        io.now = self.cpu.cycles;
        io.settle();
        let span = (self.cpu.cycles - self.looked).max(1) as f32;
        self.looked = self.cpu.cycles;
        let on = std::mem::take(&mut io.on);
        Leds {
            duty: on.map(|t| t as f32 / span),
        }
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{CastlingSide, Chess, Move, Position, Role};

use crate::follow::{Follower, Hands, move_from_to, target};

/// How long a finger presses a square or a key, and the pause after a piece is lifted (seconds
/// of the machine's time), as Sandro Ronco's `mame-chessengine` interface does it (BSD-3-Clause).
const FINGER: f64 = 1.0;
const PAUSE: f64 = 0.5;
/// How often the LEDs are looked at while the machine thinks.
const LOOK: f64 = 0.25;
/// A square shown for this many looks is the machine's.
const STEADY: u32 = 3;
/// A move that takes longer than this (machine time) is a machine gone astray.
const LONGEST: f64 = 4.0 * 3600.0;
/// The level after New Game.
const FIRST_LEVEL: u8 = 2;

impl Machine {
    /// Lets the machine run until its LEDs show the same square, one `wanted` accepts, for a
    /// few looks; with the LEDs of the last look.
    fn shown(
        &mut self,
        wanted: impl Fn(Square) -> bool,
        stop: &dyn Fn() -> bool,
    ) -> Option<(Square, Leds)> {
        let start = self.seconds();
        let mut steady = 0;
        let mut last = None;
        self.look();
        while self.seconds() - start < LONGEST {
            self.run(LOOK, stop).ok()?;
            let leds = self.look();
            let square = leds.square().filter(|&s| wanted(s));
            if square.is_some() && square == last {
                steady += 1;
            } else {
                steady = 0;
            }
            last = square;
            if steady >= STEADY {
                return square.map(|s| (s, leds));
            }
        }
        None
    }

    /// Sets the level after New Game: Set Level until as many rank LEDs are lit, then Go.
    fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if level == FIRST_LEVEL {
            return Ok(());
        }
        for _ in 0..9 {
            self.press(Key::SetLevel, 0.5, stop)?;
            self.look();
            self.run(LOOK, stop)?;
            if self.look().ranks().len() == usize::from(level) {
                break;
            }
        }
        self.press(Key::Go, FINGER, stop)
    }

    /// The rest of a move once its piece is put down: the rook of a castling, the pawn taken en
    /// passant.
    fn finish(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match m {
            Move::Castle { king, rook } => {
                let side = CastlingSide::from_queen_side(rook < king);
                self.press_square(rook, FINGER, stop)?;
                self.run(PAUSE, stop)?;
                let to = Square::from_coords(side.rook_to_file(), position.turn().backrank());
                self.press_square(to, FINGER, stop)
            }
            Move::EnPassant { from, to } => {
                self.press_square(Square::from_coords(to.file(), from.rank()), FINGER, stop)?;
                self.run(PAUSE, stop)
            }
            _ => Ok(()),
        }
    }
}

/// The promotion the status LEDs show: the queen's, bishop's, knight's or rook's.
fn promotion_shown(leds: &Leds) -> Option<Role> {
    let status = leds.status();
    [
        (1, Role::Queen),
        (4, Role::Rook),
        (2, Role::Bishop),
        (3, Role::Knight),
    ]
    .into_iter()
    .find(|(column, _)| status.contains(column))
    .map(|(_, role)| role)
}

impl Hands for Machine {
    /// Presses the piece's square, then the one it goes to; then the rook's squares of a
    /// castling, the square of a pawn taken en passant, a promotion's piece key.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(from) = m.from() else {
            return Ok(());
        };
        self.press_square(from, FINGER, stop)?;
        self.run(PAUSE, stop)?;
        self.press_square(target(position, m), FINGER, stop)?;
        self.finish(position, m, stop)?;
        if let Some(role) = m.promotion() {
            let key = match role {
                Role::Rook => Key::Rook,
                Role::Bishop => Key::Bishop,
                Role::Knight => Key::Knight,
                _ => Key::Queen,
            };
            self.run(PAUSE + FINGER, stop)?;
            self.press(key, FINGER, stop)?;
        }
        Ok(())
    }

    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Go, FINGER, stop)
    }

    /// The machine shows the square of the piece it moves; once pressed, the square it goes to.
    fn answer(&mut self, position: &Chess, stop: &dyn Fn() -> bool) -> Option<Move> {
        let ours = position.us();
        let (from, _) = self.shown(|s| ours.contains(s), stop)?;
        self.press_square(from, FINGER, stop).ok()?;
        self.run(PAUSE, stop).ok()?;
        let moves: Vec<Move> = position
            .legal_moves()
            .into_iter()
            .filter(|m| m.from() == Some(from))
            .collect();
        let goes_to = |s: Square| moves.iter().any(|&m| target(position, m) == s);
        let (to, mut leds) = self.shown(|s| s != from && goes_to(s), stop)?;
        // A promotion's piece, on LEDs that flash: a few more looks if need be.
        let promotes = moves
            .iter()
            .any(|&m| m.is_promotion() && target(position, m) == to);
        let mut promotion = promotion_shown(&leds);
        for _ in 0..5 {
            if !promotes || promotion.is_some() {
                break;
            }
            self.run(LOOK, stop).ok()?;
            leds = self.look();
            promotion = promotion_shown(&leds);
        }
        let m = move_from_to(position, from, to, promotion)?;
        self.press_square(to, FINGER, stop).ok()?;
        self.finish(position, m, stop).ok()?;
        Some(m)
    }
}

/// The machine switched on, New Game pressed and set to `level`.
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    m.press(Key::NewGame, FINGER, stop)?;
    m.run(1.0, stop)?;
    m.set_level(level, stop)?;
    Ok(m)
}

/// A Super Constellation playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct SuperConstellation {
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl SuperConstellation {
    pub const NAME: &str = "Super Constellation 1984";

    /// The machine from its two ROMs (64 KB, `novag_8443` then `novag_8442`), at `level` (1 to
    /// 8: 5 s a move to tournament levels).
    pub fn new(rom: &[u8], level: u8) -> SuperConstellation {
        SuperConstellation {
            fresh: Machine::new(rom),
            level: level.clamp(1, 8),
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
        let (fresh, level) = (&self.fresh, self.level);
        self.follower
            .find(|| switched_on(fresh, level, stop), position, history, stop)
    }
}

impl Engine for SuperConstellation {
    fn name(&self) -> &str {
        Self::NAME
    }

    fn set_option(&mut self, name: &str, value: &str) {
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Ok(level) = value.trim().parse::<u8>()
            && (1..=8).contains(&level)
            && level != self.level
        {
            self.level = level;
            self.follower.clear();
        }
    }

    fn new_game(&mut self) {
        self.follower.clear();
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        let stop = || limits.stop.is_stopped();
        let best = self.find(position, history, &stop)?;
        Some(SearchResult {
            best,
            ponder: None,
            score: None,
        })
    }
}
