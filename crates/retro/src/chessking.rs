//! I-Star's Chess King (model ET-6, 1994), a handheld console from Taiwan with its chess program
//! built in, on a NEC V20 at 9.6 MHz. The hardware follows MAME's driver
//! (`src/mame/handheld/chessking.cpp`, BSD-3-Clause, copyright David Haywood, hap):
//!
//! - 32 KB of RAM at 0, 32 KB of video RAM at 0x8000 (two planes of a 160×160 LCD, at 0xC000
//!   and 0xE000), the 256 KB ROM: its top half at 0xE0000, the whole of it from 0x20000 when
//!   the cartridge port (0x7F) selects bank 1;
//! - an interrupt 9.6 MHz / 65536 times a second (146.5), vector 8, cleared through port 0x4F;
//! - eight buttons read through port 0x0F (low when down): SELECT, START, A (confirm), B
//!   (back), and the four directions; port 0x3F reads back what was written there.
//!
//! The console holds several games (Chinese chess, chess, gobang, reversi…): chess is chosen in
//! its menu once the language is, its memory being blank. The game is played as Sandro Ronco's
//! `mame-chessengine` interface plays it (BSD-3-Clause): a cursor moved with the directions and
//! A on the piece's square, then on the square it goes to; a castling through the menu
//! (SELECT, START, the castling's entry); the level in the same menu. The machine's move is
//! read in its memory, as the interface reads it: a counter that changes when it moves, and its
//! squares. The program makes every promotion a queen, its own and the player's, and knows no
//! en passant (it goes astray after the player's): a game with an underpromotion or an en
//! passant capture of the player's cannot be followed. MAME notes that the program is buggy (an
//! illegal move now and then): the engine gives up then.
//!
//! The ROM is the user's own (`engines/retro/chesskng.zip` on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::cpu::i86::{Bus, V20};
pub use crate::follow::Halt;

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    ChessKing,
}

/// The CPU clock: 9.6 MHz.
pub const CLOCK: u64 = 9_600_000;

/// The periodic interrupt's period in cycles.
const TICK: u64 = 0x10000;

impl Model {
    pub const ALL: [Model; 1] = [Model::ChessKing];

    /// The MAME set, the name on the card (`chesskng.zip`).
    pub fn set(self) -> &'static str {
        "chesskng"
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        "Chess King 1994"
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The 256 KB ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x40000]> {
        crate::r65c02::image(&[(0, set)])
    }
}

/// The buttons, as MAME's `BUTTONS` port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Select,
    Start,
    /// A: confirms.
    A,
    /// B: back.
    B,
    Up,
    Right,
    Down,
    Left,
}

impl Button {
    fn bit(self) -> u8 {
        match self {
            Button::Select => 0x01,
            Button::Start => 0x02,
            Button::A => 0x04,
            Button::B => 0x08,
            Button::Up => 0x10,
            Button::Right => 0x20,
            Button::Down => 0x40,
            Button::Left => 0x80,
        }
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    /// The RAM and the video RAM (on the heap: a small task's stack would not hold it).
    ram: Box<[u8; 0x10000]>,
    rom: Arc<[u8; 0x40000]>,
    /// The cartridge bank (port 0x7F): 1 for the ROM.
    bank: u8,
    port_3f: u8,
    buttons: u8,
    /// The program cleared the interrupt (port 0x4F).
    irq_clear: bool,
}

impl Bus for Io {
    #[inline]
    fn read(&mut self, address: u32) -> u8 {
        if address < 0x10000 {
            return self.ram[(address & 0xffff) as usize];
        }
        if address >= 0xe0000 || (address >= 0x20000 && self.bank == 1) {
            return self.rom[(address & 0x3ffff) as usize];
        }
        0
    }

    #[inline]
    fn write(&mut self, address: u32, value: u8) {
        if address < 0x10000 {
            self.ram[(address & 0xffff) as usize] = value;
        }
    }

    fn input(&mut self, port: u16) -> u8 {
        match port & 0xff {
            0x0f => !self.buttons,
            0x3f => self.port_3f,
            _ => 0,
        }
    }

    fn output(&mut self, port: u16, value: u8) {
        match port & 0xff {
            0x3f => self.port_3f = value,
            0x4f => self.irq_clear = true,
            0x7f => self.bank = value & 7,
            _ => {}
        }
    }

    fn interrupt_ack(&mut self) -> u8 {
        0x20 / 4
    }
}

/// The longest run of the CPU between two looks at `stop`, in cycles.
const SLICE: u64 = 1 << 16;

/// A Chess King, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: V20,
    io: Io,
    cycles: u64,
    next_tick: u64,
    /// The board is turned: the machine plays White.
    turned: bool,
    /// The program's move counter when the last move was made on it.
    moves: u8,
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
    /// The machine switched on (its battery-backed RAM blank), from its set's ROM
    /// (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let ram: Box<[u8]> = vec![0; 0x10000].into_boxed_slice();
        let io = Io {
            ram: ram.try_into().unwrap_or_else(|_| unreachable!("64 KB")),
            rom: model.image(set),
            bank: 0,
            port_3f: 0,
            buttons: 0,
            irq_clear: false,
        };
        Machine {
            model,
            cpu: V20::new(),
            io,
            cycles: 0,
            next_tick: TICK,
            turned: false,
            moves: 0,
        }
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cycles as f64 / CLOCK as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cycles + (seconds.max(0.0) * CLOCK as f64) as u64;
        let mut slices = 0u32;
        while self.cycles < end {
            if self.cycles >= self.next_tick {
                self.cpu.set_irq(true);
                self.next_tick += TICK;
            }
            let budget = (end.min(self.next_tick).min(self.cycles + SLICE) - self.cycles) as u32;
            let mut done = 0u32;
            while done < budget {
                if self.cpu.halted() {
                    done = budget;
                    break;
                }
                done += self.cpu.step(&mut self.io);
                if self.io.irq_clear {
                    self.io.irq_clear = false;
                    self.cpu.set_irq(false);
                }
            }
            if self.cpu.fault() {
                return Err(Halt::Crashed);
            }
            self.cycles += u64::from(done);
            slices = slices.wrapping_add(1);
            if slices.is_multiple_of(64) && stop() {
                return Err(Halt::Stopped);
            }
        }
        Ok(())
    }

    /// Presses a button for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(
        &mut self,
        button: Button,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.io.buttons |= button.bit();
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io.buttons &= !button.bit();
        self.run(seconds / 3.0, stop)
    }

    /// A byte of RAM.
    pub fn ram(&self, address: u16) -> u8 {
        self.io.ram[usize::from(address)]
    }

    /// The pixel at (`x`, `y`) of the 160×160 LCD: 0 (white) to 3 (black).
    pub fn pixel(&self, x: usize, y: usize) -> u8 {
        let offset = (y & 0xff) * 32 + (x & 0xff) / 8;
        let bit = 7 - (x & 7);
        let low = self.io.ram[0xc000 + offset] >> bit & 1;
        let high = self.io.ram[0xe000 + offset] >> bit & 1;
        low | high << 1
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{CastlingSide, Chess, File, Move, Rank, Role, Square};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};

/// Where the program keeps what the interface reads (Ronco's interface): the last move's two
/// squares (file and rank, 0 to 7, as the board is shown), the cursor's square, the move
/// counter.
const MOVE_A_FILE: u16 = 0x300a;
const MOVE_A_RANK: u16 = 0x300c;
const MOVE_B_FILE: u16 = 0x3018;
const MOVE_B_RANK: u16 = 0x301a;
const CURSOR_FILE: u16 = 0x302e;
const CURSOR_RANK: u16 = 0x3030;
const MOVES: u16 = 0x30c6;
/// The level the program plays at, plus 11 (found by setting each in its menu).
const LEVEL: u16 = 0x30e2;

/// How long a finger stays on a direction or a menu key, and on A or B to end (Ronco's
/// interface).
const TAP: f64 = 0.25;
const FINGER: f64 = 0.5;
/// How often the memory is looked at while the machine thinks.
const LOOK: f64 = 0.25;
/// A move read this many looks in a row is the machine's.
const STEADY: u32 = 3;

/// A level: 1 to 3 (Ronco's interface).
fn level_number(level: &str) -> Option<u8> {
    level
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|n| (1..=3).contains(n))
}

impl Machine {
    /// Presses `buttons` one after the other, a tap each, the last one longer.
    fn keys(&mut self, buttons: &[Button], stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        for (i, &button) in buttons.iter().enumerate() {
            let last = i + 1 == buttons.len();
            self.press(button, if last { FINGER } else { TAP }, stop)?;
        }
        Ok(())
    }

    /// The square of the board's file and rank `x`, `y` (0 to 7, as shown).
    fn square_at(&self, x: u8, y: u8) -> Option<Square> {
        if x > 7 || y > 7 {
            return None;
        }
        let (x, y) = if self.turned { (7 - x, 7 - y) } else { (x, y) };
        Some(Square::from_coords(
            File::new(x.into()),
            Rank::new(y.into()),
        ))
    }

    /// The board's file and rank of `square`, as shown.
    fn shown_at(&self, square: Square) -> (u8, u8) {
        let (x, y) = (u8::from(square.file()), u8::from(square.rank()));
        if self.turned { (7 - x, 7 - y) } else { (x, y) }
    }

    /// Moves the cursor to `square` and presses A there (Ronco's `makemove`).
    pub fn select(&mut self, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (x, y) = self.shown_at(square);
        for _ in 0..16 {
            let at = self.ram(CURSOR_FILE);
            if at == x {
                break;
            }
            let button = if x < at { Button::Left } else { Button::Right };
            self.press(button, TAP, stop)?;
        }
        for _ in 0..16 {
            let at = self.ram(CURSOR_RANK);
            if at == y {
                break;
            }
            let button = if y < at { Button::Down } else { Button::Up };
            self.press(button, TAP, stop)?;
        }
        if (self.ram(CURSOR_FILE), self.ram(CURSOR_RANK)) != (x, y) {
            return Err(Halt::Crashed);
        }
        self.press(Button::A, FINGER, stop)
    }

    /// Starts the chess game from the machine switched on: A on the language, down to chess in
    /// the games' menu and A, START once its title is shown (Ronco's interface, the machine's
    /// memory blank: MAME's starts with it saved, the language chosen).
    pub fn start_chess(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1.0, stop)?;
        self.press(Button::A, FINGER, stop)?;
        self.run(1.0, stop)?;
        self.press(Button::Down, FINGER, stop)?;
        self.press(Button::A, FINGER, stop)?;
        self.run(10.0, stop)?;
        self.press(Button::Start, FINGER, stop)?;
        self.run(1.0, stop)
    }

    /// The level the program plays at (1 to 3), read in its memory.
    pub fn level(&self) -> u8 {
        self.ram(LEVEL).wrapping_sub(11)
    }

    /// Sets the level (1 to 3) through the menu, as Ronco's interface does: SELECT, START, A,
    /// right or left to the level, A, B.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(n) = level_number(level) else {
            return Ok(());
        };
        let now = self.level();
        if n == now {
            return Ok(());
        }
        let step = if n > now { Button::Right } else { Button::Left };
        for button in [Button::Select, Button::Start, Button::A] {
            self.press(button, TAP, stop)?;
        }
        for _ in 0..n.abs_diff(now) {
            self.press(step, TAP, stop)?;
        }
        self.press(Button::A, FINGER, stop)?;
        self.press(Button::B, FINGER, stop)
    }

    /// The program's move counter: it changes when the machine moves.
    pub fn moves(&self) -> u8 {
        self.ram(MOVES)
    }

    /// The machine's move in `position`, read in memory once the move counter changed: its two
    /// squares, in either order.
    fn shown_move(&self, position: &Chess) -> Option<Move> {
        if self.ram(MOVES) == self.moves {
            return None;
        }
        let a = self.square_at(self.ram(MOVE_A_FILE), self.ram(MOVE_A_RANK))?;
        let b = self.square_at(self.ram(MOVE_B_FILE), self.ram(MOVE_B_RANK))?;
        move_from_to(position, a, b, None).or_else(|| move_from_to(position, b, a, None))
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
    /// The piece's square, then the square it goes to (the cursor moved, A on each); a
    /// castling through the menu; a promotion confirmed (the program offers only a queen). An
    /// underpromotion and an en passant capture cannot be told to the program (it knows no en
    /// passant: it goes astray after one): the machine cannot follow the game.
    fn play(&mut self, _position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.is_en_passant() || m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Stopped);
        }
        match m {
            Move::Castle { king, rook } => {
                let mut buttons = vec![
                    Button::Select,
                    Button::Start,
                    Button::Down,
                    Button::Down,
                    Button::Down,
                    Button::A,
                ];
                if CastlingSide::from_queen_side(rook < king).is_queen_side() {
                    buttons.push(Button::Down);
                }
                buttons.push(Button::A);
                self.keys(&buttons, stop)?;
                self.press(Button::B, FINGER, stop)?;
            }
            _ => {
                let Some(from) = m.from() else {
                    return Ok(());
                };
                self.select(from, stop)?;
                self.select(m.to(), stop)?;
            }
        }
        self.moves = self.ram(MOVES);
        if m.is_promotion() {
            self.run(1.0, stop)?;
            if self.ram(MOVES) == self.moves {
                self.press(Button::A, FINGER, stop)?;
            }
        }
        Ok(())
    }

    /// The machine plays White: SELECT, START, down, A, left, A, B; the board turns.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.moves = self.ram(MOVES);
        self.keys(
            &[
                Button::Select,
                Button::Start,
                Button::Down,
                Button::A,
                Button::Left,
                Button::A,
            ],
            stop,
        )?;
        self.press(Button::B, FINGER, stop)?;
        self.turned = true;
        Ok(())
    }

    /// The machine thinks until its move counter changes and its move reads the same for a few
    /// looks; `None` if what it played is not legal (MAME notes the program's bugs).
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let start = self.seconds();
        let (mut steady, mut changed) = (0, 0);
        let mut last = None;
        let mut since = start;
        while self.seconds() - start < longest {
            self.run(LOOK, stop).ok()?;
            if self.ram(MOVES) != self.moves {
                changed += 1;
            }
            let shown = self.shown_move(position);
            if shown.is_some() && shown == last {
                steady += 1;
            } else {
                steady = 0;
                since = self.seconds();
            }
            last = shown;
            if steady >= STEADY {
                self.moves = self.ram(MOVES);
                return shown.map(|m| Shown { m, at: since });
            }
            if changed > 4 * STEADY && shown.is_none() {
                return None;
            }
        }
        None
    }
}

/// The machine switched on, its chess game begun and set to `level`.
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.start_chess(stop)?;
    m.set_level(level, stop)?;
    m.moves = m.ram(MOVES);
    Ok(m)
}

/// The Chess King playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct ChessKing {
    model: Model,
    fresh: Machine,
    level: String,
    follower: Follower<Machine>,
}

impl ChessKing {
    /// The machine from its set's ROM (`rom::load_set`), at `level` (1 to 3; level 2 if
    /// `level` is not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> ChessKing {
        let level = level_number(level).unwrap_or(2).to_string();
        ChessKing {
            model,
            fresh: Machine::new(model, set),
            level,
            follower: Follower::default(),
        }
    }

    /// The machine's move in `position` after the game `history`, or `None` if it cannot follow
    /// the game (an underpromotion of the other side among it), played an illegal move, or was
    /// stopped.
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
        self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )
    }
}

impl Engine for ChessKing {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: 1 to 3.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(n) = level_number(value) {
            let level = n.to_string();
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
