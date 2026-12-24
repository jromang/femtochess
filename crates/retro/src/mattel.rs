//! Mattel's Computer Chess (1980), Julio Kaplan's Teletape Productions program on a National
//! INS8050 (an Intel 8050) at 6 MHz. The hardware follows MAME's driver
//! (`src/mame/mattel/chess.cpp`, BSD-3-Clause, copyright hap, thanks to Sean Riddle):
//!
//! - the program in the CPU's 4 KB of ROM, its 256 bytes of RAM, no interrupt;
//! - P10, P15 and P16, low, select three rows of keys, read on P11–P14 and P17 (low for a key
//!   down); the moves are typed: a cursor moved over the board with four arrow keys, Move on the
//!   piece's square, Enter Move on the square it goes to;
//! - an LCD board on two HLCD 0569 drivers, fed serially from P2 (P23 and P26 select a chip, P24
//!   clocks, P25 is the data); each square's piece is five segments, its colour among them. The
//!   LCD's memory is the board: the program reads it back at power-on. The machine's move is
//!   read on it.
//!
//! The ROM is the user's own (`engines/retro/mchess.zip` on the card), never in this repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Board, Color, Role, Square};

use crate::cpu::mcs48::{self, Cpu, Part, Port};
pub use crate::follow::Halt;

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    ComputerChess,
}

/// The CPU clock: 6 MHz.
pub const CLOCK: u64 = 6_000_000;

impl Model {
    pub const ALL: [Model; 1] = [Model::ComputerChess];

    /// The MAME set, the name on the card (`mchess.zip`).
    pub fn set(self) -> &'static str {
        "mchess"
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        "Computer Chess 1980"
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The program memory (4 KB), from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x1000]> {
        crate::r65c02::image(&[(0, set)])
    }
}

/// The keys, as MAME's `IN.0` to `IN.2` ports: (row, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    PlayerPlayer,
    MachineMachine,
    PlayerMachine,
    Level,
    /// Takes the piece under the cursor; also makes the machine play the side to move.
    Move,
    Right,
    Left,
    Up,
    Down,
    EnterMove,
    EnterPosition,
    Clear,
    Color,
    TakeBack,
}

impl Key {
    fn row_bit(self) -> (usize, u8) {
        match self {
            Key::PlayerPlayer => (0, 0x02),
            Key::MachineMachine => (0, 0x04),
            Key::PlayerMachine => (0, 0x08),
            Key::Level => (0, 0x10),
            Key::Move => (1, 0x02),
            Key::Right => (1, 0x04),
            Key::Left => (1, 0x08),
            Key::Up => (1, 0x10),
            Key::Down => (1, 0x80),
            Key::EnterMove => (2, 0x02),
            Key::EnterPosition => (2, 0x04),
            Key::Clear => (2, 0x08),
            Key::Color => (2, 0x10),
            Key::TakeBack => (2, 0x80),
        }
    }
}

/// The HLCD 0569 LCD driver, as MAME has it (`hlcd0515.cpp`): a 5-bit command (a row and a read
/// or write), then 24 columns shifted in or out; a row's columns written to its memory when the
/// chip is deselected. Its eight rows of 24 segments are scanned to the LCD.
#[derive(Clone, Copy, Debug, Default)]
struct Hlcd0569 {
    cs: bool,
    clock: bool,
    data: bool,
    data_out: bool,
    count: u8,
    control: u8,
    row: u8,
    buffer: u32,
    ram: [u32; 8],
}

/// The 0569's columns.
const COLUMNS: u32 = 24;

impl Hlcd0569 {
    /// Shifts one column in (write mode) or out (read mode).
    #[inline]
    fn clock_data(&mut self, column: u32) {
        if self.control & 1 != 0 {
            self.data_out = self.buffer & 1 != 0;
            self.buffer >>= 1;
        } else {
            if column < COLUMNS {
                self.buffer >>= 1;
            }
            let last = 1 << (COLUMNS - 1);
            self.buffer = (self.buffer & !last) | if self.data { last } else { 0 };
        }
    }

    /// The command, once its five bits are in: the row, and a read loads its columns.
    fn set_control(&mut self) {
        self.row = self.control >> 2 & 7;
        if self.control & 1 != 0 {
            self.buffer = self.ram[usize::from(self.row)];
            self.clock_data(0);
        } else {
            self.buffer = 0;
        }
    }

    /// The clock pin: data shifts on its falling edge while the chip is selected (low).
    #[inline]
    fn set_clock(&mut self, high: bool) {
        if !self.cs && !high && self.clock {
            if self.count < 5 {
                self.control = self.control << 1 | u8::from(self.data);
                if self.count == 4 {
                    self.set_control();
                }
            } else {
                self.clock_data(u32::from(self.count - 5));
            }
            if u32::from(self.count) < COLUMNS + 5 {
                self.count += 1;
            }
        }
        self.clock = high;
    }

    /// The chip select pin: deselecting it ends a transfer, a write going to memory.
    #[inline]
    fn set_cs(&mut self, high: bool) {
        if high && !self.cs {
            if self.control & 1 == 0 {
                self.ram[usize::from(self.row)] = self.buffer;
            }
            self.count = 0;
            self.control = 0;
        }
        self.cs = high;
    }
}

/// Everything the CPU sees: program memory and the ports.
#[derive(Clone)]
struct Io {
    rom: Arc<[u8; 0x1000]>,
    /// The key rows selected (a bit each).
    mux: u8,
    keys: [u8; 3],
    lcd: [Hlcd0569; 2],
}

impl mcs48::Bus for Io {
    #[inline]
    fn program_read(&mut self, address: u16) -> u8 {
        self.rom[usize::from(address) & 0xfff]
    }

    #[inline]
    fn port_read(&mut self, port: Port) -> u8 {
        match port {
            Port::P1 => {
                let mut data = 0;
                for (row, keys) in self.keys.iter().enumerate() {
                    if self.mux & (1 << row) != 0 {
                        data |= keys;
                    }
                }
                !data
            }
            Port::P2 => {
                !0x84 | u8::from(self.lcd[0].data_out) << 2 | u8::from(self.lcd[1].data_out) << 7
            }
            Port::Bus => 0xff,
        }
    }

    #[inline]
    fn port_write(&mut self, port: Port, value: u8) {
        match port {
            Port::P1 => self.mux = (!value >> 4 & 6) | (!value & 1),
            Port::P2 => {
                self.lcd[0].set_cs(value & 0x08 != 0);
                self.lcd[1].set_cs(value & 0x40 != 0);
                for lcd in &mut self.lcd {
                    lcd.data = value & 0x20 != 0;
                    lcd.set_clock(value & 0x10 == 0);
                }
            }
            Port::Bus => {}
        }
    }
}

/// The longest run between two looks at the stop flag, in cycles.
const SLICE: u64 = 1 << 18;

/// The Computer Chess, its time counted in its own clock cycles.
#[derive(Clone)]
pub struct Machine {
    cpu: Cpu,
    io: Io,
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

/// The LCD's segments of a square: its chip, its row, and the column of its first segment.
fn segments(square: Square) -> (usize, usize, u32) {
    let (file, rank) = (usize::from(square.file()), u32::from(square.rank()));
    let (chip, rows) = if rank < 4 {
        (1, [0, 1, 2, 3, 7, 6, 5, 4])
    } else {
        (0, [3, 2, 1, 0, 7, 6, 5, 4])
    };
    (chip, rows[file & 7], 15 - 5 * (rank & 3))
}

/// The five segments of `square` in the LCD memory `lcd`.
fn square_segments(lcd: &[[u32; 8]; 2], square: Square) -> u8 {
    let (chip, row, first) = segments(square);
    (lcd[chip][row] >> first & 0x1f) as u8
}

/// The colour of the piece five segments show, if any (Ronco's reading: segments 1 or 4 for a
/// piece, 0 or 3 too for a black one).
fn color_of(segments: u8) -> Option<Color> {
    if segments & 0x12 == 0 {
        None
    } else if segments & 0x09 != 0 {
        Some(Color::Black)
    } else {
        Some(Color::White)
    }
}

impl Machine {
    /// The machine switched on for the first time (its LCD's memory blank: a new game), from its
    /// set's ROM (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let mut io = Io {
            rom: model.image(set),
            mux: 0,
            keys: [0; 3],
            lcd: [Hlcd0569::default(); 2],
        };
        let mut cpu = Cpu::new(Part::I8050);
        cpu.reset(&mut io);
        Machine { cpu, io }
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cpu.cycles() as f64 / CLOCK as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles() + (seconds.max(0.0) * CLOCK as f64) as u64;
        loop {
            let now = self.cpu.cycles();
            if now >= end {
                return Ok(());
            }
            let deadline = end.min(now + SLICE);
            while self.cpu.cycles() < deadline {
                self.cpu.step(&mut self.io);
            }
            if stop() {
                return Err(Halt::Stopped);
            }
        }
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (row, bit) = key.row_bit();
        self.io.keys[row % 3] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io.keys[row % 3] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// The LCD segment of `chip` (0 or 1), `row` (0 to 7) and `column` (0 to 23): MAME's output
    /// `chip.row.column`.
    pub fn segment(&self, chip: usize, row: usize, column: u32) -> bool {
        self.io.lcd[chip & 1].ram[row & 7] >> (column % COLUMNS) & 1 != 0
    }

    /// The square's five segments, as a number (bit n the segment of column `first + n`).
    fn square_segments(&self, square: Square) -> u8 {
        square_segments(&self.lcd(), square)
    }

    /// The colour of the piece the LCD shows on `square`, if any.
    pub fn shown_color(&self, square: Square) -> Option<Color> {
        color_of(self.square_segments(square))
    }

    /// The LCD's memory: its segments, a row of 24 bits each.
    fn lcd(&self) -> [[u32; 8]; 2] {
        [self.io.lcd[0].ram, self.io.lcd[1].ram]
    }

    /// The level the LCD shows: 1 and a segment for each level above.
    pub fn shown_level(&self) -> u8 {
        1 + [2, 3, 7]
            .into_iter()
            .filter(|&row| self.segment(1, row, 20))
            .count() as u8
    }

    /// The piece the program has on `square`, in its memory (Ronco's interface reads the piece
    /// of the machine's promotion there).
    fn piece_in_memory(&self, square: Square) -> Option<Role> {
        let address = 0x80 + 16 * usize::from(square.file()) + usize::from(square.rank());
        match self.cpu.ram().get(address)? & 7 {
            1 => Some(Role::Bishop),
            2 => Some(Role::Rook),
            3 => Some(Role::Queen),
            4 => Some(Role::Knight),
            _ => None,
        }
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::keypad::{self, Keypad};

/// How long a finger stays on a key (Ronco's interface).
const FINGER: f64 = 0.7;

/// A level of the table: `1` to `4`.
fn level_number(level: &str) -> Option<u8> {
    let n: u8 = level.trim().parse().ok()?;
    (1..=4).contains(&n).then_some(n)
}

/// The colours of the pieces of a board, square by square.
fn colors(board: &Board) -> [Option<Color>; 64] {
    std::array::from_fn(|i| board.color_at(Square::new(i as u32)))
}

/// How long a glance at the LCD lasts, in seconds: shorter than its pieces' flashing.
const GLIMPSE: f64 = 0.05;

/// The machine with the cursor where its player left it.
#[derive(Clone, Debug)]
pub struct Player {
    machine: Machine,
    /// Where the cursor is (Ronco's interface keeps it at the last square a move touched).
    cursor: Square,
    /// The LCD's segments lit at any glimpse since the last look, and at every glimpse.
    lit_once: [[u32; 8]; 2],
    lit_always: [[u32; 8]; 2],
}

impl Player {
    /// Sets the level: Level until the LCD shows it.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        for _ in 0..8 {
            if self.machine.shown_level() == level {
                break;
            }
            self.machine.press(Key::Level, 0.3, stop)?;
        }
        Ok(())
    }

    /// Moves the cursor to `square`, a key a file or a rank (Ronco's interface).
    fn cursor_to(&mut self, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        while self.cursor.file() != square.file() {
            let (key, step) = if self.cursor.file() < square.file() {
                (Key::Right, 1)
            } else {
                (Key::Left, -1)
            };
            self.machine.press(key, FINGER, stop)?;
            self.cursor = self.cursor.offset(step).unwrap_or(self.cursor);
        }
        while self.cursor.rank() != square.rank() {
            let (key, step) = if self.cursor.rank() < square.rank() {
                (Key::Up, 8)
            } else {
                (Key::Down, -8)
            };
            self.machine.press(key, FINGER, stop)?;
            self.cursor = self.cursor.offset(step).unwrap_or(self.cursor);
        }
        Ok(())
    }

    pub fn machine(&self) -> &Machine {
        &self.machine
    }
}

impl Keypad for Player {
    /// Runs the machine, glancing at its LCD every [`GLIMPSE`].
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let mut left = seconds;
        while left > 0.0 {
            let step = left.min(GLIMPSE);
            self.machine.run(step, stop)?;
            left -= step;
            let lcd = self.machine.lcd();
            let rows = self.lit_once.iter_mut().flatten();
            for ((once, always), now) in rows
                .zip(self.lit_always.iter_mut().flatten())
                .zip(lcd.iter().flatten())
            {
                *once |= now;
                *always &= now;
            }
        }
        Ok(())
    }

    fn seconds(&self) -> f64 {
        self.machine.seconds()
    }

    /// The move whose board the LCD showed since the last look (the pieces' colours square by
    /// square; a flashing piece read as there or not).
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let lcd = self.machine.lcd();
        let (once, always) = (
            std::mem::replace(&mut self.lit_once, lcd),
            std::mem::replace(&mut self.lit_always, lcd),
        );
        let seen = |i: usize| {
            let square = Square::new(i as u32);
            (
                color_of(square_segments(&once, square)),
                color_of(square_segments(&always, square)),
            )
        };
        let shown: [(Option<Color>, Option<Color>); 64] = std::array::from_fn(seen);
        let mut found = None;
        for m in position.legal_moves() {
            let mut after = position.clone();
            after.play_unchecked(m);
            let colors = colors(after.board());
            if (0..64).all(|i| colors[i] == shown[i].0 || colors[i] == shown[i].1) {
                if !m.is_promotion() {
                    return Some(m);
                }
                // The promotion's piece, from the program's memory.
                let piece = self.machine.piece_in_memory(m.to()).unwrap_or(Role::Queen);
                if m.promotion() == Some(piece) {
                    return Some(m);
                }
                found = found.or(Some(m));
            }
        }
        found
    }
}

impl Clocked for Player {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.machine.run(seconds, stop)
    }

    fn seconds(&self) -> f64 {
        self.machine.seconds()
    }
}

impl Hands for Player {
    /// The move typed as Ronco's interface types it: Left, the cursor to the piece, Move; the
    /// cursor to where it goes (the king's square for a castling), Enter Move.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(from) = m.from() else {
            return Ok(());
        };
        self.machine.press(Key::Left, FINGER, stop)?;
        self.cursor_to(from, stop)?;
        self.machine.press(Key::Move, FINGER, stop)?;
        self.cursor_to(crate::follow::target(position, m), stop)?;
        self.machine.press(Key::EnterMove, FINGER, stop)?;
        self.machine.run(3.0, stop)
    }

    /// Move: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.machine.press(Key::Move, 1.0, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let Shown { m, at } = keypad::answer(self, position, longest, stop)?;
        self.cursor = crate::follow::target(position, m);
        self.machine.run(2.0, stop).ok()?;
        Some(Shown { m, at })
    }
}

/// The machine switched on and set to `level`, the cursor on a1 (Ronco's interface).
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Player, Halt> {
    let lcd = fresh.lcd();
    let mut player = Player {
        machine: fresh.clone(),
        cursor: Square::A1,
        lit_once: lcd,
        lit_always: lcd,
    };
    player.machine.run(1.0, stop)?;
    player.set_level(level, stop)?;
    Ok(player)
}

/// The Computer Chess playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Mattel {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Player>,
}

impl Mattel {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: `1` (the quickest) to `4`,
    /// level 1 if it is none of them.
    pub fn new(model: Model, set: &[u8], level: &str) -> Mattel {
        Mattel {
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

impl Engine for Mattel {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `1` to `4`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = level_number(value)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squares_have_their_segments() {
        assert_eq!(segments(Square::A1), (1, 0, 15));
        assert_eq!(segments(Square::H4), (1, 4, 0));
        assert_eq!(segments(Square::A5), (0, 3, 15));
        assert_eq!(segments(Square::E8), (0, 7, 0));
    }

    #[test]
    fn the_lcd_takes_a_row() {
        let mut lcd = Hlcd0569::default();
        lcd.set_cs(true);
        lcd.set_cs(false);
        // Write row 5: the command 0b10100 (the row, then write mode), then 24 columns, the
        // first written going to column 0.
        let mut bits = vec![true, false, true, false, false];
        bits.extend((0..24).map(|c| c == 3 || c == 23));
        for bit in bits {
            lcd.data = bit;
            lcd.set_clock(true);
            lcd.set_clock(false);
        }
        lcd.set_cs(true);
        assert_eq!(lcd.ram[5], 1 << 3 | 1 << 23);
    }
}
