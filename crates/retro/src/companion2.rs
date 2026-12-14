//! Kaare Danielsen's LogiChess on an HD6301V1 running its own 4 KB of mask ROM
//! ([`crate::cpu::hd6301`]): SciSys's Chess Companion II and Explorer Chess (1983), and CXG's
//! Enterprise "S" (1984). The hardware follows MAME's driver (`src/mame/saitek/companion2.cpp`,
//! BSD-3-Clause, copyright hap, thanks to Sean Riddle):
//!
//! - no memory but the chip's: its 128 bytes of RAM and its ROM at `$F000`;
//! - port 3 selects the lines of the button board and of the two rows of keys (a low bit
//!   each), and gives the LEDs' columns; port 1 reads the selected files' squares pressed, port
//!   2 the keys;
//! - port 4 selects the LEDs' rows: one beside each rank, one below each file, and status LEDs;
//! - the power switch on P40 (P24 on the Enterprise), read on: MAME's switch to MEMORY, which
//!   stops the machine, is never moved here;
//! - the Explorer Chess is the Companion II's program told by P23 that its keys are fewer.
//!
//! The ROMs are the user's own (`engines/retro/compan2.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Bitboard, File, Rank, Role, Square};

use crate::cpu::hd6301::{Bus, Cpu, Variant};
pub use crate::follow::Halt;
use crate::hitachi::{Board, Core, Lamps, Lights, Squares};

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Companion2,
    ExplorerChess,
    EnterpriseS,
}

impl Model {
    pub const ALL: [Model; 3] = [Model::Companion2, Model::ExplorerChess, Model::EnterpriseS];

    /// The MAME set, the name on the card (`compan2.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Companion2 => "compan2",
            Model::ExplorerChess => "expchess",
            Model::EnterpriseS => "enterp",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Companion2 => "Chess Companion II 1983",
            Model::ExplorerChess => "Explorer Chess 1983",
            Model::EnterpriseS => "Enterprise S 1984",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The crystal: about 4 MHz (an LC oscillator), 7.15909 MHz on the Enterprise.
    pub fn crystal(self) -> u64 {
        if self == Model::EnterpriseS {
            7_159_090
        } else {
            4_000_000
        }
    }

    /// The 4 KB of mask ROM at `$F000`, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x1000]> {
        crate::hitachi::image(&[(0, set)])
    }

    /// The levels in the order Level steps through them (Ronco's interfaces).
    fn levels(self) -> &'static str {
        if self == Model::EnterpriseS {
            "12345678ABCDEFGH"
        } else {
            "012345678"
        }
    }

    /// The level the machine starts at.
    pub fn first_level(self) -> &'static str {
        if self == Model::EnterpriseS { "2" } else { "1" }
    }
}

/// The keys, as MAME's `IN.0` and `IN.1` rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    King,
    Queen,
    Rook,
    Bishop,
    Knight,
    Pawn,
    /// Play (Move on the Enterprise).
    Play,
    Level,
    /// Sound (Sound/Color on the Enterprise, 2nd F on the Explorer).
    Sound,
    /// Color (White/Black on the Explorer).
    Color,
    TakeBack,
    /// New Game (New Game/Clear Board on the Explorer).
    NewGame,
    /// Multi Move (2nd F then Play on the Explorer: not a key of its own).
    MultiMove,
    /// Enter Position (Setup on the Explorer, 2nd F's).
    EnterPosition,
    /// The Enterprise's Hint.
    Hint,
}

impl Key {
    /// The key's row and bit; `None` if the model has no such key.
    fn row_bit(self, model: Model) -> Option<(usize, u8)> {
        Some(match model {
            Model::Companion2 => match self {
                Key::Sound => (0, 0x02),
                Key::Color => (0, 0x04),
                Key::King => (0, 0x08),
                Key::Rook => (0, 0x10),
                Key::Bishop => (0, 0x20),
                Key::Knight => (0, 0x40),
                Key::Pawn => (0, 0x80),
                Key::Level => (1, 0x02),
                Key::MultiMove => (1, 0x04),
                Key::Queen => (1, 0x08),
                Key::Play => (1, 0x10),
                Key::EnterPosition => (1, 0x20),
                Key::TakeBack => (1, 0x40),
                Key::NewGame => (1, 0x80),
                Key::Hint => return None,
            },
            Model::ExplorerChess => match self {
                Key::Color => (0, 0x04),
                Key::NewGame => (0, 0x08),
                Key::Sound => (0, 0x10),
                Key::King => (0, 0x80),
                Key::Rook | Key::EnterPosition => (1, 0x01),
                Key::Bishop => (1, 0x02),
                Key::TakeBack => (1, 0x04),
                Key::Level => (1, 0x08),
                Key::Play | Key::MultiMove => (1, 0x10),
                Key::Knight => (1, 0x20),
                Key::Pawn => (1, 0x40),
                Key::Queen => (1, 0x80),
                Key::Hint => return None,
            },
            Model::EnterpriseS => match self {
                Key::Hint => (0, 0x02),
                Key::EnterPosition => (0, 0x04),
                Key::King => (0, 0x08),
                Key::Rook => (0, 0x10),
                Key::Bishop => (0, 0x20),
                Key::Knight => (0, 0x40),
                Key::Pawn => (0, 0x80),
                Key::Play => (1, 0x02),
                Key::MultiMove => (1, 0x04),
                Key::Queen => (1, 0x08),
                Key::Level => (1, 0x10),
                Key::Sound | Key::Color => (1, 0x20),
                Key::TakeBack => (1, 0x40),
                Key::NewGame => (1, 0x80),
            },
        })
    }
}

/// Everything the CPU sees beyond its own memory: the board, the keys, the LEDs.
#[derive(Clone)]
struct Io {
    model: Model,
    rom: Arc<[u8; 0x1000]>,
    /// The lines port 3 selects (a high bit each): the LEDs' columns too.
    mux: u8,
    /// The LEDs' rows port 4 selects (a high bit each, P41 first).
    rows: u8,
    keys: [u8; 2],
    squares: Squares,
    /// The LEDs: rows 0 to 4 the status LEDs, 5 the ranks', 6 the files'.
    lamps: Lamps,
    now: u64,
}

impl Io {
    fn update_lamps(&mut self) {
        self.lamps
            .drive(self.now, u16::from(self.rows), u16::from(self.mux));
    }

    /// The selected files' squares pressed (line 0 the h-file): bit n for the rank n + 1.
    #[inline]
    fn board(&self) -> u8 {
        match self.squares.pressed {
            Some(s) if self.mux >> ((u32::from(s.file()) & 7) ^ 7) & 1 != 0 => {
                1 << (u32::from(s.rank()) & 7)
            }
            _ => 0,
        }
    }

    /// Port 2 of the Companion II and the Explorer: the two rows of keys on P21 and P22, P23
    /// low for the Companion II's keyboard; active low.
    fn keys(&self) -> u8 {
        let mut data = 0;
        for row in 0..2 {
            if self.mux & self.keys[row] != 0 {
                data |= 2 << row;
            }
        }
        if self.model == Model::Companion2 {
            data |= 0x08;
        }
        !data
    }
}

impl Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        if address >= 0xf000 {
            return self.rom[usize::from(address) & 0x0fff];
        }
        0
    }

    #[inline]
    fn write(&mut self, _address: u16, _value: u8) {}

    fn port_read(&mut self, port: u8) -> u8 {
        match port {
            1 => !self.board(),
            // The keys on P20 and P21, the power switch on (P24 low).
            2 if self.model == Model::EnterpriseS => (self.keys() >> 1 & 3) | 0xec,
            2 => self.keys(),
            // The power switch on (P40 low).
            4 if self.model != Model::EnterpriseS => 0,
            _ => 0xff,
        }
    }

    fn port_write(&mut self, port: u8, value: u8) {
        match port {
            3 => {
                self.mux = !value;
                self.update_lamps();
            }
            4 => {
                self.rows = !value >> 1 & 0x7f;
                self.update_lamps();
            }
            _ => {}
        }
    }
}

impl Board for Io {
    #[inline]
    fn set_now(&mut self, now: u64) {
        self.now = now;
    }

    fn next_event(&self) -> u64 {
        self.squares.next_event()
    }

    fn service(&mut self, _cpu: &mut Cpu, now: u64) {
        self.squares.service(now);
    }
}

/// How long a pressed square reads pressed (MAME's sensor board delay: 150 ms), in seconds.
const PRESSED: f64 = 0.15;

/// A Chess Companion II, Explorer Chess or Enterprise "S", its time counted in its E cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
    looked: u64,
    /// The board is turned around: the machine plays White from the top.
    turned: bool,
    /// A castling's rook, which the machine follows unseen.
    rook: UnseenRook,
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
    /// The machine switched on for the first time (its memory blank), from its set's ROM
    /// (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let io = Io {
            model,
            rom: model.image(set),
            mux: 0,
            rows: 0,
            keys: [0; 2],
            squares: Squares::default(),
            lamps: Lamps::default(),
            now: 0,
        };
        Machine {
            model,
            core: Core::new(Variant::Hd6301V1, io, model.crystal()),
            looked: 0,
            turned: false,
            rook: UnseenRook::default(),
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.core.seconds()
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.run(seconds, stop)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest (a key the model
    /// lacks: the time goes by).
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some((row, bit)) = key.row_bit(self.model) else {
            return self.run(seconds, stop);
        };
        self.core.board.keys[row & 1] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board.keys[row & 1] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Presses `square` for a moment, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let square = if self.turned {
            square.flip_vertical().flip_horizontal()
        } else {
            square
        };
        let until = self.core.cycles() + self.core.cycles_in(PRESSED);
        let squares = &mut self.core.board.squares;
        squares.pressed = Some(square);
        squares.until = until;
        self.run(seconds, stop)
    }

    /// The LEDs since the last look: rows 0 to 4 the status LEDs, row 5 the ranks' (column 7
    /// the first rank), row 6 the files' (column 7 the a-file).
    pub fn leds(&mut self) -> Lights {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        self.core.board.lamps.take(since, now)
    }

    /// The file LEDs and the rank LEDs lit: bit 0 for the a-file, for the first rank.
    fn lit_lines(leds: &Lights) -> (u8, u8) {
        let bits = |row: usize| {
            (0..8)
                .filter(|&i| leds.duty(row, 7 - i) > LIT)
                .fold(0u8, |b, i| b | 1 << i)
        };
        (bits(6), bits(5))
    }

    /// The level the LEDs show after Level: the levels `1` to `8` as a bar of rank LEDs from
    /// the first rank, the Enterprise's `A` to `H` as all of them and a bar of file LEDs from
    /// the a-file (level `0` lights none).
    pub fn shown_level(&mut self) -> Option<char> {
        let leds = self.leds();
        let (files, ranks) = Machine::lit_lines(&leds);
        // The length of a bar from bit 0; none if the lit LEDs are not one.
        let bar = |bits: u8| {
            let n = bits.trailing_ones();
            (u32::from(bits) == (1u32 << n) - 1).then_some(n as u8)
        };
        match (bar(files)?, bar(ranks)?) {
            (0, 0) => None,
            (0, r) => Some(char::from(b'0' + r)),
            (f, 8) => Some(char::from(b'A' + f - 1)),
            _ => None,
        }
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::r65c02::{self, FINGER, PAUSE, Sensory};

/// An LED on for this share of a look is lit.
const LIT: f32 = 0.03;
/// A press while setting a level, as Ronco's interfaces press.
const TAP: f64 = 0.5;

/// A level of `model`: its place in the order Level steps through.
fn level_index(model: Model, level: &str) -> Option<usize> {
    let level = level.trim().to_ascii_uppercase();
    if level.len() != 1 {
        return None;
    }
    model.levels().find(level.as_str())
}

/// A castling's rook that a machine follows unseen (Ronco's interfaces move it without a
/// press): the presses of its squares are skipped once the king's two squares are pressed.
#[derive(Clone, Debug, Default)]
pub(crate) struct UnseenRook {
    /// The position the move being made is in.
    position: Option<Chess>,
    /// The square pressed last.
    last: Option<Square>,
    /// The rook's squares, from and to, once the king's are pressed.
    rook: Option<(Square, Square)>,
}

impl UnseenRook {
    /// A move is about to be made in `position`.
    pub(crate) fn expect(&mut self, position: &Chess) {
        *self = UnseenRook {
            position: Some(position.clone()),
            ..UnseenRook::default()
        };
    }

    /// Whether the press of `square` is skipped: the rook's squares after the king's.
    pub(crate) fn skips(&mut self, square: Square) -> bool {
        if let Some((from, to)) = self.rook {
            if square == to {
                self.rook = None;
            }
            if square == from || square == to {
                return true;
            }
        }
        self.rook = None;
        if let (Some(position), Some(king)) = (&self.position, self.last) {
            let board = position.board();
            if board.role_at(king) == Some(Role::King)
                && board.color_at(king) == Some(position.turn())
                && king.rank() == square.rank()
                && king.file().distance(square.file()) == 2
            {
                let (from, to) = if square.file() > king.file() {
                    (File::H, File::F)
                } else {
                    (File::A, File::D)
                };
                self.rook = Some((
                    Square::from_coords(from, king.rank()),
                    Square::from_coords(to, king.rank()),
                ));
                self.position = None;
            }
        }
        self.last = Some(square);
        false
    }
}

impl Machine {
    /// Sets the level from `from` (the level the machine is at) to `level`, as Ronco's
    /// interfaces do: Sound twice (2nd F twice on the Explorer), then Level once to show the
    /// level and once more for each step.
    pub fn set_level(
        &mut self,
        from: &str,
        level: &str,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let (Some(from), Some(to)) = (
            level_index(self.model, from),
            level_index(self.model, level),
        ) else {
            return Ok(());
        };
        if from == to {
            return Ok(());
        }
        let count = self.model.levels().len();
        let press = if self.model == Model::EnterpriseS {
            TAP
        } else {
            FINGER
        };
        self.press(Key::Sound, press, stop)?;
        self.press(Key::Sound, press, stop)?;
        for _ in 0..=(to + count - from) % count {
            self.press(Key::Level, TAP, stop)?;
        }
        Ok(())
    }
}

impl Sensory for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    fn magnets(&self) -> bool {
        false
    }

    /// Presses a square, but the rook of a castling: the machine follows it unseen (Ronco's
    /// interfaces move it without a press).
    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        if self.rook.skips(square) {
            return self.run(seconds, stop);
        }
        Machine::press_square(self, square, seconds, stop)
    }

    fn set_square(
        &mut self,
        _square: Square,
        _occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.run(seconds, stop)
    }

    /// A promotion is always a queen's: no key.
    fn press_promotion(&mut self, _role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(TAP, stop)
    }

    fn look(&mut self) -> Bitboard {
        let leds = self.leds();
        let (files, ranks) = Machine::lit_lines(&leds);
        let mut lit = Bitboard::EMPTY;
        for f in 0..8u32 {
            for r in 0..8u32 {
                if files >> f & 1 != 0 && ranks >> r & 1 != 0 {
                    let square = Square::from_coords(File::new(f), Rank::new(r));
                    lit.add(if self.turned {
                        square.flip_vertical().flip_horizontal()
                    } else {
                        square
                    });
                }
            }
        }
        lit
    }

    /// The program always promotes to a queen (Ronco's interfaces).
    fn promotion(&mut self, _to: Square) -> Option<Role> {
        Some(Role::Queen)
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
    /// The other side's move; the program knows no promotion but a queen's, so another cannot
    /// be given to it.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Stopped);
        }
        self.rook.expect(position);
        r65c02::play(self, position, m, stop)
    }

    /// Play (Move on the Enterprise): the machine plays White from the starting position, the
    /// board turned around so that its pieces are at the top (Ronco's interfaces).
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.turned = true;
        self.press(Key::Play, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        self.rook.expect(position);
        r65c02::answer(self, position, longest, stop)
    }
}

/// The machine switched on and set to `level` (Ronco's interfaces: a second to wake, the level
/// set if it is not the first; no New Game).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    m.set_level(m.model.first_level(), level, stop)?;
    m.run(PAUSE, stop)?;
    Ok(m)
}

/// A Chess Companion II, Explorer Chess or Enterprise "S" playing the side to move, kept in step
/// with the game.
#[derive(Clone, Debug)]
pub struct Companion2 {
    model: Model,
    fresh: Machine,
    level: String,
    follower: Follower<Machine>,
}

impl Companion2 {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: `0` to `8` (`1` plays
    /// 5 s a move), on the Enterprise `1` to `8` or `A` to `H` (`3` plays 5 s a move).
    pub fn new(model: Model, set: &[u8], level: &str) -> Companion2 {
        let level = match level_index(model, level) {
            Some(i) => model.levels()[i..][..1].to_string(),
            None => model.first_level().to_string(),
        };
        Companion2 {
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
        let m = self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )?;
        position.is_legal(m).then_some(m)
    }
}

impl Engine for Companion2 {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `0` to `8`; on the Enterprise `1` to `8`, `A` to `H`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(i) = level_index(self.model, value) {
            let level = self.model.levels()[i..][..1].to_string();
            if level != self.level {
                self.level = level;
                self.follower.clear();
            }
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
