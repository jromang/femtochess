//! Tryom's Electronic Chess (1981), on a Fairchild 3870, played by its keys alone. The hardware
//! follows MAME's driver (`src/mame/tryom/chess.cpp`, BSD-3-Clause, copyright hap, thanks to
//! Sean Riddle):
//!
//! - the 3870 at 2.25 MHz, its 2 KB of ROM and its timer (it interrupts);
//! - 256 × 4 bits of RAM behind port 1 (the address) and port A (the data, when port 0's bit 6
//!   enables it);
//! - a 6-digit display, its digits selected by port 0 (active low), its segments by port B;
//!   21 keys in five rows selected by port 0 too, read on port 0's bit 7 and port A's upper
//!   nibble.
//!
//! The user interface resembles CompuChess's: a level at the `L` prompt, a new game at `bP`, an
//! opening book (one drawn at random) at `0`. A move is typed as its squares (a letter, then a
//! digit, twice), then PLY; a castling as the king's move, XMV, the rook's, XMV, PLY; a pawn
//! taken en passant by moving the pawn onto it, XMV, then on; a promotion's piece entered with
//! EP (Ronco's interface). The machine shows its own move on the display (a castling as `0-0`,
//! with a `0` for the queen's side).
//!
//! The ROM is the user's own (`engines/retro/tchess.zip` on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{CastlingSide, Color, Role, Square};

use crate::cpu::f8::{self, Chip, Timer};
use crate::fairchild::{self, Board, Core};
pub use crate::follow::Halt;
use crate::r65c02::Lamps;

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Tryom,
}

/// The CPU clock: 2.25 MHz.
pub const CLOCK: u64 = 2_250_000;

impl Model {
    pub const ALL: [Model; 1] = [Model::Tryom];

    /// The MAME set, the name on the card (`tchess.zip`).
    pub fn set(self) -> &'static str {
        "tchess"
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        "Electronic Chess 1981"
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The 2 KB of ROM, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x800]> {
        fairchild::image(&[(0, set)])
    }
}

/// The keys, as MAME's `IN.0` to `IN.4`. The letters are also the white pieces, the digits the
/// black ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Extra move: the move typed is only part of the move.
    Xmv,
    /// Find piece.
    Fp,
    /// Enter piece.
    Ep,
    /// Play.
    Ply,
    /// Reset.
    Rst,
    /// A, White King.
    A,
    /// B, White Queen.
    B,
    /// C, White Bishop.
    C,
    /// D, White Knight.
    D,
    /// White side.
    Wsd,
    /// E, White Rook.
    E,
    /// F, White Pawn.
    F,
    G,
    H,
    /// Black side.
    Bsd,
    /// 1, Black King.
    One,
    /// 2, Black Queen.
    Two,
    /// 3, Black Bishop.
    Three,
    /// 4, Black Knight.
    Four,
    /// Clear entry.
    Ce,
    /// 5, Black Rook.
    Five,
    /// 6, Black Pawn.
    Six,
    Seven,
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
    const DIGITS: [Key; 8] = [
        Key::One,
        Key::Two,
        Key::Three,
        Key::Four,
        Key::Five,
        Key::Six,
        Key::Seven,
        Key::Eight,
    ];

    /// The key of a digit, 1 to 8.
    pub fn digit(n: u8) -> Key {
        Key::DIGITS[usize::from(n.clamp(1, 8) - 1)]
    }

    fn row_bit(self) -> (usize, u8) {
        const ROWS: [[Option<Key>; 5]; 5] = [
            [
                None,
                Some(Key::Xmv),
                Some(Key::Fp),
                Some(Key::Ep),
                Some(Key::Ply),
            ],
            [
                Some(Key::Rst),
                Some(Key::A),
                Some(Key::B),
                Some(Key::C),
                Some(Key::D),
            ],
            [
                Some(Key::Wsd),
                Some(Key::E),
                Some(Key::F),
                Some(Key::G),
                Some(Key::H),
            ],
            [
                Some(Key::Bsd),
                Some(Key::One),
                Some(Key::Two),
                Some(Key::Three),
                Some(Key::Four),
            ],
            [
                Some(Key::Ce),
                Some(Key::Five),
                Some(Key::Six),
                Some(Key::Seven),
                Some(Key::Eight),
            ],
        ];
        for (row, keys) in ROWS.iter().enumerate() {
            if let Some(bit) = keys.iter().position(|&k| k == Some(self)) {
                return (row, 1 << bit);
            }
        }
        (0, 0)
    }

    /// The key of a piece: a letter for White's, a digit for Black's.
    fn piece(color: Color, role: Role) -> Key {
        match (color, role) {
            (Color::White, Role::King) => Key::A,
            (Color::White, Role::Queen) => Key::B,
            (Color::White, Role::Bishop) => Key::C,
            (Color::White, Role::Knight) => Key::D,
            (Color::White, Role::Rook) => Key::E,
            (Color::White, Role::Pawn) => Key::F,
            (Color::Black, Role::King) => Key::One,
            (Color::Black, Role::Queen) => Key::Two,
            (Color::Black, Role::Bishop) => Key::Three,
            (Color::Black, Role::Knight) => Key::Four,
            (Color::Black, Role::Rook) => Key::Five,
            (Color::Black, Role::Pawn) => Key::Six,
        }
    }
}

/// Everything the CPU sees: memory, the ports, the timer.
#[derive(Clone)]
struct Io {
    rom: Arc<[u8; 0x800]>,
    /// 4 bits a byte.
    ram: [u8; 0x100],
    ram_address: u8,
    /// Port A as last written.
    ram_data: u8,
    /// Port 0: the digits (active low), the key rows, the RAM's enable (bit 6).
    mux: u8,
    /// Port B as last written.
    digit_data: u8,
    keys: [u8; 5],
    timer: Timer,
    lamps: Lamps,
    now: u64,
}

impl Io {
    /// The keys of the rows selected.
    fn inputs(&self) -> u8 {
        let mut data = 0;
        for (i, &row) in self.keys.iter().enumerate() {
            if self.mux & (1 << i) != 0 {
                data |= row;
            }
        }
        data
    }

    fn update_display(&mut self) {
        let d = !self.digit_data;
        let bit = |n: u8| (d >> n) & 1;
        // bitswap<7>(~data, 0,1,5,4,6,2,3)
        let segments = bit(0) << 6
            | bit(1) << 5
            | bit(5) << 4
            | bit(4) << 3
            | bit(6) << 2
            | bit(2) << 1
            | bit(3);
        self.lamps
            .drive(self.now, u16::from(!self.mux & 0x3f), segments);
    }
}

impl f8::Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        self.rom[usize::from(address & 0x7ff)]
    }

    #[inline]
    fn write(&mut self, _address: u16, _value: u8) {}

    fn port_read(&mut self, port: u8) -> u8 {
        match port {
            0 => (self.inputs() << 3 & 0x80) | self.mux,
            1 => self.ram_address,
            4 => {
                let mut data = self.inputs();
                if self.mux & 0x40 != 0 {
                    data |= self.ram[usize::from(self.ram_address)];
                }
                data << 4 | self.ram_data
            }
            5 => self.digit_data,
            6 | 7 => self.timer.read(port),
            _ => 0,
        }
    }

    fn port_write(&mut self, port: u8, value: u8) {
        match port {
            0 => {
                self.mux = value;
                self.update_display();
            }
            1 => self.ram_address = value,
            4 => {
                if self.mux & 0x40 != 0 {
                    self.ram[usize::from(self.ram_address)] = value & 0x0f;
                }
                self.ram_data = value;
            }
            5 => {
                self.digit_data = value;
                self.update_display();
            }
            6 | 7 => self.timer.write(port, value),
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

/// An Electronic Chess, its time counted in its own clock cycles.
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
            ram_address: 0,
            ram_data: 0,
            mux: 0,
            digit_data: 0,
            keys: [0; 5],
            timer: Timer::new(Chip::F38T56 { vector: 0x20 }),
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
        self.core.board.keys[row % 5] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board.keys[row % 5] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// The display since the last look, left to right: 7-segment patterns (bit 0 segment a …
    /// bit 6 g).
    pub fn display(&mut self) -> [u8; 6] {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        let leds = self.core.board.lamps.take(since, now);
        let lit = fairchild::lit(&leds, 6);
        [lit[0], lit[1], lit[2], lit[3], lit[4], lit[5]]
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};
use crate::keypad::{self, Keypad};

/// How long a finger stays on a key (Ronco's interface), seconds of the machine's time.
const FINGER: f64 = 0.5;
/// `0-0` and the queen's side's `0` (a blank for the king's side), the machine's castling.
const CASTLES: [u8; 3] = [0x3f, 0x40, 0x3f];
const QUEENSIDE: u8 = 0x3f;
const KINGSIDE: u8 = 0x00;

impl Machine {
    /// Sets a level, 1 to 8, and starts a new game with an opening book drawn at random
    /// (Ronco's interface): RST, the level's digit, A (a new game), 5 (a book at random).
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Rst, FINGER, stop)?;
        self.press(Key::digit(level), FINGER, stop)?;
        self.press(Key::A, FINGER, stop)?;
        self.press(Key::Five, FINGER, stop)
    }

    /// Types a square: its file's key, its rank's.
    fn type_square(&mut self, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::FILES[square.file() as usize], FINGER, stop)?;
        self.press(Key::digit(square.rank() as u8 + 1), FINGER, stop)
    }

    /// Types a move of a piece from `from` to `to`, then `then` (PLY or XMV).
    fn type_move(
        &mut self,
        from: Square,
        to: Square,
        then: Key,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.type_square(from, stop)?;
        self.type_square(to, stop)?;
        self.press(then, FINGER, stop)
    }
}

impl Keypad for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The piece's square in the third and fourth digits, the square it goes to in the fifth
    /// and sixth; a castling as `0-0` (Ronco's interface).
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let d = self.display().map(|s| s & 0x7f);
        if d[..3] == CASTLES {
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
        let from = keypad::square_shown(d[2], d[3])?;
        let to = keypad::square_shown(d[4], d[5])?;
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
    /// The move's squares, then PLY; a castling's king, then its rook, a pawn taken en passant
    /// first, a promotion's piece entered (Ronco's interface).
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match m {
            Move::Castle { king, rook } => {
                let side = CastlingSide::from_queen_side(rook < king);
                let back = king.rank();
                let king_to = Square::from_coords(side.king_to_file(), back);
                let rook_to = Square::from_coords(side.rook_to_file(), back);
                self.type_move(king, king_to, Key::Xmv, stop)?;
                self.type_move(rook, rook_to, Key::Xmv, stop)?;
                self.press(Key::Ply, FINGER, stop)
            }
            Move::EnPassant { from, to } => {
                let taken = Square::from_coords(to.file(), from.rank());
                self.type_move(from, taken, Key::Xmv, stop)?;
                self.type_move(taken, to, Key::Ply, stop)
            }
            Move::Normal {
                from,
                to,
                promotion: Some(role),
                ..
            } => {
                self.type_move(from, to, Key::Xmv, stop)?;
                self.press(Key::Ep, FINGER, stop)?;
                self.press(Key::piece(position.turn(), role), FINGER, stop)?;
                self.type_square(to, stop)?;
                self.press(Key::Ply, FINGER, stop)
            }
            Move::Normal { from, to, .. } => self.type_move(from, to, Key::Ply, stop),
            Move::Put { .. } => Ok(()),
        }
    }

    /// WSD (the machine plays White), PLY.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Wsd, FINGER, stop)?;
        self.press(Key::Ply, FINGER, stop)?;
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
    m.run(0.5, stop)?;
    Ok(m)
}

/// A level, 1 to 8.
fn level_number(level: &str) -> Option<u8> {
    let n: u8 = level.trim().parse().ok()?;
    (1..=8).contains(&n).then_some(n)
}

/// The Electronic Chess playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Tryom {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl Tryom {
    /// The machine from its set's ROM (`rom::load_set`), at `level`, `1` to `8` (`1` if it is
    /// not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> Tryom {
        Tryom {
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

impl Engine for Tryom {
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
