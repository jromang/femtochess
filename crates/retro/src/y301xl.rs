//! Yeno's 301 XL (1988), a program by Intelligent Chess Software (© 1988 Bray) on an HD6301X0 at
//! 8 MHz ([`crate::cpu::hd6301`]). The hardware follows MAME's driver (`src/mame/yeno/
//! 301xl.cpp`, BSD-3-Clause, copyright hap, thanks to Berger and Sean Riddle):
//!
//! - the program in the MCU's 4 KB of mask ROM, its 192 bytes of RAM; it sounds its beeper from
//!   the TRAP of an undefined opcode;
//! - a button board: port 6 selects its files (a low bit each), P40 and P41 the two rows of keys,
//!   port 2 reads them (a low bit per pressed square, a rank a bit, or per pressed key);
//! - 16 LEDs in a matrix, their columns from port 6, their rows from P44 (one beside each file)
//!   and P45 (one beside each rank).
//!
//! The program follows the moving pieces only: a castling's rook is moved unseen, and it always
//! promotes to a queen.
//!
//! The ROM is the user's own (`engines/retro/y301xl.zip` on the card), never in this repository.

use std::sync::Arc;

use shakmaty::{File, Rank, Role, Square};

use crate::bus8::{Io63, Map};
use crate::cpu::hd6301::{Cpu, Variant};
pub use crate::follow::Halt;
use crate::hitachi::{Core, Lamps, Lights, Memories, Squares};
use crate::opponent::{Program, number_in};
use crate::rom::VerifiedSet;

models! {
    /// The machines of this driver, by their MAME set.
    pub enum Model {
        Yeno301Xl = "y301xl",
    }
}

/// The crystal: 8 MHz.
pub const CRYSTAL: u64 = 8_000_000;

impl Model {
    /// The 4 KB of mask ROM at `$F000`, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x1000]> {
        crate::image::placed(&[(0, set)])
    }
}

/// The keys, as MAME's `IN.0` and `IN.1` rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
    Sound,
    Play,
    TakeBack,
    Level,
    New,
    SetUp,
    Black,
    White,
}

impl Key {
    fn row_bit(self) -> (usize, u8) {
        match self {
            Key::Pawn => (0, 0x01),
            Key::Knight => (0, 0x02),
            Key::Bishop => (0, 0x04),
            Key::Rook => (0, 0x08),
            Key::Queen => (0, 0x10),
            Key::King => (0, 0x20),
            Key::Sound => (1, 0x01),
            Key::Play => (1, 0x02),
            Key::TakeBack => (1, 0x04),
            Key::Level => (1, 0x08),
            Key::New => (1, 0x10),
            Key::SetUp => (1, 0x20),
            Key::Black => (1, 0x40),
            Key::White => (1, 0x80),
        }
    }
}

/// The I/O.
#[derive(Clone)]
struct Io {
    /// The selected files, high when selected (the LEDs' columns).
    mux: u8,
    /// Port 4: the rows of keys (P40, P41) and of LEDs (P44, P45, P42), low when selected.
    control: u8,
    keys: [u8; 2],
    squares: Squares,
    lamps: Lamps,
    now: u64,
}

impl Io {
    fn drive_lamps(&mut self) {
        let rows = !self.control;
        let select = (rows >> 4 & 3) | (rows & 4);
        self.lamps
            .drive(self.now, u16::from(select), u16::from(self.mux));
    }
}

impl Io63 for Io {
    fn port_read(&mut self, _now: u64, port: u8) -> u8 {
        if port != 2 {
            return 0xff;
        }
        let mut data = 0;
        for (line, &keys) in self.keys.iter().enumerate() {
            if self.control & (1 << line) == 0 {
                data |= keys;
            }
        }
        for file in 0..8u32 {
            if self.mux & (1 << file) != 0 {
                data |= self.squares.pressed_on_file(file);
            }
        }
        !data
    }

    fn port_write(&mut self, now: u64, port: u8, value: u8) {
        self.now = now;
        match port {
            4 => {
                self.control = value;
                self.drive_lamps();
            }
            6 => {
                self.mux = !value;
                self.drive_lamps();
            }
            _ => {}
        }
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

/// A 301 XL, its time counted in its E cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
    looked: u64,
}

debug_by_time!(Machine);

impl Machine {
    /// The machine switched on for the first time (its memory blank), its pieces in the
    /// starting position, from its set's ROM (`rom::load_set`).
    pub fn new(model: Model, set: &VerifiedSet) -> Machine {
        let io = Io {
            mux: 0,
            control: 0xff,
            keys: [0; 2],
            squares: Squares::default(),
            lamps: Lamps::default(),
            now: 0,
        };
        // The mask ROM at $F000.
        let memories = Memories {
            map: Map::new().window(0xf000..0x1_0000, 0),
            rom: model.image(set.bytes()),
            ram: 0,
        };
        Machine {
            model,
            core: Core::new(Variant::Hd6301X0, io, CRYSTAL, memories),
            looked: 0,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (row, bit) = key.row_bit();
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
        let until = self.core.cycles() + self.core.cycles_in(PRESSED);
        let squares = &mut self.core.board.squares;
        squares.pressed = Some(square);
        squares.until = until;
        self.run(seconds, stop)
    }

    /// The LEDs since the last look: row 0 the files' (column 0 the a-file), row 1 the ranks'
    /// (column 0 the first), row 2 the green LED's.
    pub fn leds(&mut self) -> Lights {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        self.core.board.lamps.take(since, now)
    }
}

// ---- The machine as an engine ----

use shakmaty::{Chess, Move};

use crate::follow::{Clocked, Hands, Shown};
use crate::player::pressure::{self, FINGER, PAUSE, PressureBoard};

/// An LED on for this share of a look is lit.
const LIT: f32 = 0.03;
/// A short press, as Ronco's interface presses Level.
const TAP: f64 = 0.5;
/// The levels, 1 to 16.
const LEVELS: u8 = 16;

impl Machine {
    /// The square the LEDs show: one file's LED and one rank's.
    fn lit_square(leds: &Lights) -> Option<Square> {
        let file = (0..8usize).filter(|&f| leds.duty(0, f) > LIT);
        let rank = (0..8usize).filter(|&r| leds.duty(1, r) > LIT);
        let (mut file, mut rank) = (file.peekable(), rank.peekable());
        let (f, r) = (file.next()?, rank.next()?);
        (file.next().is_none() && rank.next().is_none())
            .then(|| Square::from_coords(File::new(f as u32), Rank::new(r as u32)))
    }

    /// Sets the level of a machine just switched on (at level 1), as Ronco's interface does:
    /// Level pressed once per level up from the first; the first press only shows the level when
    /// the h-file's LED is lit, as it is once the machine is on.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(n) = number_in(level, 1..=LEVELS).filter(|&n| n > 1) else {
            return Ok(());
        };
        self.leds();
        self.run(TAP, stop)?;
        let showing = self.leds().duty(0, 7) <= LIT;
        let presses = if showing { n - 1 } else { n };
        for _ in 0..presses {
            self.press(Key::Level, TAP, stop)?;
        }
        Ok(())
    }

    /// The level the rank LEDs show after Level, from 1 to 8 (levels 9 to 16 show as 1 to 8).
    pub fn shown_level(&mut self) -> u8 {
        let leds = self.leds();
        (0..8).filter(|&r| leds.duty(1, r) > LIT).count() as u8
    }
}

impl PressureBoard for Machine {
    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::press_square(self, square, seconds, stop)
    }

    /// The program promotes to a queen and asks for no key; it cannot be told another piece.
    fn press_promotion(&mut self, role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if role == Role::Queen {
            Ok(())
        } else {
            Err(Halt::Crashed)
        }
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (Machine::lit_square(&self.leds()), None)
    }

    /// A castling's rook is moved unseen; a pawn taken en passant is pressed by the machine's
    /// hands themselves (see [`Hands::answer`]).
    fn follows_extra_pieces(&self) -> bool {
        false
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.run(seconds, stop)
    }

    fn seconds(&self) -> f64 {
        self.core.seconds()
    }
}

impl Hands for Machine {
    /// The other side's move: the piece's square and the one it goes to pressed, a pawn taken en
    /// passant pressed too; a castling's rook moved unseen (Ronco's interface). An
    /// under-promotion cannot be told: the machine stops following the game.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        pressure::play(self, position, m, stop)?;
        self.taken_pawn(m, stop)
    }

    /// Play: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Play, TAP, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let Shown { m, at } = pressure::answer(self, position, longest, stop)?;
        self.taken_pawn(m, stop).ok()?;
        Some(Shown { m, at })
    }
}

impl Machine {
    /// Presses the square of a pawn taken en passant, as Ronco's plugin does.
    fn taken_pawn(&mut self, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if let Move::EnPassant { from, to } = m {
            Machine::press_square(
                self,
                Square::from_coords(to.file(), from.rank()),
                FINGER,
                stop,
            )?;
            Machine::run(self, PAUSE, stop)?;
        }
        Ok(())
    }
}

/// How long the machine takes to wake when it is switched on (seconds).
pub const WAKING: f64 = 1.0;

impl Program for Machine {
    type Model = Model;
    type Level = u8;

    /// `Level`: `1` to `16`.
    fn level(&self, text: &str) -> Option<u8> {
        number_in(text, 1..=LEVELS)
    }

    fn first_level(&self) -> u8 {
        1
    }

    /// The machine switched on and set to `level` (Ronco's interface: a moment to wake, Level
    /// pressed up to the level).
    fn begin(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(WAKING, stop)?;
        self.set_level(&level.to_string(), stop)?;
        self.run(PAUSE, stop)?;
        Ok(())
    }
}
