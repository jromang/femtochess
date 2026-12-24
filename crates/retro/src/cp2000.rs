//! SciSys and Novag's Chess Partner 2000 (1980), on a Fairchild F8. The hardware follows MAME's
//! driver (`src/mame/saitek/cp2000.cpp`, BSD-3-Clause, copyright hap, thanks to Sean Riddle and
//! Berger):
//!
//! - a 3850 CPU at 2.75 MHz (measured on real machines) and a 3853 memory interface (its timer
//!   interrupts), the 4 KB ROM at 0, 256 bytes of RAM at `$1000`;
//! - port 0 drives the segments of a 4-digit display and the input lines, and reads the keys or
//!   half a rank of the board's buttons; port 1 selects the digits and the keys or the board;
//! - a board of buttons under the squares (no LEDs).
//!
//! A move is made on the board's buttons: the piece's square, the square it goes to (pressed
//! again for a capture), a castling's rook, a pawn taken en passant; Enter then plays it. The
//! machine shows its own move on the display, and it is made on the board the same way, without
//! Enter (Ronco's interface). The machine's own promotion is a queen.
//!
//! The ROM is the user's own (`engines/retro/cp2000.zip` on the card), never in this repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{CastlingSide, Role, Square};

use crate::cpu::f8::{self, Chip, Timer};
use crate::fairchild::{self, Board, Core};
pub use crate::follow::Halt;
use crate::r65c02::{Lamps, Press};

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    ChessPartner2000,
}

/// The CPU clock: 2.75 MHz.
pub const CLOCK: u64 = 2_750_000;

impl Model {
    pub const ALL: [Model; 1] = [Model::ChessPartner2000];

    /// The MAME set, the name on the card (`cp2000.zip`).
    pub fn set(self) -> &'static str {
        "cp2000"
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        "Chess Partner 2000 1980"
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The 4 KB of ROM, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x1000]> {
        fairchild::image(&[(0, set)])
    }
}

/// How long a pressed square reads pressed (MAME's sensor board delay: 100 ms), in cycles.
const PRESSED: u64 = CLOCK / 10;

/// The keys, as MAME's `IN.0` to `IN.3`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// 1, Pawn.
    One,
    /// 2, Knight.
    Two,
    /// 3, Bishop.
    Three,
    /// 4, Rook.
    Four,
    /// 5, Queen.
    Five,
    /// 6, King.
    Six,
    /// 7, White.
    Seven,
    /// 8, Black.
    Eight,
    /// 0, Clear Square, Level.
    Level,
    FindPosition,
    Enter,
    EnterPosition,
    CancelEp,
    MultiMove,
    /// Clear Board, New Game.
    NewGame,
}

impl Key {
    /// The key of a digit, 1 to 8.
    pub fn digit(n: u8) -> Key {
        [
            Key::One,
            Key::Two,
            Key::Three,
            Key::Four,
            Key::Five,
            Key::Six,
            Key::Seven,
            Key::Eight,
        ][usize::from(n.clamp(1, 8) - 1)]
    }

    fn row_bit(self) -> (usize, u8) {
        match self {
            Key::Four => (0, 0x01),
            Key::Eight => (0, 0x02),
            Key::FindPosition => (0, 0x08),
            Key::Three => (1, 0x01),
            Key::Seven => (1, 0x02),
            Key::Enter => (1, 0x04),
            Key::EnterPosition => (1, 0x08),
            Key::Two => (2, 0x01),
            Key::Six => (2, 0x02),
            Key::CancelEp => (2, 0x04),
            Key::Level => (2, 0x08),
            Key::One => (3, 0x01),
            Key::Five => (3, 0x02),
            Key::MultiMove => (3, 0x04),
            Key::NewGame => (3, 0x08),
        }
    }
}

/// Everything the CPU sees: memory, the ports, the timer.
#[derive(Clone)]
struct Io {
    rom: Arc<[u8; 0x1000]>,
    ram: [u8; 0x100],
    /// Port 1, inverted: the digits (bits 0 to 3), the board rather than the keys (bit 4).
    select: u8,
    /// Port 0: the input lines and the segments.
    mux: u8,
    keys: [u8; 4],
    pressed: Press,
    timer: Timer,
    lamps: Lamps,
    now: u64,
}

impl Io {
    fn update_display(&mut self) {
        let d = self.mux;
        let bit = |n: u8| (d >> n) & 1;
        // bitswap<8>(data, 0,2,1,3,4,5,6,7), seven segments.
        let segments = bit(2) << 6
            | bit(1) << 5
            | bit(3) << 4
            | bit(4) << 3
            | bit(5) << 2
            | bit(6) << 1
            | bit(7);
        self.lamps
            .drive(self.now, u16::from(self.select & 0x0f), segments);
    }

    fn input(&self) -> u8 {
        let mut data = self.mux;
        if self.select & 0x10 != 0 {
            // Half a rank of the board: files a to d when bit 0 is set, else e to h.
            let rank = u32::from(self.mux >> 1 & 7) ^ 3;
            let mut squares = self.pressed.rank(rank);
            if self.mux & 1 != 0 {
                squares <<= 4;
            }
            data |= squares & 0xf0;
        } else {
            for (i, &row) in self.keys.iter().enumerate() {
                if self.mux & (0x10 << i) != 0 {
                    data |= row;
                }
                if self.mux & row != 0 {
                    data |= 0x10 << i;
                }
            }
        }
        data
    }
}

impl f8::Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        match address {
            0x0000..=0x0fff => self.rom[usize::from(address & 0x0fff)],
            0x1000..=0x10ff => self.ram[usize::from(address & 0xff)],
            _ => 0,
        }
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        if address & 0xff00 == 0x1000 {
            self.ram[usize::from(address & 0xff)] = value;
        }
    }

    fn port_read(&mut self, port: u8) -> u8 {
        match port {
            0 => self.input(),
            0x0c..=0x0f => self.timer.read(port),
            _ => 0,
        }
    }

    fn port_write(&mut self, port: u8, value: u8) {
        match port {
            0 => {
                self.mux = value;
                self.update_display();
            }
            1 => {
                self.select = !value;
                self.update_display();
            }
            0x0c..=0x0f => self.timer.write(port, value),
            _ => {}
        }
    }

    #[inline]
    fn interrupt(&mut self) -> Option<u16> {
        self.timer.acknowledge()
    }
}

impl Board for Io {
    #[inline]
    fn timer(&mut self) -> &mut Timer {
        &mut self.timer
    }

    fn set_now(&mut self, now: u64) {
        self.now = now;
    }

    fn next_event(&self) -> u64 {
        self.pressed.next_event()
    }

    fn service(&mut self, now: u64) {
        self.pressed.service(now);
    }
}

/// A Chess Partner 2000, its time counted in its own clock cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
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
    /// The machine switched on, from its set's ROM (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let io = Io {
            rom: model.image(set),
            ram: [0; 0x100],
            select: 0,
            mux: 0,
            keys: [0; 4],
            pressed: Press::default(),
            timer: Timer::new(Chip::F3853),
            lamps: Lamps::default(),
            now: 0,
        };
        Machine {
            model,
            core: Core::new(io, CLOCK),
            looked: 0,
        }
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.core.seconds()
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.run(seconds, stop)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (row, bit) = key.row_bit();
        self.core.board.keys[row & 3] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board.keys[row & 3] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Presses `square` for a moment, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let until = self.core.cycles() + PRESSED;
        self.core.board.pressed = Press {
            square: Some(square),
            until,
        };
        self.run(seconds, stop)
    }

    /// The display since the last look, left to right: 7-segment patterns (bit 0 segment a …
    /// bit 6 g).
    pub fn display(&mut self) -> [u8; 4] {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        let leds = self.core.board.lamps.take(since, now);
        let lit = fairchild::lit(&leds, 4);
        [lit[0], lit[1], lit[2], lit[3]]
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to, target};
use crate::keypad::{self, Keypad};

/// How long a finger stays on a square or a key (Ronco's interface), seconds of the machine's
/// time.
const FINGER: f64 = 1.0;

impl Machine {
    /// Sets a level, 1 to 8 (Ronco's interface): Level, its digit, Enter.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Level, FINGER, stop)?;
        self.press(Key::digit(level), FINGER, stop)?;
        self.press(Key::Enter, FINGER, stop)
    }

    /// Makes a move on the board's buttons: the piece's square, where it goes (again for a
    /// capture), a castling's rook, a pawn taken en passant.
    fn make(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(from) = m.from() else {
            return Ok(());
        };
        let to = target(position, m);
        self.press_square(from, FINGER, stop)?;
        self.press_square(to, FINGER, stop)?;
        match m {
            Move::Castle { king, rook } => {
                let side = CastlingSide::from_queen_side(rook < king);
                let rook_to = Square::from_coords(side.rook_to_file(), king.rank());
                self.press_square(rook, FINGER, stop)?;
                self.press_square(rook_to, FINGER, stop)
            }
            Move::EnPassant { from, to } => {
                self.press_square(Square::from_coords(to.file(), from.rank()), FINGER, stop)
            }
            // A capture, not a promotion's (Ronco's interface).
            _ if m.is_capture() && !m.is_promotion() => self.press_square(to, FINGER, stop),
            _ => Ok(()),
        }
    }
}

impl Keypad for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The piece's square in the first two digits, the square it goes to in the last two
    /// (Ronco's interface).
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let d = self.display();
        let from = keypad::square_shown(d[0], d[1])?;
        let to = keypad::square_shown(d[2], d[3])?;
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
    /// The move made on the board, then Enter. The machine is not told an underpromotion.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Crashed);
        }
        self.make(position, m, stop)?;
        self.press(Key::Enter, FINGER, stop)
    }

    /// Enter: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Enter, FINGER, stop)
    }

    /// The move the display shows, made on the board.
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let Shown { m, at } = keypad::answer(self, position, longest, stop)?;
        self.make(position, m, stop).ok()?;
        Some(Shown { m, at })
    }
}

/// The machine switched on, its game new at `level` (Ronco's interface).
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    m.press(Key::NewGame, FINGER, stop)?;
    m.set_level(level, stop)?;
    Ok(m)
}

/// A level, 1 to 8.
fn level_number(level: &str) -> Option<u8> {
    let n: u8 = level.trim().parse().ok()?;
    (1..=8).contains(&n).then_some(n)
}

/// The Chess Partner 2000 playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct ChessPartner {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl ChessPartner {
    /// The machine from its set's ROM (`rom::load_set`), at `level`, `1` to `8` (`1` if it is
    /// not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> ChessPartner {
        ChessPartner {
            model,
            fresh: Machine::new(model, set),
            level: level_number(level).unwrap_or(1),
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

impl Engine for ChessPartner {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `1` to `8`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(n) = level_number(value)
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
