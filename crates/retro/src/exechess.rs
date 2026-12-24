//! SciSys's Executive Chess (1981), on a Fairchild 3870: a pocket machine whose LCD shows the
//! whole board, played with a cursor. The hardware follows MAME's driver
//! (`src/mame/saitek/exechess.cpp`, BSD-3-Clause, copyright hap, thanks to Sean Riddle) and its
//! LCD drivers (`src/devices/video/hlcd0538.cpp`, BSD-3-Clause, copyright hap):
//!
//! - the 3870 at 2.25 MHz, its 4 KB of ROM and its timer; 1 KB of RAM behind ports 0 and 1 (the
//!   address, bit 2 of port 1 enabling it) and port A (the data);
//! - an HLCD0538 (8 rows, 26 columns) and an HLCD0539 (34 columns) fed a bit each from port A
//!   while the RAM is not enabled; the 0538's oscillator (310 Hz) latches both at each period
//!   and interrupts the CPU (the external interrupt of its timer chip), the program's time base;
//! - Enter on port 1, the d-pad (8 ways), New Game and 2nd F on port B.
//!
//! The LCD shows each square's piece, white or black. A move is entered with the cursor, from
//! its corner (a1, a8 when the machine plays White): to the piece, Enter, to where it goes,
//! Enter; the machine's own is the move that turns the board as it was into the board the LCD
//! shows once it no longer computes, its promotion's piece read on its square (Ronco's
//! interface). A castling is entered as the king's move, an en passant as the pawn's; the
//! player's promotion is a queen.
//!
//! The ROM is the user's own (`engines/retro/exechess.zip` on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Bitboard, Color, File, Rank, Role, Square};

use crate::cpu::f8::{self, Chip, Timer};
use crate::fairchild::{self, Board, Core};
pub use crate::follow::Halt;

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    ExecutiveChess,
}

/// The CPU clock: 2.25 MHz.
pub const CLOCK: u64 = 2_250_000;
/// The LCD's oscillator: it latches the LCD and interrupts `LCD_HZ` times a second.
const LCD_HZ: u64 = 310;

impl Model {
    pub const ALL: [Model; 1] = [Model::ExecutiveChess];

    /// The MAME set, the name on the card (`exechess.zip`).
    pub fn set(self) -> &'static str {
        "exechess"
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        "Executive Chess 1981"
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

/// The keys: Enter, New Game, 2nd F and the d-pad's eight ways.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Enter,
    NewGame,
    SecondF,
    Left,
    Up,
    Right,
    Down,
    /// Up and left (with 2nd F, Level).
    UpLeft,
    UpRight,
    DownLeft,
    /// Down and right (with 2nd F, Multi Move).
    DownRight,
}

impl Key {
    /// Its bits on port 1 (Enter) and port B (the others; a diagonal is two directions).
    fn bits(self) -> (u8, u8) {
        const LEFT: u8 = 0x01;
        const UP: u8 = 0x02;
        const RIGHT: u8 = 0x04;
        const DOWN: u8 = 0x08;
        match self {
            Key::Enter => (0x08, 0),
            Key::NewGame => (0, 0x40),
            Key::SecondF => (0, 0x80),
            Key::Left => (0, LEFT),
            Key::Up => (0, UP),
            Key::Right => (0, RIGHT),
            Key::Down => (0, DOWN),
            Key::UpLeft => (0, UP | LEFT),
            Key::UpRight => (0, UP | RIGHT),
            Key::DownLeft => (0, DOWN | LEFT),
            Key::DownRight => (0, DOWN | RIGHT),
        }
    }
}

/// The LCD's segments: 8 rows (commons) by 60 columns, and how many frames each was on since
/// the last look.
#[derive(Clone, Debug)]
struct Lcd {
    /// The 0538's and the 0539's shift registers (34 bits).
    shift: [u64; 2],
    /// The oscillator's level.
    level: bool,
    /// The next change of the oscillator's level, and the fraction of a cycle carried.
    next: u64,
    carried: u64,
    /// The rows and columns latched.
    rows: u8,
    columns: u64,
    frames: u32,
    on: [[u16; 64]; 8],
}

impl Lcd {
    fn new() -> Lcd {
        Lcd {
            shift: [0; 2],
            level: false,
            next: CLOCK / (2 * LCD_HZ),
            carried: CLOCK % (2 * LCD_HZ),
            rows: 0,
            columns: 0,
            frames: 0,
            on: [[0; 64]; 8],
        }
    }

    /// The oscillator changes level; on its rising edge, the shift registers are latched.
    fn toggle(&mut self) {
        self.level = !self.level;
        let half = 2 * LCD_HZ;
        self.next += CLOCK / half;
        self.carried += CLOCK % half;
        if self.carried >= half {
            self.carried -= half;
            self.next += 1;
        }
        if !self.level {
            return;
        }
        let [a, b] = std::mem::take(&mut self.shift);
        self.rows = a as u8;
        self.columns = (b << 26 | a >> 8) & ((1 << 60) - 1);
        self.frames = self.frames.saturating_add(1);
        let mut rows = self.rows;
        while rows != 0 {
            let row = rows.trailing_zeros() as usize & 7;
            rows &= rows - 1;
            let mut columns = self.columns;
            while columns != 0 {
                let column = columns.trailing_zeros() as usize & 63;
                columns &= columns - 1;
                self.on[row][column] = self.on[row][column].saturating_add(1);
            }
        }
    }

    /// A data bit each for the two drivers, clocked in.
    #[inline]
    fn shift_in(&mut self, data: u8) {
        const MASK: u64 = 0x3_ffff_ffff;
        self.shift[0] = (self.shift[0] << 1 | u64::from(data >> 4 & 1)) & MASK;
        self.shift[1] = (self.shift[1] << 1 | u64::from(data & 1)) & MASK;
    }
}

/// Everything the CPU sees: memory, the ports, the timer, the LCD.
#[derive(Clone)]
struct Io {
    rom: Arc<[u8; 0x1000]>,
    ram: [u8; 0x400],
    /// Ports 0 and 1: the RAM's address, its enable (port 1's bit 2).
    ram_address: [u8; 2],
    /// Enter (port 1) and the other keys (port B).
    keys: (u8, u8),
    timer: Timer,
    lcd: Lcd,
}

impl Io {
    #[inline]
    fn ram_enabled(&self) -> bool {
        self.ram_address[1] & 4 != 0
    }

    #[inline]
    fn address(&self) -> usize {
        (usize::from(self.ram_address[1]) << 8 | usize::from(self.ram_address[0])) & 0x3ff
    }
}

impl f8::Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        self.rom[usize::from(address & 0x0fff)]
    }

    #[inline]
    fn write(&mut self, _address: u16, _value: u8) {}

    fn port_read(&mut self, port: u8) -> u8 {
        match port {
            0 => self.ram_address[0],
            1 => self.ram_address[1] | self.keys.0,
            4 => {
                if self.ram_enabled() {
                    self.ram[self.address()]
                } else {
                    0
                }
            }
            5 => self.keys.1,
            6 | 7 => self.timer.read(port),
            _ => 0,
        }
    }

    fn port_write(&mut self, port: u8, value: u8) {
        match port {
            0 | 1 => self.ram_address[usize::from(port)] = value,
            4 => {
                if self.ram_enabled() {
                    let address = self.address();
                    self.ram[address] = value;
                } else {
                    self.lcd.shift_in(value);
                }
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

    fn next_event(&self) -> u64 {
        self.lcd.next
    }

    /// The LCD's oscillator: the external interrupt is its level inverted (a request as it
    /// falls).
    fn service(&mut self, now: u64) {
        while now >= self.lcd.next {
            self.lcd.toggle();
            self.timer.set_external_interrupt(!self.lcd.level);
        }
    }
}

/// The LCD over a look: the share of frames each segment was on.
#[derive(Clone, Debug)]
pub struct Screen {
    frames: u32,
    on: [[u16; 64]; 8],
}

/// The row of each file's squares (Ronco's interface), and the columns of a white piece and of
/// a black piece on each rank.
const FILE_ROW: [usize; 8] = [1, 4, 0, 5, 2, 6, 3, 7];
const WHITE: [usize; 8] = [13, 9, 16, 6, 19, 3, 22, 0];
const BLACK: [usize; 8] = [35, 27, 31, 57, 54, 52, 49, 47];
/// The "computing" segment.
const COMPUTING: (usize, usize) = (3, 12);

impl Screen {
    /// The share of the look segment `column` of `row` was on.
    pub fn segment(&self, row: usize, column: usize) -> f32 {
        if self.frames == 0 {
            return 0.0;
        }
        f32::from(self.on[row & 7][column & 63]) / self.frames as f32
    }

    fn lit(&self, row: usize, column: usize) -> bool {
        self.segment(row, column) >= 0.05
    }

    /// The piece's colour shown on `square`, if any.
    pub fn piece(&self, square: Square) -> Option<Color> {
        let row = FILE_ROW[square.file() as usize];
        let rank = square.rank() as usize;
        if self.lit(row, BLACK[rank]) {
            Some(Color::Black)
        } else if self.lit(row, WHITE[rank]) {
            Some(Color::White)
        } else {
            None
        }
    }

    /// The piece shown on `square` of the first or the last rank, by its kind (Ronco's
    /// interface reads a promotion so).
    pub fn piece_on_back_rank(&self, square: Square) -> Option<Role> {
        let row = FILE_ROW[square.file() as usize];
        let columns: [(Role, usize); 4] = match square.rank() {
            Rank::First => [
                (Role::Queen, 33),
                (Role::Rook, 10),
                (Role::Bishop, 14),
                (Role::Knight, 34),
            ],
            Rank::Eighth => [
                (Role::Queen, 46),
                (Role::Rook, 24),
                (Role::Bishop, 25),
                (Role::Knight, 45),
            ],
            _ => return None,
        };
        columns
            .into_iter()
            .find(|&(_, column)| self.lit(row, column))
            .map(|(role, _)| role)
    }

    /// The machine computes.
    pub fn computing(&self) -> bool {
        self.lit(COMPUTING.0, COMPUTING.1)
    }

    /// The level shown: the black pieces shown on the a-file (Ronco's interface).
    pub fn level(&self) -> usize {
        BLACK.iter().filter(|&&c| self.lit(FILE_ROW[0], c)).count()
    }

    /// The board shown: the squares of the white pieces, of the black ones.
    pub fn board(&self) -> (Bitboard, Bitboard) {
        let mut white = Bitboard::EMPTY;
        let mut black = Bitboard::EMPTY;
        for square in Square::ALL {
            match self.piece(square) {
                Some(Color::White) => white.add(square),
                Some(Color::Black) => black.add(square),
                None => {}
            }
        }
        (white, black)
    }
}

/// An Executive Chess, its time counted in its own clock cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
    /// The corner the cursor starts each move from.
    home: Square,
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
            ram: [0; 0x400],
            ram_address: [0; 2],
            keys: (0, 0),
            timer: Timer::new(Chip::F38T56 { vector: 0x20 }),
            lcd: Lcd::new(),
        };
        Machine {
            model,
            core: Core::new(io, CLOCK),
            home: Square::A1,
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
        let (enter, others) = key.bits();
        let keys = &mut self.core.board.keys;
        keys.0 |= enter;
        keys.1 |= others;
        self.run(seconds * 2.0 / 3.0, stop)?;
        let keys = &mut self.core.board.keys;
        keys.0 &= !enter;
        keys.1 &= !others;
        self.run(seconds / 3.0, stop)
    }

    /// The LCD since the last look.
    pub fn screen(&mut self) -> Screen {
        let lcd = &mut self.core.board.lcd;
        let screen = Screen {
            frames: lcd.frames,
            on: lcd.on,
        };
        lcd.frames = 0;
        lcd.on = [[0; 64]; 8];
        screen
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position};

use crate::follow::{Clocked, Follower, Hands, Shown, target};
use crate::keypad::{self, Keypad};

/// How long a finger stays on a key (Ronco's interface), seconds of the machine's time.
const FINGER: f64 = 0.5;

/// The steps from `from` to `to` on a board that wraps around (-4 to 4).
fn steps(from: u32, to: u32) -> i32 {
    let mut k = to as i32 - from as i32;
    if k > 4 {
        k -= 8;
    } else if k < -4 {
        k += 8;
    }
    k
}

impl Machine {
    /// Sets a level, 1 to 8, as Ronco's interface does: 2nd F, Level (up and left), the level
    /// shown read on the LCD, Up or Down to the level wanted, Enter.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::SecondF, FINGER, stop)?;
        self.press(Key::UpLeft, FINGER, stop)?;
        self.screen();
        self.run(1.0, stop)?;
        let shown = self.screen().level() as i32;
        let k = steps(shown as u32, u32::from(level.clamp(1, 8)));
        for _ in 0..k.abs() {
            self.press(if k > 0 { Key::Up } else { Key::Down }, FINGER, stop)?;
        }
        self.press(Key::Enter, FINGER, stop)
    }

    /// Moves the cursor from `from` to `to`, then Enter.
    fn point(&mut self, from: Square, to: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let k = steps(u32::from(from.file()), u32::from(to.file()));
        for _ in 0..k.abs() {
            self.press(if k > 0 { Key::Right } else { Key::Left }, FINGER, stop)?;
        }
        let k = steps(u32::from(from.rank()), u32::from(to.rank()));
        for _ in 0..k.abs() {
            self.press(if k > 0 { Key::Up } else { Key::Down }, FINGER, stop)?;
        }
        self.press(Key::Enter, FINGER, stop)
    }
}

impl Keypad for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The legal move that leaves the board the LCD shows, once the machine no longer computes.
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let screen = self.screen();
        if screen.computing() {
            return None;
        }
        let (white, black) = screen.board();
        let mut found = position.legal_moves().into_iter().filter(|&m| {
            let mut after = position.clone();
            after.play_unchecked(m);
            let board = after.board();
            board.white() == white && board.black() == black
        });
        let m = found.next()?;
        // A promotion: the piece shown on its square, else a queen.
        Some(match m {
            Move::Normal {
                promotion: Some(_), ..
            } => {
                let role = screen.piece_on_back_rank(m.to());
                crate::follow::move_from_to(position, m.from()?, m.to(), role)?
            }
            _ => m,
        })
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
    /// The cursor to the piece, Enter, to where it goes, Enter (a castling's king). The machine
    /// is not told an underpromotion.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Crashed);
        }
        let Some(from) = m.from() else {
            return Ok(());
        };
        let to = target(position, m);
        let home = self.home;
        self.point(home, from, stop)?;
        self.point(from, to, stop)?;
        self.run(1.0, stop)
    }

    /// 2nd F, Move (up): the machine plays White; the cursor then starts from a8.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.home = Square::from_coords(File::A, Rank::Eighth);
        self.press(Key::SecondF, FINGER, stop)?;
        self.press(Key::Up, FINGER, stop)
    }

    /// The move shown, once the LCD has stopped flashing it (a key pressed while it flashes is
    /// lost).
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let Shown { m, at } = keypad::answer(self, position, longest, stop)?;
        let mut after = position.clone();
        after.play_unchecked(m);
        let shown = (after.board().white(), after.board().black());
        let mut steady = 0;
        for _ in 0..240 {
            self.run(keypad::LOOK, stop).ok()?;
            steady = if self.screen().board() == shown {
                steady + 1
            } else {
                0
            };
            if steady >= 8 {
                break;
            }
        }
        Some(Shown { m, at })
    }
}

/// The machine switched on and set to `level` (Ronco's interface).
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

/// The Executive Chess playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct ExecutiveChess {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl ExecutiveChess {
    /// The machine from its set's ROM (`rom::load_set`), at `level`, `1` to `8` (`1` if it is
    /// not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> ExecutiveChess {
        ExecutiveChess {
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

impl Engine for ExecutiveChess {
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
