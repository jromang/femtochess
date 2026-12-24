//! Energopribor's Debut-M (1994), Vladimir Rybinkin's Mirage program (first written for
//! MS-DOS) on the КР1810ВМ86, a Soviet 8086, at 5.4 MHz. The hardware follows MAME's driver
//! (`src/mame/ussr/debut.cpp`, BSD-3-Clause, copyright hap, thanks to Berger):
//!
//! - an address space of 32 KB: 4 KB of RAM (mirrored up to 0x3FFF), the 16 KB ROM at 0x4000
//!   (two 8 KB chips, the even and the odd bytes);
//! - an interrupt 380 times a second, its vector 0xFF, held until acknowledged;
//! - a 74259 latch written a bit at a time through the even ports 0 to 14 (the port's number the
//!   latch's line, data bit 0 its level): lines 0 to 3 select the keypad (0) or a rank of the
//!   button board (1 to 8), its file read in bit 0 of the even port of that number (inverted);
//!   the same lines select a column of the 16 LEDs, lines 4 and 5 light its rank and file LEDs;
//! - a 4-digit LCD whose segments are written with data bits 1 to 4 of the same writes, shown
//!   while the interrupt flag is set (the 8086's S5 pin drives it).
//!
//! The machine is played as Sandro Ronco's `mame-chessengine` interface plays it (BSD-3-Clause):
//! a move is a press on the piece's square and one on the square it goes to (and the rook's
//! squares of a castling, the square of the pawn the player takes en passant: the machine takes
//! the pawn of its own capture itself); the machine shows its own move with one rank LED and
//! one file LED, the piece's square first, then, once it is pressed, the square it goes to. A
//! promotion is to a queen: the program asks for no piece.
//!
//! The ROM is the user's own (`engines/retro/debutm.zip` on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{CastlingSide, File, Position, Rank, Role, Square};

use crate::cpu::i86::{Bus, I8086};
pub use crate::follow::Halt;
use crate::r65c02::{Lamps, Leds, Press};

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    DebutM,
}

/// The CPU clock: 16.2 MHz divided by 3 (the КР1810ГФ84).
pub const CLOCK: u64 = 5_400_000;

/// The periodic interrupt's rate.
const INTERRUPTS: u64 = 380;

impl Model {
    pub const ALL: [Model; 1] = [Model::DebutM];

    /// The MAME set, the name on the card (`debutm.zip`).
    pub fn set(self) -> &'static str {
        "debutm"
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        "Mirage 1994"
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The 16 KB ROM as the CPU sees it at 0x4000, from the set's two 8 KB ROMs in order
    /// (`rom::load_set`: the even bytes, then the odd ones).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x4000]> {
        let mut image = vec![0xff; 0x4000];
        let (even, odd) = set.split_at(set.len().min(0x2000));
        for (i, &b) in even.iter().enumerate().take(0x2000) {
            image[2 * i] = b;
        }
        for (i, &b) in odd.iter().enumerate().take(0x2000) {
            image[2 * i + 1] = b;
        }
        let image: Arc<[u8]> = Arc::from(image);
        Arc::<[u8; 0x4000]>::try_from(image).unwrap_or_else(|_| unreachable!("16 KB"))
    }
}

/// The keypad's keys, as MAME's `IN.0` (bit by bit); the reset key is the CPU's reset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// АН: analysis, switches what the display shows.
    Analysis,
    /// ХОД: the machine plays the side to move.
    Move,
    /// ИНТ: one player or two.
    Players,
    /// ПОЗ: position mode.
    Position,
    /// ВФ: selects a piece.
    Piece,
    /// ВП: takes back two plies.
    TakeBack,
    /// УР: the level.
    Level,
    /// ВВ: enters a position.
    Enter,
}

impl Key {
    fn bit(self) -> u8 {
        match self {
            Key::Analysis => 0x01,
            Key::Move => 0x02,
            Key::Players => 0x04,
            Key::Position => 0x08,
            Key::Piece => 0x10,
            Key::TakeBack => 0x20,
            Key::Level => 0x40,
            Key::Enter => 0x80,
        }
    }
}

/// How long a pressed square reads pressed (MAME's sensor board delay: 150 ms), in cycles.
const PRESSED: u64 = CLOCK * 150 / 1000;

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    ram: [u8; 0x1000],
    rom: Arc<[u8; 0x4000]>,
    /// The 74259 latch (`latch[0]`) and the LCD's segment latches (`latch[1]` to `latch[4]`),
    /// a bit per line.
    latch: [u8; 5],
    keys: u8,
    pressed: Press,
    leds: Lamps,
    /// The LCD's four digits as last shown (segments, MAME's order).
    lcd: [u8; 4],
    now: u64,
}

impl Io {
    /// The LED matrix after a latch write: column `latch & 15`, its rank LED (line 4 low) and
    /// file LED (line 5 low).
    #[inline]
    fn drive_leds(&mut self) {
        let column = 1u16 << (self.latch[0] & 15);
        let rows = (!self.latch[0] >> 4) & 3;
        self.leds.drive(self.now, column, rows);
    }

    /// The LCD while the interrupt flag is set: each digit's latch, inverted by the backplane
    /// (bit 0 of the last latch), its segments in MAME's order.
    fn show_lcd(&mut self) {
        let xor = if self.latch[4] & 1 != 0 { 0xff } else { 0 };
        for (digit, &latch) in self.lcd.iter_mut().zip(&self.latch[1..]) {
            let d = latch ^ xor;
            let bit = |b: u8| (d >> b) & 1;
            // MAME's bitswap<8>(data, 0,7,4,3,2,1,6,5).
            *digit = bit(0) << 7
                | bit(7) << 6
                | bit(4) << 5
                | bit(3) << 4
                | bit(2) << 3
                | bit(1) << 2
                | bit(6) << 1
                | bit(5);
        }
    }
}

impl Bus for Io {
    #[inline]
    fn read(&mut self, address: u32) -> u8 {
        let a = address & 0x7fff;
        if a < 0x4000 {
            self.ram[(a & 0xfff) as usize]
        } else {
            self.rom[(a & 0x3fff) as usize]
        }
    }

    #[inline]
    fn write(&mut self, address: u32, value: u8) {
        let a = address & 0x7fff;
        if a < 0x4000 {
            self.ram[(a & 0xfff) as usize] = value;
        }
    }

    /// The even ports 0 to 14: the bit of the selected input (the keypad, or a rank of the
    /// board) on line `port / 2`, inverted in bit 0.
    fn input(&mut self, port: u16) -> u8 {
        if port & 1 != 0 || port > 0x0f {
            return 0;
        }
        let line = u32::from(port >> 1);
        let select = self.latch[0] & 15;
        let data = match select {
            0 => self.keys >> line & 1,
            1..=8 => self.pressed.rank(u32::from(select) - 1) >> line & 1,
            _ => 0,
        };
        !data
    }

    /// The even ports 0 to 14: line `port / 2` of each latch set to the data's bit.
    fn output(&mut self, port: u16, value: u8) {
        if port & 1 != 0 || port > 0x0f {
            return;
        }
        let mask = 1u8 << (port >> 1);
        for (i, latch) in self.latch.iter_mut().enumerate() {
            if value >> i & 1 != 0 {
                *latch |= mask;
            } else {
                *latch &= !mask;
            }
        }
        self.drive_leds();
    }

    fn interrupt_ack(&mut self) -> u8 {
        0xff
    }

    /// The 8086's S5 (the interrupt flag) drives the LCD.
    fn interrupt_flag(&mut self, set: bool) {
        if set {
            self.show_lcd();
        }
    }
}

/// The longest run of the CPU between two looks at `stop`, in cycles.
const SLICE: u64 = 1 << 15;
/// The longest stretch between two settings of the LEDs' time, in cycles: the resolution of
/// their duty.
const LED_SLICE: u32 = 256;

/// A Debut-M, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: I8086,
    io: Io,
    cycles: u64,
    /// When the next interrupt comes; the period in whole cycles and the rest over the rate.
    next_tick: u64,
    carry: u64,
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
    /// The machine switched on, from its set's ROMs (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let io = Io {
            ram: [0; 0x1000],
            rom: model.image(set),
            latch: [0; 5],
            keys: 0,
            pressed: Press::default(),
            leds: Lamps::default(),
            lcd: [0; 4],
            now: 0,
        };
        Machine {
            model,
            cpu: I8086::new(),
            io,
            cycles: 0,
            next_tick: CLOCK / INTERRUPTS,
            carry: 0,
            looked: 0,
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
                self.cpu.hold_irq();
                self.next_tick += CLOCK / INTERRUPTS;
                self.carry += CLOCK % INTERRUPTS;
                if self.carry >= INTERRUPTS {
                    self.carry -= INTERRUPTS;
                    self.next_tick += 1;
                }
            }
            if self.cycles >= self.io.pressed.next_event() {
                self.io.pressed.service(self.cycles);
            }
            let deadline = end
                .min(self.next_tick)
                .min(self.io.pressed.next_event().max(self.cycles + 1))
                .min(self.cycles + SLICE);
            let budget = (deadline - self.cycles) as u32;
            let mut done = 0u32;
            while done < budget {
                if self.cpu.halted() {
                    done = budget;
                    break;
                }
                self.io.now = self.cycles + u64::from(done);
                let part = (budget - done).min(LED_SLICE);
                let mut run = 0u32;
                while run < part {
                    run += self.cpu.step(&mut self.io);
                }
                done += run;
            }
            self.cycles += u64::from(done);
            slices = slices.wrapping_add(1);
            if slices.is_multiple_of(64) && stop() {
                return Err(Halt::Stopped);
            }
        }
        Ok(())
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.io.keys |= key.bit();
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io.keys &= !key.bit();
        self.run(seconds / 3.0, stop)
    }

    /// Presses `square` for a moment (MAME's sensor delay), then waits for the rest of
    /// `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.io.pressed = Press {
            square: Some(square),
            until: self.cycles + PRESSED,
        };
        self.run(seconds, stop)
    }

    /// The LEDs since the last look: a row a column of the latch (1 to 8), a column the rank
    /// LED (0) and the file LED (1).
    pub fn leds(&mut self) -> Leds {
        let now = self.cycles;
        let since = std::mem::replace(&mut self.looked, now);
        self.io.leds.take(since, now)
    }

    /// The LCD's four digits as 7-segment patterns (bit 0 segment a … bit 6 g, bit 7 the dot):
    /// MAME's `digit0` to `digit3`.
    pub fn lcd(&self) -> [u8; 4] {
        self.io.lcd
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, FINGER, PAUSE, PressureBoard};

/// An LED on for this share of a look is lit.
const LIT: f32 = 0.02;
/// The digits 0 to 9 on the LCD.
const DIGITS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];

/// The square the LEDs show: one rank LED and one file LED lit.
fn square_lit(leds: &Leds) -> Option<Square> {
    let lit = |column: usize, row: usize| leds.duty(column, row) > LIT;
    let ranks: Vec<usize> = (1..=8).filter(|&c| lit(c, 0)).collect();
    let files: Vec<usize> = (1..=8).filter(|&c| lit(c, 1)).collect();
    match (ranks.as_slice(), files.as_slice()) {
        (&[rank], &[file]) => Some(Square::from_coords(
            File::new(file as u32 - 1),
            Rank::new(rank as u32 - 1),
        )),
        _ => None,
    }
}

/// A level: 0 to 9 (Ronco's interface).
fn level_number(level: &str) -> Option<u8> {
    level.trim().parse::<u8>().ok().filter(|&n| n <= 9)
}

impl Machine {
    /// Sets a level (0 to 9) as Ronco's interface does: the level key until the last digit
    /// shows it, then analysis to leave.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(n) = level_number(level) else {
            return Ok(());
        };
        for _ in 0..12 {
            self.press(Key::Level, 0.5, stop)?;
            if self.lcd()[3] & 0x7f == DIGITS[usize::from(n)] {
                break;
            }
        }
        self.press(Key::Analysis, 1.0, stop)
    }
}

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

    /// The program asks for no piece: it makes a queen (as Ronco's interface does).
    fn press_promotion(&mut self, _role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }

    /// The machine does not show its promotion: a queen (as in Ronco's interface).
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let leds = self.leds();
        (square_lit(&leds), None)
    }

    /// The rook of a castling and the pawn taken en passant are pressed apart (see
    /// [`Machine::extra_pieces`]).
    fn follows_extra_pieces(&self) -> bool {
        false
    }
}

impl Machine {
    /// The rest of a move once its piece is down, as Ronco's interface presses it: the rook's
    /// squares of a castling; the square of the pawn taken by the player's en passant capture
    /// (`taken_pawn`). The machine takes the pawn of its own en passant capture itself: a press
    /// there would start the player's move.
    fn extra_pieces(
        &mut self,
        position: &Chess,
        m: Move,
        taken_pawn: bool,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        match m {
            Move::Castle { king, rook } => {
                let side = CastlingSide::from_queen_side(rook < king);
                self.press_square(rook, FINGER, stop)?;
                self.run(PAUSE, stop)?;
                let to = Square::from_coords(side.rook_to_file(), position.turn().backrank());
                self.press_square(to, FINGER, stop)
            }
            Move::EnPassant { from, to } if taken_pawn => {
                self.press_square(Square::from_coords(to.file(), from.rank()), FINGER, stop)?;
                self.run(PAUSE, stop)
            }
            _ => Ok(()),
        }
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
    /// Plays the other side's move. The program makes every promotion a queen: an
    /// underpromotion cannot be told to it (the machine cannot follow the game).
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Stopped);
        }
        pressure::play(self, position, m, stop)?;
        self.extra_pieces(position, m, true, stop)
    }

    /// ХОД: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Move, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let Shown { m, at } = pressure::answer(self, position, longest, stop)?;
        self.extra_pieces(position, m, false, stop).ok()?;
        Some(Shown { m, at })
    }
}

/// The machine switched on and set to `level` (it starts at level 1).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    if level_number(level) != Some(1) {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// The Debut-M playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Debut {
    model: Model,
    fresh: Machine,
    level: String,
    follower: Follower<Machine>,
}

impl Debut {
    /// The machine from its set's ROMs (`rom::load_set`), at `level`: 0 to 9 (40 moves in 3
    /// minutes to 40 moves in 2½ hours); level 1 if `level` is not one.
    pub fn new(model: Model, set: &[u8], level: &str) -> Debut {
        let level = level_number(level).unwrap_or(1).to_string();
        Debut {
            model,
            fresh: Machine::new(model, set),
            level,
            follower: Follower::default(),
        }
    }

    /// The machine's move in `position` after the game `history`, or `None` if it cannot follow
    /// the game (an underpromotion of the other side among it) or was stopped.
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

impl Engine for Debut {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: 0 to 9.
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
