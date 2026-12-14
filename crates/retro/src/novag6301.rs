//! David Kittinger's programs on Novag's single-chip machines: the Constellation Junior (1985,
//! an HD6301V1 at about 4 MHz), the Accord (1987, an HD6301X0 at about 8 MHz) and the Mentor 16
//! (1989, an HD6301Y0 at 8 MHz), each running its own mask ROM ([`crate::cpu::hd6301`]). The
//! hardware follows MAME's drivers (`src/mame/novag/constjr.cpp`, `accord.cpp` and
//! `mentor16.cpp`, BSD-3-Clause, copyright hap, thanks to Berger):
//!
//! - a button board, its ranks selected by an output port that also drives the LEDs' columns,
//!   read on an input port (a low bit per pressed square), the keys read through a ninth select
//!   line (the Constellation Junior and the Accord) or on two lines of their own (the Mentor 16);
//! - a LED beside each rank and below each file, and status LEDs, in rows the program selects:
//!   the machine's move shows there, a square at a time, and Set Level shows the level (a bar
//!   of rank LEDs, and of file LEDs on the Mentor 16);
//! - the Mentor 16's piezo, which the program reads back on P62 and P63 (a rising level a few
//!   microseconds late), and its LCD of two clocks ([`Machine::lcd`]).
//!
//! The Mentor 16's program polls its timer 2 (it takes no interrupt) and takes a square once nine
//! scans of its rank in a row have seen it, a scan every 16 ms at best: its squares are held
//! 0.3 s (MAME's 150 ms can be missed while it thinks).
//!
//! The machines take a promoted queen only (Ronco's interfaces): a player's under-promotion
//! cannot be told to them. The Constellation Junior does not see a castling's rook move.
//!
//! The ROMs are the user's own (`engines/retro/constjr.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{File, Rank, Role, Square};

use crate::cpu::hd6301::{Bus, Cpu, Variant};
pub use crate::follow::Halt;
use crate::hitachi::{Board, Core, Lamps, Lights, Squares};

/// The machines of these drivers, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    ConstellationJr,
    Accord,
    Mentor16,
}

impl Model {
    pub const ALL: [Model; 3] = [Model::ConstellationJr, Model::Accord, Model::Mentor16];

    /// The MAME set, the name on the card (`constjr.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::ConstellationJr => "constjr",
            Model::Accord => "accord",
            Model::Mentor16 => "mentor16",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::ConstellationJr => "Constellation Junior 1985",
            Model::Accord => "Accord 1987",
            Model::Mentor16 => "Mentor 16 1989",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    fn variant(self) -> Variant {
        match self {
            Model::ConstellationJr => Variant::Hd6301V1,
            Model::Accord => Variant::Hd6301X0,
            Model::Mentor16 => Variant::Hd6301Y0,
        }
    }

    /// The crystal (MAME's approximations of the LC oscillators).
    pub fn crystal(self) -> u64 {
        match self {
            Model::ConstellationJr => 4_000_000,
            Model::Accord | Model::Mentor16 => 8_000_000,
        }
    }

    /// The mask ROM in the last bytes of 16 KB (it ends at `$FFFF`), from the set's ROM
    /// (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x4000]> {
        let size = if self == Model::Mentor16 {
            0x4000
        } else {
            0x1000
        };
        let set = &set[..set.len().min(size)];
        crate::hitachi::image(&[(0x4000 - size, set)])
    }

    /// How long a pressed square reads pressed (MAME's sensor board delay), in seconds.
    fn delay(self) -> f64 {
        match self {
            Model::ConstellationJr => 0.35,
            Model::Accord => 0.15,
            // Long enough for nine scans of its rank while the program thinks.
            Model::Mentor16 => 0.3,
        }
    }

    /// The LED rows of the files and of the ranks (Ronco's interfaces).
    fn led_rows(self) -> (usize, usize) {
        match self {
            Model::ConstellationJr => (1, 2),
            Model::Accord => (2, 1),
            Model::Mentor16 => (1, 0),
        }
    }

    /// The level the machine starts at.
    fn first_level(self) -> Level {
        match self {
            Model::ConstellationJr => Level::Number(1),
            Model::Accord | Model::Mentor16 => Level::Square(Square::A1),
        }
    }
}

/// The keys, by what they do in play (their piece's name aside).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Go,
    TakeBack,
    Sound,
    SetLevel,
    NewGame,
    SetUp,
    Verify,
    /// Black/White, Change Color.
    Color,
    /// Mentor 16: Hint.
    Hint,
    /// Mentor 16: Player/Player.
    Player,
}

impl Key {
    /// The key's line (0 or 1) and bit.
    fn line_bit(self, model: Model) -> (usize, u8) {
        if model == Model::Mentor16 {
            return match self {
                Key::Player => (0, 0x01),
                Key::Sound => (0, 0x04),
                Key::SetLevel => (0, 0x40),
                Key::TakeBack => (0, 0x80),
                Key::NewGame => (1, 0x01),
                Key::SetUp | Key::Verify => (1, 0x02),
                Key::Color => (1, 0x04),
                Key::Hint => (1, 0x40),
                Key::Go => (1, 0x80),
            };
        }
        match self {
            Key::Go => (0, 0x01),
            Key::TakeBack => (0, 0x02),
            Key::Sound => (0, 0x04),
            Key::SetLevel => (0, 0x08),
            Key::NewGame => (0, 0x10),
            Key::SetUp => (0, 0x20),
            Key::Verify => (0, 0x40),
            Key::Color => (0, 0x80),
            Key::Hint | Key::Player => (0, 0),
        }
    }
}

/// Everything the CPU sees: the mask ROM and the I/O.
#[derive(Clone)]
struct Io {
    model: Model,
    rom: Arc<[u8; 0x4000]>,
    /// Where the mask ROM starts.
    rom_base: u16,
    /// The board's ranks selected (a high bit each), and the keys' line (bit 8).
    mux: u16,
    keys: [u8; 2],
    squares: Squares,
    /// The LED rows selected (a high bit each) and their columns.
    led_rows: u8,
    led_columns: u8,
    lamps: Lamps,
    /// The Mentor 16's LCD: its segments (P1, P4) and commons (P3), and their on-times.
    lcd_segments: u16,
    lcd_commons: u8,
    lcd: Lamps,
    /// When the LCD was last looked at.
    lcd_looked: u64,
    /// The Mentor 16's piezo as read back, and the level its rising edge reaches it at.
    piezo: u8,
    piezo_next: u8,
    piezo_at: u64,
    now: u64,
}

/// The Mentor 16's piezo reads a rising level back this late (MAME: 5 µs), in E cycles at 2 MHz.
const PIEZO_DELAY: u64 = 10;

impl Io {
    /// The Mentor 16's piezo as read back now: the level last written once it has had time to
    /// rise.
    #[inline]
    fn piezo(&mut self) -> u8 {
        if self.now >= self.piezo_at {
            self.piezo = self.piezo_next;
        }
        self.piezo
    }

    /// The Mentor 16's LCD: the commons P34 to P37 selected, the segments inverted when P30 is
    /// high (its AC drive).
    fn update_lcd(&mut self) {
        let segments = if self.lcd_commons & 1 != 0 {
            !self.lcd_segments
        } else {
            self.lcd_segments
        };
        self.lcd
            .drive(self.now, u16::from(self.lcd_commons >> 4), segments);
    }

    fn update_lamps(&mut self) {
        self.lamps.drive(
            self.now,
            u16::from(self.led_rows),
            u16::from(self.led_columns),
        );
    }

    /// The selected ranks' pressed squares, a high bit per file: bit n the file n (Mentor 16),
    /// or the file 7 − n (Constellation Junior, Accord).
    fn board(&self) -> u8 {
        let mut data = 0;
        let mut ranks = self.mux as u8;
        while ranks != 0 {
            let i = ranks.trailing_zeros();
            ranks &= ranks - 1;
            data |= if self.model == Model::Mentor16 {
                self.squares.pressed_on_rank(i ^ 7)
            } else {
                self.squares.pressed_on_rank(i).reverse_bits()
            };
        }
        data
    }

    /// The Constellation Junior's and the Accord's inputs: the keys on the ninth line, the
    /// board; low when pressed.
    fn inputs(&self) -> u8 {
        let keys = if self.mux & 0x100 != 0 {
            self.keys[0]
        } else {
            0
        };
        !(keys | self.board())
    }
}

impl Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        if address >= self.rom_base {
            return self.rom[usize::from(address) & 0x3fff];
        }
        0
    }

    #[inline]
    fn write(&mut self, _address: u16, _value: u8) {}

    fn port_read(&mut self, port: u8) -> u8 {
        match (self.model, port) {
            (Model::ConstellationJr, 4) | (Model::Accord, 3) => self.inputs(),
            (Model::Mentor16, 5) => !self.board(),
            (Model::Mentor16, 6) => {
                let mux = self.mux as u8;
                let keys =
                    u8::from(mux & self.keys[0] != 0) | u8::from(mux & self.keys[1] != 0) << 1;
                // The power switch on (P67 high), the piezo read back.
                (keys | 0x80 | self.piezo() << 2) ^ 0xf3
            }
            _ => 0xff,
        }
    }

    fn port_write(&mut self, port: u8, value: u8) {
        match (self.model, port) {
            (Model::ConstellationJr, 1) | (Model::Accord, 6) | (Model::Mentor16, 2) => {
                self.mux = (self.mux & 0x100) | u16::from(!value);
                self.led_columns = !value;
                self.update_lamps();
            }
            (Model::ConstellationJr, 2) => {
                self.mux = (self.mux & 0xff) | (u16::from(!value) << 4 & 0x100);
            }
            (Model::Accord, 2) => {
                self.mux = (self.mux & 0xff) | (u16::from(!value) << 1 & 0x100);
            }
            (Model::ConstellationJr, 3) => {
                self.led_rows = !value >> 5 & 7;
                self.update_lamps();
            }
            (Model::Accord, 7) => {
                self.led_rows = !value & 7;
                self.update_lamps();
            }
            (Model::Mentor16, 1) => {
                self.lcd_segments = (self.lcd_segments & 0xff00) | u16::from(value);
                self.update_lcd();
            }
            (Model::Mentor16, 4) => {
                self.lcd_segments = (self.lcd_segments & 0x00ff) | u16::from(value) << 8;
                self.update_lcd();
            }
            (Model::Mentor16, 3) => {
                self.lcd_commons = value;
                self.update_lcd();
            }
            (Model::Mentor16, 6) => {
                let level = value >> 2 & 3;
                // A falling level at once, a rising one a moment later.
                self.piezo = self.piezo() & level;
                self.piezo_next = level;
                self.piezo_at = self.now + PIEZO_DELAY;
                self.led_rows = !value >> 4 & 7;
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

/// A Constellation Junior, Accord or Mentor 16, its time counted in its E cycles.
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
    /// The machine switched on for the first time (its memory blank), from its set's ROM
    /// (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let variant = model.variant();
        let io = Io {
            model,
            rom: model.image(set),
            rom_base: variant.rom_base().unwrap_or(0xc000),
            mux: 0,
            keys: [0; 2],
            squares: Squares::default(),
            led_rows: 0,
            led_columns: 0,
            lamps: Lamps::default(),
            lcd_segments: 0,
            lcd_commons: 0,
            lcd: Lamps::default(),
            lcd_looked: 0,
            piezo: 0,
            piezo_next: 0,
            piezo_at: u64::MAX,
            now: 0,
        };
        let mut core = Core::new(variant, io, model.crystal());
        if model == Model::Mentor16 {
            // P62 and P63 read the piezo, outputs as they are.
            core.cpu.set_input_override(6, 0x0c);
        }
        Machine {
            model,
            core,
            looked: 0,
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

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (line, bit) = key.line_bit(self.model);
        self.core.board.keys[line & 1] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board.keys[line & 1] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Presses `square` for a moment, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let until = self.core.cycles() + self.core.cycles_in(self.model.delay());
        let squares = &mut self.core.board.squares;
        squares.pressed = Some(square);
        squares.until = until;
        self.run(seconds, stop)
    }

    /// The Mentor 16's eight LCD digits since the last look at them, as 7-segment patterns (bit
    /// 0 segment a … bit 6 g): MAME's `digit0` to `digit7`.
    pub fn lcd(&mut self) -> [u8; 8] {
        let now = self.core.cycles();
        let board = &mut self.core.board;
        let since = std::mem::replace(&mut board.lcd_looked, now);
        let lcd = board.lcd.take(since, now);
        let on = |common: usize, segment: usize| u8::from(lcd.duty(common, segment) > LCD_ON);
        std::array::from_fn(|k| {
            let d = 2 * k;
            on(0, d | 1)
                | on(1, d | 1) << 1
                | on(2, d | 1) << 2
                | on(3, d) << 3
                | on(2, d) << 4
                | on(0, d) << 5
                | on(1, d) << 6
        })
    }

    /// The LEDs since the last look: three rows of eight (Ronco's interfaces: the files' row
    /// and the ranks' row, column n for the n-th file or rank).
    pub fn leds(&mut self) -> Lights {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        self.core.board.lamps.take(since, now)
    }

    /// The files and the ranks lit in `leds`: column n the n-th file or rank, the 8 − n-th on the
    /// Mentor 16 (whose columns are the board's select lines, the eighth rank first).
    fn lit(&self, leds: &Lights) -> (Vec<File>, Vec<Rank>) {
        let (files, ranks) = self.model.led_rows();
        let column = |n: u32| {
            if self.model == Model::Mentor16 {
                (7 - n) as usize
            } else {
                n as usize
            }
        };
        let files = (0..8u32)
            .filter(|&n| leds.duty(files, column(n)) > LIT)
            .map(File::new)
            .collect();
        let ranks = (0..8u32)
            .filter(|&n| leds.duty(ranks, column(n)) > LIT)
            .map(Rank::new)
            .collect();
        (files, ranks)
    }

    /// The square the LEDs show: one file and one rank lit.
    pub fn shown_square(&mut self) -> Option<Square> {
        let leds = self.leds();
        match self.lit(&leds) {
            (files, ranks) if files.len() == 1 && ranks.len() == 1 => {
                Some(Square::from_coords(files[0], ranks[0]))
            }
            _ => None,
        }
    }

    /// The ranks' LEDs lit (the Constellation Junior shows its level there), 1 for the first.
    pub fn shown_ranks(&mut self) -> Vec<u8> {
        let leds = self.leds();
        self.lit(&leds).1.into_iter().map(|r| r as u8 + 1).collect()
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, FINGER, PAUSE, PressureBoard};

/// An LED on for this share of a look is lit.
const LIT: f32 = 0.03;
/// An LCD segment driven for this share of a look is on (its common is one of four).
const LCD_ON: f32 = 0.1;
/// A press while setting a level, as Ronco's interfaces press.
const TAP: f64 = 0.5;
/// The time a machine is left after its own move is made on its board.
const SETTLE: f64 = 1.0;

/// A level: a square pressed after Set Level (Accord, Mentor 16), or a number of Set Level
/// presses (Constellation Junior).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Square(Square),
    Number(u8),
}

impl Level {
    /// The level of `model` a string names: `a1` to `c8` (Accord), `a1` to `f8` (Mentor 16),
    /// `1` to `8` (Constellation Junior).
    fn of(model: Model, level: &str) -> Option<Level> {
        let level = level.trim().to_ascii_lowercase();
        if model == Model::ConstellationJr {
            let n: u8 = level.parse().ok()?;
            return (1..=8).contains(&n).then_some(Level::Number(n));
        }
        let mut chars = level.chars();
        let file = File::from_char(chars.next()?)?;
        let rank = Rank::from_char(chars.next()?)?;
        let last = if model == Model::Accord {
            File::C
        } else {
            File::F
        };
        (chars.next().is_none() && file <= last)
            .then(|| Level::Square(Square::from_coords(file, rank)))
    }
}

impl std::fmt::Display for Level {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Level::Square(s) => write!(f, "{s}"),
            Level::Number(n) => write!(f, "{n}"),
        }
    }
}

impl Machine {
    /// Sets the level as Ronco's interfaces do: Set Level, the level's square, Go; on the
    /// Constellation Junior Set Level until its ranks' LEDs show the level, then Go.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match Level::of(self.model, level) {
            Some(Level::Square(square)) => {
                self.press(Key::SetLevel, TAP, stop)?;
                self.press_square(square, TAP, stop)?;
                self.press(Key::Go, TAP, stop)
            }
            Some(Level::Number(n)) => {
                self.leds();
                self.press(Key::SetLevel, TAP, stop)?;
                let shown = self.shown_ranks().into_iter().max().unwrap_or(1);
                for _ in 0..(n + 8 - shown) % 8 {
                    self.press(Key::SetLevel, TAP, stop)?;
                }
                self.press(Key::Go, TAP, stop)
            }
            None => Ok(()),
        }
    }

    /// The level Set Level shows: the highest file and rank LEDs lit (Accord, Mentor 16), or the
    /// highest rank LED (Constellation Junior); Go then leaves it as it was.
    pub fn shown_level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<String>, Halt> {
        self.leds();
        self.press(Key::SetLevel, TAP, stop)?;
        let leds = self.leds();
        let (files, ranks) = self.lit(&leds);
        let shown = if self.model == Model::ConstellationJr {
            ranks.into_iter().max().map(|r| (r as u8 + 1).to_string())
        } else {
            // A bar from the first rank (and on the Mentor 16 from the first file) to the
            // level's.
            files
                .into_iter()
                .max()
                .zip(ranks.into_iter().max())
                .map(|(f, r)| Square::from_coords(f, r).to_string())
        };
        self.press(Key::Go, TAP, stop)?;
        Ok(shown)
    }

    /// The pawn taken en passant is pressed too, the castling's rook is not, on the
    /// Constellation Junior (Ronco's interface moves its rook unseen).
    fn extra_pieces(&mut self, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if let Move::EnPassant { from, to } = m {
            self.press_square(Square::from_coords(to.file(), from.rank()), FINGER, stop)?;
            self.run(PAUSE, stop)?;
        }
        Ok(())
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

    /// Only a queen can be told: the piece is left as the machine takes it.
    fn press_promotion(&mut self, role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if role == Role::Queen {
            Ok(())
        } else {
            Err(Halt::Stopped)
        }
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (self.shown_square(), None)
    }

    fn follows_extra_pieces(&self) -> bool {
        self.model != Model::ConstellationJr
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
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|r| r != Role::Queen) {
            return Err(Halt::Stopped);
        }
        pressure::play(self, position, m, stop)?;
        if self.model == Model::ConstellationJr {
            self.extra_pieces(m, stop)?;
        }
        Ok(())
    }

    /// Go: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Go, TAP, stop)?;
        self.run(TAP, stop)
    }

    /// The machine's move, made on its board; then a moment for the machine to take it in.
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let Shown { m, at } = pressure::answer(self, position, longest, stop)?;
        if self.model == Model::ConstellationJr {
            self.extra_pieces(m, stop).ok()?;
        }
        self.run(SETTLE, stop).ok()?;
        Some(Shown { m, at })
    }
}

/// The machine switched on and set to `level` (Ronco's interfaces: no New Game, the level set
/// if it is not the first).
fn switched_on(fresh: &Machine, level: Level, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    if level != m.model.first_level() {
        m.set_level(&level.to_string(), stop)?;
    }
    m.run(TAP, stop)?;
    Ok(m)
}

/// A Constellation Junior, Accord or Mentor 16 playing the side to move, kept in step with the
/// game.
#[derive(Clone, Debug)]
pub struct Novag6301 {
    model: Model,
    fresh: Machine,
    level: Level,
    follower: Follower<Machine>,
}

impl Novag6301 {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: on the Constellation
    /// Junior a number, `1` to `8` (`2` plays 5 s a move); on the Accord a square, `a1` to `c8`
    /// (`a1` 5 s a move); on the Mentor 16 a square, `a1` to `f8` (`d2` 5 s a move).
    pub fn new(model: Model, set: &[u8], level: &str) -> Novag6301 {
        Novag6301 {
            model,
            fresh: Machine::new(model, set),
            level: Level::of(model, level).unwrap_or(model.first_level()),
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

impl Engine for Novag6301 {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: a number (Constellation Junior) or a square (Accord, Mentor 16).
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = Level::of(self.model, value)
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
