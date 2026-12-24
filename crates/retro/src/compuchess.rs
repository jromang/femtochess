//! DataCash's CompuChess (1977) and its Second Edition (1978), Novag's MK I (1978, the same
//! program) and Conic's Computer Chess (1979, the Second Edition reworked), on a Fairchild F8,
//! played by their keys alone. The hardware follows MAME's driver
//! (`src/mame/chess/compuchess.cpp`, BSD-3-Clause, copyright Peter Trauner, Wilbert Pol, hap,
//! thanks to Sean Riddle and Berger):
//!
//! - a 3850 CPU and a 3853 memory interface (its timer interrupts): CompuChess at 2 MHz, the
//!   Second Edition at 3.58 MHz, MK I at 2.25 MHz, Conic's at 2 MHz;
//! - the 2 KB ROM at 0, 256 bytes of RAM at `$0800` (Conic's at `$1800`);
//! - a 4-digit 7-segment display, its digits selected by port 1 (active low), its segments by
//!   port 0 (Conic's swaps them); 16 keys in a 4 × 4 matrix, read back through the same two
//!   ports.
//!
//! The machine always plays the upper side of its board: when it plays White, the board is
//! upside down for it (Ronco's interface): ranks are typed and read turned over. A move is typed
//! as its squares (a letter, then a digit, twice), then Play (Conic: GO); a castling as the
//! rook's move, MD (more data), the king's, Play; a pawn taken en passant is removed by moving
//! the empty square onto it; a promotion's piece is entered with EP (enter piece). The machine
//! shows its own move on the display (a castling as `0-0A` or `0-0H`, Conic `C--A`, `C--H`).
//!
//! The ROMs are the user's own (`engines/retro/cmpchess.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{CastlingSide, Rank, Role, Square};

use crate::cpu::f8::{self, Chip, Timer};
use crate::fairchild::{self, Board, Core};
pub use crate::follow::Halt;
use crate::r65c02::Lamps;

/// The machines of this family, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    CompuChess,
    SecondEdition,
    Mk1,
    Conic,
}

impl Model {
    pub const ALL: [Model; 4] = [
        Model::CompuChess,
        Model::SecondEdition,
        Model::Mk1,
        Model::Conic,
    ];

    /// The MAME set, the name on the card (`cmpchess.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::CompuChess => "cmpchess",
            Model::SecondEdition => "cmpchess2",
            Model::Mk1 => "ccmk1",
            Model::Conic => "cncchess",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::CompuChess => "CompuChess 1977",
            Model::SecondEdition => "CompuChess Second Edition 1978",
            Model::Mk1 => "MK I 1978",
            Model::Conic => "Computer Chess 1979",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The CPU clock, in Hz.
    pub fn clock(self) -> u64 {
        match self {
            Model::CompuChess | Model::Conic => 2_000_000,
            Model::SecondEdition => 3_579_545,
            Model::Mk1 => 2_250_000,
        }
    }

    /// The 2 KB of ROM, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x800]> {
        fairchild::image(&[(0, set)])
    }

    fn conic(self) -> bool {
        self == Model::Conic
    }
}

/// The keys: a file or a rank each, some also a piece or a command. MK I's names (CompuChess's);
/// Conic's keys are the same, in another place, some with other names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A, White King (Conic: White Pawn).
    A,
    /// B, White Queen (Conic: White Rook).
    B,
    /// C, White Bishop (Conic: White Knight).
    C,
    /// D, Play (Conic: White Bishop).
    D,
    /// E, White Knight (Conic: White Queen).
    E,
    /// F, White Rook (Conic: White King).
    F,
    /// G, White Pawn (Conic: MD, more data).
    G,
    /// H, MD, more data (Conic: GO).
    H,
    /// 1, Black King (Conic: Black Pawn).
    One,
    /// 2, Black Queen (Conic: Black Rook).
    Two,
    /// 3, Black Bishop (Conic: Black Knight).
    Three,
    /// 4, FP, find piece (Conic: Black Bishop).
    Four,
    /// 5, Black Knight (Conic: Black Queen).
    Five,
    /// 6, Black Rook (Conic: Black King).
    Six,
    /// 7, Black Pawn (Conic: SP, search piece).
    Seven,
    /// 8, EP, enter piece (Conic: IP, insert piece).
    Eight,
}

impl Key {
    const FILES: [Key; 8] = [
        Key::A,
        Key::B,
        Key::C,
        Key::D,
        Key::E,
        Key::F,
        Key::G,
        Key::H,
    ];
    const RANKS: [Key; 8] = [
        Key::One,
        Key::Two,
        Key::Three,
        Key::Four,
        Key::Five,
        Key::Six,
        Key::Seven,
        Key::Eight,
    ];

    /// The key of a level, 1 to 8.
    pub fn level(n: u8) -> Key {
        Key::RANKS[usize::from(n.clamp(1, 8) - 1)]
    }

    /// Its row of the key matrix (MAME's `IN.0` to `IN.3`) and its bit there.
    fn row_bit(self, model: Model) -> (usize, u8) {
        let index = Key::FILES
            .iter()
            .chain(&Key::RANKS)
            .position(|&k| k == self)
            .unwrap_or(0);
        // Each row holds four keys, A to D, E to H, 1 to 4, 5 to 8, the first at bit 3.
        let row = index / 4;
        let bit = 0x08 >> (index % 4);
        // Conic's letters are on rows 2 and 3, its digits on 0 and 1.
        let row = if model.conic() { row ^ 2 } else { row };
        (row, bit)
    }
}

/// The commands, on the keys of each machine.
impl Model {
    /// Play (Conic: GO): the move typed is played, or the machine moves.
    fn play(self) -> Key {
        if self.conic() { Key::H } else { Key::D }
    }

    /// MD, more data: the move typed is only half of the move.
    fn more(self) -> Key {
        if self.conic() { Key::G } else { Key::H }
    }

    /// FP, find piece (Conic: SP, search piece).
    fn find_piece(self) -> Key {
        if self.conic() { Key::Seven } else { Key::Four }
    }

    /// EP, enter piece (Conic: IP, insert piece).
    fn enter_piece(self) -> Key {
        Key::Eight
    }

    /// A new game at the `bP` prompt (Conic: F).
    fn new_game(self) -> Key {
        if self.conic() { Key::F } else { Key::A }
    }

    /// The key of a white piece (the player's, for the machine always plays Black).
    fn white_piece(self, role: Role) -> Key {
        match (self.conic(), role) {
            (false, Role::Queen) => Key::B,
            (false, Role::Rook) => Key::F,
            (false, Role::Bishop) => Key::C,
            (false, _) => Key::E,
            (true, Role::Queen) => Key::E,
            (true, Role::Rook) => Key::B,
            (true, Role::Bishop) => Key::D,
            (true, _) => Key::C,
        }
    }
}

/// Everything the CPU sees: memory, the ports, the timer.
#[derive(Clone)]
struct Io {
    conic: bool,
    rom: Arc<[u8; 0x800]>,
    ram: [u8; 0x100],
    /// The key matrix's lines driven (the last write to either port, as MAME has it).
    mux: u8,
    /// The digits lit, a bit each.
    digits: u8,
    /// The segments' byte.
    data: u8,
    keys: [u8; 4],
    timer: Timer,
    lamps: Lamps,
    now: u64,
}

impl Io {
    /// The keys pressed on the lines driven: lines 0 to 3 drive the rows, read back on 4 to 7;
    /// lines 4 to 7 drive the columns, read back on 0 to 3 (MAME's `input_r`).
    fn input(&self) -> u8 {
        let mut data = self.mux;
        for (i, &row) in self.keys.iter().enumerate() {
            if self.mux & (row << 4) != 0 {
                data |= 1 << i;
            }
            if self.mux & (1 << i) != 0 {
                data |= row << 4;
            }
        }
        data
    }

    /// The segments shown (MAME's `update_display`): the dot alone only when no other segment
    /// is on.
    fn update_display(&mut self) {
        let d = self.data;
        let bit = |n: u8| (d >> n) & 1;
        // bitswap<8>(data, 0,2,1,3,4,5,6,7)
        let mut segments = bit(0) << 7
            | bit(2) << 6
            | bit(1) << 5
            | bit(3) << 4
            | bit(4) << 3
            | bit(5) << 2
            | bit(6) << 1
            | bit(7);
        segments &= if d == 1 { 0x80 } else { 0x7f };
        self.lamps.drive(self.now, u16::from(self.digits), segments);
    }

    fn set_digits(&mut self, value: u8) {
        self.digits = !value & 0x0f;
        self.update_display();
    }

    fn set_data(&mut self, value: u8) {
        self.data = value;
        self.update_display();
    }
}

impl f8::Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        if self.conic {
            // Above `$8000`, the beeper's trigger reads the memory below.
            let address = address & 0x7fff;
            return match address {
                0x0000..=0x07ff => self.rom[usize::from(address & 0x7ff)],
                0x1800..=0x18ff => self.ram[usize::from(address & 0xff)],
                _ => 0,
            };
        }
        let address = address & 0x0fff;
        if address < 0x0800 {
            self.rom[usize::from(address)]
        } else {
            self.ram[usize::from(address & 0xff)]
        }
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        if self.conic {
            if address & 0xff00 == 0x1800 {
                self.ram[usize::from(address & 0xff)] = value;
            }
        } else if address & 0x0fff >= 0x0800 {
            self.ram[usize::from(address & 0xff)] = value;
        }
    }

    fn port_read(&mut self, port: u8) -> u8 {
        match (self.conic, port) {
            (false, 0) | (true, 1) => self.input(),
            (true, 0) => self.data,
            (_, 0x0c..=0x0f) => self.timer.read(port),
            _ => 0,
        }
    }

    fn port_write(&mut self, port: u8, value: u8) {
        match (self.conic, port) {
            (false, 0) => {
                self.mux = value;
                self.set_data(value);
            }
            (false, 1) => self.set_digits(value),
            (true, 0) => self.set_data(value),
            (true, 1) => {
                self.mux = value;
                self.set_digits(value);
            }
            (_, 0x0c..=0x0f) => self.timer.write(port, value),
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
}

/// A CompuChess, its time counted in its own clock cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
    looked: u64,
    /// The machine plays White: the board is upside down for it.
    upside_down: bool,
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
            conic: model.conic(),
            rom: model.image(set),
            ram: [0; 0x100],
            mux: 0,
            digits: 0,
            data: 0,
            keys: [0; 4],
            timer: Timer::new(Chip::F3853),
            lamps: Lamps::default(),
            now: 0,
        };
        Machine {
            model,
            core: Core::new(io, model.clock()),
            looked: 0,
            upside_down: false,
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
        let (row, bit) = key.row_bit(self.model);
        self.core.board.keys[row & 3] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board.keys[row & 3] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Resets the machine, its RAM kept (the L/S switch on and off, Conic's Reset key) for
    /// `seconds`.
    pub fn reset(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.hold_reset(true);
        self.run(seconds / 2.0, stop)?;
        self.core.hold_reset(false);
        self.run(seconds / 2.0, stop)
    }

    /// The display since the last look, left to right: 7-segment patterns (bit 0 segment a …
    /// bit 6 g, bit 7 the dot).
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
use shakmaty::{Chess, Move, Position};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};
use crate::keypad::{self, Keypad};

/// How long a finger stays on a key (Ronco's interface), seconds of the machine's time.
const FINGER: f64 = 1.0;
/// A short press, as Ronco's interface types moves.
const TAP: f64 = 0.5;
/// `0-0` (Conic: `C--`) and the rook's file, the machine's castling.
const CASTLES: [u8; 3] = [0x3f, 0x40, 0x3f];
const CONIC_CASTLES: [u8; 3] = [0x39, 0x40, 0x40];
const QUEENSIDE: u8 = 0x77;
const KINGSIDE: u8 = 0x76;

impl Machine {
    /// The rank as the machine sees it.
    fn rank(&self, rank: Rank) -> Rank {
        if self.upside_down {
            rank.flip_vertical()
        } else {
            rank
        }
    }

    /// Types a square: its file's key, its rank's.
    fn type_square(&mut self, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::FILES[square.file() as usize], TAP, stop)?;
        let rank = self.rank(square.rank());
        self.press(Key::RANKS[rank as usize], TAP, stop)
    }

    /// Types a move of a piece from `from` to `to`, then `then` (Play or MD).
    fn type_move(
        &mut self,
        from: Square,
        to: Square,
        then: Key,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.type_square(from, stop)?;
        self.type_square(to, stop)?;
        self.press(then, TAP, stop)
    }

    /// Sets a level, 1 to 8, and starts a new game (Ronco's interface): Reset, the level's key,
    /// New Game.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.reset(2.0 * FINGER, stop)?;
        self.run(1.0, stop)?;
        self.press(Key::level(level), FINGER, stop)?;
        self.run(0.5, stop)?;
        self.press(self.model.new_game(), FINGER, stop)?;
        self.run(0.5, stop)
    }
}

impl Keypad for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The piece's square in the first two digits, the square it goes to in the last two; a
    /// castling as `0-0` and the rook's file (Ronco's interface).
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let d = self.display().map(|s| s & 0x7f);
        let castles = if self.model.conic() {
            CONIC_CASTLES
        } else {
            CASTLES
        };
        if d[..3] == castles {
            let side = match d[3] {
                QUEENSIDE => CastlingSide::QueenSide,
                KINGSIDE => CastlingSide::KingSide,
                _ => return None,
            };
            return position
                .legal_moves()
                .into_iter()
                .find(|m| m.castling_side() == Some(side));
        }
        let turn = |s: Square| Square::from_coords(s.file(), self.rank(s.rank()));
        let from = turn(keypad::square_shown(d[0], d[1])?);
        let to = turn(keypad::square_shown(d[2], d[3])?);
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
    /// The move's squares, then Play; a castling's rook first, a pawn taken en passant removed,
    /// a promotion's piece entered (Ronco's interface).
    fn play(&mut self, _position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (play, more) = (self.model.play(), self.model.more());
        match m {
            Move::Castle { king, rook } => {
                let side = CastlingSide::from_queen_side(rook < king);
                let back = king.rank();
                let rook_to = Square::from_coords(side.rook_to_file(), back);
                let king_to = Square::from_coords(side.king_to_file(), back);
                self.type_move(rook, rook_to, more, stop)?;
                if self.model.conic() {
                    // Conic's: the king beside the rook's corner, then where it goes.
                    let corner = Square::from_coords(
                        if side == CastlingSide::KingSide {
                            shakmaty::File::H
                        } else {
                            shakmaty::File::B
                        },
                        back,
                    );
                    self.type_move(king, corner, more, stop)?;
                    self.type_move(corner, king_to, play, stop)
                } else {
                    self.type_move(king, king_to, play, stop)
                }
            }
            Move::EnPassant { from, to } => {
                let taken = Square::from_coords(to.file(), from.rank());
                if self.model.conic() {
                    self.type_move(from, taken, more, stop)?;
                    self.type_move(taken, to, play, stop)
                } else {
                    self.type_move(from, to, more, stop)?;
                    // The empty square moved onto the pawn taken.
                    self.type_move(from, taken, play, stop)
                }
            }
            Move::Normal {
                from,
                to,
                promotion: Some(role),
                ..
            } => {
                self.type_move(from, to, more, stop)?;
                self.press(self.model.enter_piece(), TAP, stop)?;
                self.press(self.model.white_piece(role), TAP, stop)?;
                self.type_square(to, stop)?;
                self.press(play, TAP, stop)
            }
            Move::Normal { from, to, .. } => self.type_move(from, to, play, stop),
            Move::Put { .. } => Ok(()),
        }
    }

    /// FP, Play (Conic: SP, GO): the machine plays the side to move, White, from the top of its
    /// board.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.upside_down = true;
        self.press(self.model.find_piece(), FINGER, stop)?;
        self.press(self.model.play(), FINGER, stop)?;
        self.run(0.5, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        keypad::answer(self, position, longest, stop)
    }
}

/// The machine switched on, its game new at `level` (Ronco's interface).
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    m.set_level(level, stop)?;
    Ok(m)
}

/// A level, 1 to 8.
fn level_number(level: &str) -> Option<u8> {
    let n: u8 = level.trim().parse().ok()?;
    (1..=8).contains(&n).then_some(n)
}

/// CompuChess playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct CompuChess {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl CompuChess {
    /// The machine from its set's ROM (`rom::load_set`), at `level`, `1` to `8` (`1` if it is
    /// not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> CompuChess {
        CompuChess {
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

impl Engine for CompuChess {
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
