//! Conic's Computer Chess (model 7012, 1980; also sold by Hanimex and Westrak, known as Tracer
//! Chess). The hardware follows MAME's driver (`src/mame/chess/conic_cchess2.cpp`, BSD-3-Clause,
//! copyright hap, thanks to bataais):
//!
//! - a 6504 (a 6502 with 13 address lines and no interrupts) at about 1 MHz, 1 KB of RAM, the
//!   program's 4 KB ROM at `$1000`; two 6821 PIAs, no interrupt at all;
//! - a board of 64 jacks, a plug under each piece (as a board of magnets), read a rank at a time
//!   through the first PIA's port A, which also selects the LEDs' ranks and the keys;
//! - an LED on each square: a castling shows its four squares, an en passant capture its three;
//! - two switches (play or modify; the colour played from the bottom) and twelve keys.
//!
//! Played as Sandro Ronco's `mame-chessengine` interface plays it (BSD-3-Clause): the level
//! with Level, its number's key and Clear; the player's moves ended with Enter (the rook of a
//! castling and a pawn taken en passant too); to start as White, the colour switch turned to
//! Black (the player's side at the bottom), Reset and Enter, the board then turned round. It
//! always promotes to a queen.
//!
//! The original program and CB-Emu's modified program use the same hardware.
//! Supply `cncchess2.zip` or `cncchess2x.zip` in `engines/retro` on the card.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory, Pins};
use shakmaty::{Bitboard, File, Rank, Square};

use crate::board::{Click, Magnets};
pub use crate::follow::Halt;
use crate::leds::{Duty, Matrix};
use crate::m6502::{self, Chip, Core, Hardware};
use crate::pia::{Pia, Written};

/// The CPU clock: about 1 MHz.
pub const CLOCK: u64 = 1_000_000;

/// The MAME set, the name on the card.
pub const SET: &str = "cncchess2";

/// CB-Emu's modified program for the same 7012.
pub const MODIFIED_SET: &str = "cncchess2x";

/// The machine's name for the screens.
pub const NAME: &str = "Computer Chess (Conic) 1980";

/// The keys, as MAME's `IN.4` to `IN.7` ports: (port, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Enter,
    Learn,
    Level,
    Clear,
    /// The number keys, 1 to 12 (also the pieces of each side).
    Number(u8),
}

impl Key {
    fn port_bit(self) -> (usize, u8) {
        match self {
            Key::Enter => (4, 0x01),
            Key::Learn => (4, 0x02),
            Key::Level => (4, 0x04),
            Key::Clear => (6, 0x02),
            Key::Number(n) => match n {
                1 => (6, 0x01),
                2 => (5, 0x08),
                3 => (5, 0x04),
                4 => (5, 0x02),
                5 => (5, 0x01),
                6 => (4, 0x08),
                7 => (6, 0x04),
                8 => (6, 0x08),
                9 => (7, 0x01),
                10 => (7, 0x02),
                11 => (7, 0x04),
                _ => (7, 0x08),
            },
        }
    }
}

/// The colour switch's settings: the side played from the bottom.
const WHITE: u8 = 0x02;
const BLACK: u8 = 0x01;
/// The mode switch's: play.
const PLAY: u8 = 0x08;

/// Everything the CPU sees: memory and the two PIAs.
#[derive(Clone)]
struct Io {
    pia: [Pia; 2],
    /// The ranks selected (a bit each): LEDs, board and keys.
    mux: u8,
    led_data: u8,
    /// The keys and switches, by mux line.
    keys: [u8; 8],
    magnets: Magnets,
    now: u64,
    leds: Matrix<64>,
}

impl Io {
    /// The selected ranks' squares, a bit a file, low when occupied.
    fn board(&self) -> u8 {
        let mut data = 0;
        for rank in 0..8 {
            if self.mux >> rank & 1 != 0 {
                data |= self.magnets.rank(rank);
            }
        }
        !data
    }

    /// The selected lines' keys and switches.
    fn panel(&self) -> u8 {
        let mut data = 0;
        for (line, keys) in self.keys.iter().enumerate() {
            if self.mux >> line & 1 != 0 {
                data |= keys;
            }
        }
        data
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.now = mem.pins.now();
        let address = address & 0x1fff;
        match address {
            0x0000..=0x03ff => mem.ram[usize::from(address & 0x3ff)],
            0x1000..=0x1fff => mem.rom[usize::from(address & 0x0fff)],
            0x0a00..=0x0aff => self.pia[0].read(address, 0xff, 0),
            0x0c00..=0x0cff => {
                let (board, panel) = (self.board(), self.panel());
                self.pia[1].read(address, board, panel)
            }
            _ => 0,
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.now = mem.pins.now();
        let address = address & 0x1fff;
        match address {
            0x0000..=0x03ff => mem.ram[usize::from(address & 0x3ff)] = value,
            0x0a00..=0x0aff => match self.pia[0].write(address, value) {
                Written::A(mux) => {
                    self.mux = mux;
                    self.leds
                        .set(self.now, u32::from(mux), u32::from(self.led_data));
                }
                Written::B(data) => {
                    self.led_data = data;
                    self.leds
                        .set(self.now, u32::from(self.mux), u32::from(data));
                }
                Written::None => {}
            },
            0x0c00..=0x0cff => {
                self.pia[1].write(address, value);
            }
            _ => {}
        }
    }
}

impl Hardware for Io {
    fn next_event(&self) -> u64 {
        u64::MAX
    }

    fn advance(&mut self, _pins: &mut Pins, now: u64) {
        self.now = now;
    }
}

/// An LED lit for this share of a look is on: eight ranks share the time.
const LIT: f32 = 0.02;

/// What the LEDs showed over a look.
#[derive(Clone, Debug, PartialEq)]
pub struct Leds {
    duty: Duty<64>,
}

impl Leds {
    /// The squares lit, as the machine sees its board.
    pub fn squares(&self) -> Bitboard {
        let mut lit = Bitboard::EMPTY;
        for rank in 0..8u32 {
            for file in 0..8u32 {
                if self.duty.lit(rank, file, LIT) {
                    lit.add(Square::from_coords(File::new(file), Rank::new(rank)));
                }
            }
        }
        lit
    }
}

/// The squares of a move among those lit (from the player's side): a castling's rook squares
/// and a pawn taken en passant left out, as Ronco's interface reads them.
fn move_squares(lit: Bitboard) -> Bitboard {
    let mut lit = lit;
    for back in [Rank::First, Rank::Eighth] {
        let row = |files: &[File]| {
            files.iter().fold(Bitboard::EMPTY, |b, &f| {
                b.with(Square::from_coords(f, back))
            })
        };
        // The king's starting LED goes out when the king is lifted. The
        // rook's destination can also be a legal single step for the king.
        let queenside = row(&[File::A, File::C, File::D]);
        let kingside = row(&[File::F, File::G, File::H]);
        if lit & queenside == queenside {
            lit &= !row(&[File::A, File::D]);
        } else if lit & kingside == kingside {
            lit &= !row(&[File::F, File::H]);
        }
    }
    // A pawn taken en passant: lit beside the capturing pawn, the square behind it lit too.
    for (rank, behind) in [(Rank::Fourth, Rank::Third), (Rank::Fifth, Rank::Sixth)] {
        for square in lit & Bitboard::from_rank(rank) {
            let beside = Bitboard::from_rank(rank)
                & (Bitboard::from_square(square).shift(1)
                    | Bitboard::from_square(square).shift(-1));
            if lit.contains(Square::from_coords(square.file(), behind)) && (lit & beside).any() {
                lit.discard(square);
            }
        }
    }
    lit
}

/// A Conic Computer Chess, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    core: Core<Io>,
    /// The board turned round: the machine plays White from the top.
    inverted: bool,
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

impl Machine {
    /// The machine switched on, its pieces in the starting position, set to play from White's
    /// side, from its set's ROM (`rom::load_set`).
    pub fn new(set: &[u8]) -> Machine {
        let mut rom = [0xff; 0x1000];
        let n = set.len().min(0x1000);
        rom[..n].copy_from_slice(&set[..n]);
        let mut keys = [0; 8];
        keys[0] = PLAY;
        keys[1] = WHITE;
        let mut mem = Memory::new(Arc::new(rom), 0x400);
        // 13 address lines: the 8 KB seen eight times.
        for base in (0..=0xe000).step_by(0x2000) {
            mem.map.ram(base, base + 0x3ff, |a| usize::from(a & 0x3ff));
            mem.map
                .rom(base + 0x1000, base + 0x1fff, |a| usize::from(a & 0x0fff));
        }
        let io = Io {
            pia: [Pia::default(); 2],
            mux: 0,
            led_data: 0,
            keys,
            magnets: Magnets::start(),
            now: 0,
            leds: Matrix::new(8),
        };
        Machine {
            core: Core::new(Chip::Nmos, mem, io),
            inverted: false,
        }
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
        let (port, bit) = key.port_bit();
        self.core.io_mut().keys[port] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.io_mut().keys[port] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Reset: the CPU and the PIAs.
    pub fn reset(&mut self) {
        let io = self.core.io_mut();
        io.pia = [Pia::default(); 2];
        self.core.reset();
    }

    /// The square of the machine's board where the player's `square` is.
    fn on_board(&self, square: Square) -> Square {
        if self.inverted {
            square.rotate_180()
        } else {
            square
        }
    }

    /// A hand on `square`, then a wait for the rest of `seconds`: a piece lifted into the hand,
    /// or the hand's piece put down (on a piece taken, whose square reads empty a moment).
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let square = self.on_board(square);
        if self.core.io_mut().magnets.click(square) == Click::Take {
            self.run(0.15, stop)?;
            self.core.io_mut().magnets.set(square, true);
            return self.run((seconds - 0.15).max(0.0), stop);
        }
        self.run(seconds, stop)
    }

    /// The LEDs since the last look.
    pub fn leds(&mut self) -> Leds {
        let now = self.core.cycles();
        Leds {
            duty: self.core.io_mut().leds.look(now),
        }
    }

    /// Sets the level: Level, its number's key, Clear.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Level, FINGER, stop)?;
        self.press(Key::Number(level), FINGER, stop)?;
        self.press(Key::Clear, FINGER, stop)
    }

    /// The level in the machine's memory (at `$6D`).
    pub fn level(&self) -> u8 {
        self.core.mem().ram[0x6d]
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, FINGER, PAUSE, PressureBoard};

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

    /// Always a queen: nothing to press.
    fn press_promotion(&mut self, _role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let (lit, promotion) = self.look_squares();
        (lit.single_square(), promotion)
    }

    fn look_squares(&mut self) -> (Bitboard, Option<Role>) {
        let lit = self.leds().squares();
        let lit = if self.inverted { lit.rotate_180() } else { lit };
        (move_squares(lit), None)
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
    /// The move made on the board, then Enter; a castling's rook and a pawn taken en passant
    /// moved, then Enter again.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (Some(from), to) = (m.from(), crate::follow::target(position, m)) else {
            return Ok(());
        };
        Machine::press_square(self, from, FINGER, stop)?;
        Machine::press_square(self, to, FINGER, stop)?;
        self.press(Key::Enter, FINGER, stop)?;
        self.run(0.25, stop)?;
        self.extra_pieces(position, m, stop)
    }

    /// The colour switch turned to Black, Reset, Enter: the machine takes White, the board
    /// turned round.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.inverted = true;
        self.core.io_mut().keys[1] = BLACK;
        self.run(FINGER, stop)?;
        self.reset();
        self.run(1.0, stop)?;
        self.press(Key::Enter, FINGER, stop)
    }

    /// The machine's move made on the board; a castling's rook and a pawn taken en passant,
    /// then Enter.
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let Shown { m, at } = pressure::answer(self, position, longest, stop)?;
        if let Move::EnPassant { .. } = m {
            // The pawn taken off the board, out of the hand.
            self.core.io_mut().magnets.drop_hand();
        }
        if matches!(m, Move::Castle { .. } | Move::EnPassant { .. }) {
            self.press(Key::Enter, FINGER, stop).ok()?;
        }
        Some(Shown { m, at })
    }
}

impl Machine {
    /// A castling's rook moved, or a pawn taken en passant lifted, each followed by Enter.
    fn extra_pieces(
        &mut self,
        position: &Chess,
        m: Move,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        match m {
            Move::Castle { king, rook } => {
                let side = shakmaty::CastlingSide::from_queen_side(rook < king);
                let to = Square::from_coords(side.rook_to_file(), position.turn().backrank());
                Machine::press_square(self, rook, FINGER, stop)?;
                Machine::press_square(self, to, FINGER, stop)?;
                self.press(Key::Enter, FINGER, stop)
            }
            Move::EnPassant { from, to } => {
                let taken = Square::from_coords(to.file(), from.rank());
                Machine::press_square(self, taken, FINGER, stop)?;
                // The pawn taken off the board, out of the hand.
                self.core.io_mut().magnets.drop_hand();
                self.press(Key::Enter, FINGER, stop)
            }
            _ => self.run(PAUSE, stop),
        }
    }
}

/// The machine switched on and set to `level`.
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(8.0, stop)?;
    m.press(Key::Clear, FINGER, stop)?;
    m.set_level(level, stop)?;
    Ok(m)
}

/// A level, 1 to 12.
fn parse_level(level: &str) -> Option<u8> {
    level
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|l| (1..=12).contains(l))
}

/// A Conic Computer Chess playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Conic {
    name: &'static str,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl Conic {
    /// The machine from its set's ROM (`rom::load_set`), at `level` (1 to 12).
    pub fn new(set: &[u8], level: &str) -> Conic {
        Conic {
            name: NAME,
            fresh: Machine::new(set),
            level: parse_level(level).unwrap_or(1),
            follower: Follower::default(),
        }
    }

    /// The same machine running CB-Emu's modified ROM.
    pub fn modified(set: &[u8], level: &str) -> Conic {
        Conic {
            name: "Computer Chess (Conic, modified) 1980",
            ..Self::new(set, level)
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

impl Engine for Conic {
    fn name(&self) -> &str {
        self.name
    }

    /// `Level`: 1 to 12.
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
