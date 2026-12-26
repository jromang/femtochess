//! Richard Lang's Cyrus program (1982–1984), written for Intelligent Software before he joined
//! Hegener + Glaser, on two Z80 machines with a magnetic board: La Régence (France Double R,
//! 1982; sold in Germany as the TSB 4) and Newcrest's Chess 2001 (CXG, 1984). The hardware
//! follows MAME's drivers (`src/mame/chess/regence.cpp`, `src/mame/newcrest/chess2001.cpp`,
//! BSD-3-Clause, copyright hap, thanks to Berger):
//!
//! - La Régence: a Z80A at 4 MHz, three 4 KB ROMs at `$0000`, `$4000` and `$8000`, 2 KB of
//!   battery-backed RAM at `$D000`, an IRQ 448 times a second from a 555 (held until taken);
//!   `$F000` selects a file of the board, a row of LEDs or a line of keys (bits 0 to 3) and
//!   reads it, `$F800` writes the LEDs of the row;
//! - the Chess 2001: a Z80 at 4 MHz, 16 KB of ROM, 2 KB of RAM at `$4000`, an IRQ 568 times a
//!   second (16.6 µs); `$8000` reads the selected line (inverted), its writes select the line
//!   (bits 0 to 3, a 74145) and one LED of its row (bits 4 to 7, an MC14028);
//! - a board of magnetic sensors (read a file at a time, bit 0 the eighth rank), a LED on each
//!   square.
//!
//! The ROMs are the user's own (`engines/retro/regence.zip`… on the card), never in this
//! repository.

use std::sync::Arc;

use shakmaty::{Bitboard, Chess, File, Move, Rank, Role, Square};

use crate::cpu::bus8::{Io80, Map, Memory, Pins80};
use crate::cpu::run::run80::{Line, Memories, Signal, Timebase};
use crate::cpu::z80;
use crate::devices::led_sampler::{LedSampler, Lit};
pub use crate::follow::Halt;
use crate::opponent::Program;
use crate::rom::VerifiedSet;

models! {
    /// The machines of these drivers, by their MAME set.
    pub enum Model {
        Regence = "regence",
        Chess2001 = "ch2001",
    }
}

/// The CPU clock: 4 MHz.
pub(crate) const CLOCK: u32 = 4_000_000;

impl Model {
    /// The ROM, 16 KB, from the set's ROM (`rom::load_set`): La Régence's three 4 KB ROMs one
    /// after the other (the program reads them at `$0000`, `$4000` and `$8000`), the Chess
    /// 2001's from `$0000`.
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x4000]> {
        crate::image::placed(&[(0, set)])
    }
}

/// The keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    King,
    Queen,
    Rook,
    Bishop,
    Knight,
    Pawn,
    White,
    Black,
    SetUp,
    TakeBack,
    NewGame,
    Level,
    /// Move (Régence: Marche/Arrêt): the machine moves, or stops thinking.
    Move,
    Sound,
    /// The Chess 2001's.
    Forward,
    Hint,
}

impl Key {
    /// The key's line (0 or 1) and bit.
    fn line_bit(self, model: Model) -> (usize, u8) {
        match model {
            Model::Regence => match self {
                Key::SetUp => (0, 0x01),
                Key::TakeBack => (0, 0x02),
                Key::NewGame => (0, 0x04),
                Key::King => (0, 0x08),
                Key::Queen => (0, 0x10),
                Key::Rook => (0, 0x20),
                Key::Bishop => (0, 0x40),
                Key::Sound => (1, 0x01),
                Key::Level => (1, 0x02),
                Key::Move => (1, 0x04),
                Key::Black => (1, 0x08),
                Key::White => (1, 0x10),
                Key::Pawn => (1, 0x20),
                Key::Knight => (1, 0x40),
                Key::Forward | Key::Hint => (1, 0),
            },
            Model::Chess2001 => match self {
                Key::Black => (0, 0x01),
                Key::King => (0, 0x02),
                Key::Queen => (0, 0x04),
                Key::Rook => (0, 0x08),
                Key::Bishop => (0, 0x10),
                Key::Knight => (0, 0x20),
                Key::Pawn => (0, 0x40),
                Key::White => (0, 0x80),
                Key::SetUp => (1, 0x01),
                Key::NewGame => (1, 0x02),
                Key::TakeBack => (1, 0x04),
                Key::Forward => (1, 0x08),
                Key::Hint => (1, 0x10),
                Key::Move => (1, 0x20),
                Key::Level => (1, 0x40),
                Key::Sound => (1, 0x80),
            },
        }
    }
}

/// The I/O.
#[derive(Clone)]
struct Io<const CHESS2001: bool> {
    /// The line selected: 0 to 7 a file of the board and a row of LEDs, 8 and 9 the keys.
    mux: u8,
    led_data: u8,
    /// Each file's occupied squares: bit n for rank 8 − n (as the program reads them).
    files: [u8; 8],
    keys: [u8; 2],
    leds: LedSampler<32, 512>,
}

impl<const CHESS2001: bool> Io<CHESS2001> {
    /// The selected line: a file's pieces (bit 0 the eighth rank) or keys, a set bit each.
    #[inline]
    fn line(&self) -> u8 {
        match self.mux {
            0..=7 => self.files[usize::from(self.mux)],
            8 | 9 => self.keys[usize::from(self.mux - 8)],
            _ => 0,
        }
    }

    /// What serves each page: La Régence's three ROMs at `$0000`, `$4000` and `$8000`, its RAM
    /// at `$D000`; the Chess 2001's ROM at `$0000`, its RAM at `$4000` (mirrored to `$7FFF`).
    fn map() -> Map {
        if CHESS2001 {
            Map::new()
                .window(0x0000..0x4000, 0)
                .ram(0x4000..0x8000, 0, 0x7ff)
        } else {
            Map::new()
                .window(0x0000..0x1000, 0)
                .rom(0x4000..0x5000, 0x1000, u32::MAX)
                .rom(0x8000..0x9000, 0x2000, u32::MAX)
                .ram(0xd000..0xd800, 0, u32::MAX)
        }
    }
}

impl<const CHESS2001: bool> Io80 for Io<CHESS2001> {
    fn read(&mut self, _memory: &mut Memory<'_>, _pins: &mut Pins80, address: u16) -> u8 {
        if CHESS2001 {
            match address >> 14 {
                2 => !self.line(),
                _ => 0,
            }
        } else {
            match address {
                0xf000 => self.line(),
                _ => 0,
            }
        }
    }

    fn write(&mut self, _memory: &mut Memory<'_>, _pins: &mut Pins80, address: u16, value: u8) {
        if CHESS2001 {
            if address >> 14 == 2 {
                self.mux = value & 0x0f;
                self.led_data = (1u16 << (value >> 4)) as u8;
            }
        } else {
            match address {
                0xf000 => self.mux = value & 0x0f,
                0xf800 => self.led_data = value,
                _ => {}
            }
        }
    }

    fn sample(&mut self) {
        self.leds
            .sample(1 << (self.mux & 15), u32::from(self.led_data));
    }
}

/// A Z80 and its board.
#[derive(Clone)]
struct Run<B> {
    cpu: z80::Cpu,
    memories: Memories,
    io: B,
    time: Timebase,
}

impl<B: Io80> Run<B> {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let mut bus = self.memories.bus(&mut self.io);
        self.time.run(&mut self.cpu, &mut bus, seconds, stop)
    }
}

/// The machine's board, of its model's kind.
#[derive(Clone)]
enum Hardware {
    Regence(Box<Run<Io<false>>>),
    Chess2001(Box<Run<Io<true>>>),
}

macro_rules! with_run {
    ($hw:expr, $run:ident => $body:expr) => {
        match $hw {
            Hardware::Regence($run) => $body,
            Hardware::Chess2001($run) => $body,
        }
    };
}

/// A Cyrus machine, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    hw: Hardware,
    /// The square a piece was last put down on, if the last hand was a piece put down.
    put: Option<Square>,
}

debug_by_time!(Machine);

impl Machine {
    /// The machine switched on, from its set's ROM (`rom::load_set`).
    pub fn new(model: Model, set: &VerifiedSet) -> Machine {
        fn run<const C: bool>(rom: Arc<[u8; 0x4000]>, signal: Signal) -> Box<Run<Io<C>>> {
            Box::new(Run {
                cpu: z80::Cpu::new(),
                memories: Memories::new(Io::<C>::map(), rom, vec![0; 0x800]),
                io: Io {
                    mux: 0,
                    led_data: 0,
                    // The pieces at the start: the first two ranks and the last two.
                    files: [0xc3; 8],
                    keys: [0; 2],
                    leds: LedSampler::default(),
                },
                time: Timebase::new(CLOCK, Some(signal)),
            })
        }
        let rom = model.image(set.bytes());
        let hw = match model {
            // The IRQ: 448 times a second, held until taken.
            Model::Regence => {
                Hardware::Regence(run(rom, Signal::new(Line::HoldIrq, CLOCK, 448, 1)))
            }
            // The IRQ: 568 times a second, 16.6 µs.
            Model::Chess2001 => {
                Hardware::Chess2001(run(rom, Signal::new(Line::Irq, CLOCK, 568, 66)))
            }
        };
        Machine {
            model,
            hw,
            put: None,
        }
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (line, bit) = key.line_bit(self.model);
        with_run!(&mut self.hw, r => r.io.keys[line & 1] |= bit);
        self.run(seconds * 2.0 / 3.0, stop)?;
        with_run!(&mut self.hw, r => r.io.keys[line & 1] &= !bit);
        self.run(seconds / 3.0, stop)
    }

    /// Lifts the piece on `square` (or puts one there), then waits `seconds`.
    pub(crate) fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let bit = 1 << (7 - u32::from(square.rank()));
        let file = usize::from(square.file());
        with_run!(&mut self.hw, r => {
            if occupied {
                r.io.files[file] |= bit;
            } else {
                r.io.files[file] &= !bit;
            }
        });
        self.put = occupied.then_some(square);
        self.run(seconds, stop)
    }

    /// The LEDs lit over the look since the last call: a row a line (0 to 7 the files), a
    /// column bit for each LED (bit n for the rank 8 − n on the board).
    fn lit(&mut self) -> Lit {
        with_run!(&mut self.hw, r => r.io.leds.take_bright(500, 8))
    }

    /// The board's LEDs lit over the look since the last call.
    pub(crate) fn leds(&mut self) -> Bitboard {
        let lit = self.lit();
        let mut squares = Bitboard::EMPTY;
        for file in 0..8u32 {
            let column = lit.row(file as usize);
            for rank in 0..8u32 {
                if column & (1 << (7 - rank)) != 0 {
                    squares.add(Square::from_coords(File::new(file), Rank::new(rank)));
                }
            }
        }
        squares
    }
}

// ---- The machine as an engine ----

use crate::follow::{Clocked, FollowError, Hands, Shown};
use crate::player::sensory::{self, FINGER, Sensory};

/// A short press, as Ronco's interfaces press keys while setting a level (a longer one
/// repeats on the Chess 2001).
const TAP: f64 = 0.3;

/// A level of the table: La Régence's 1 to 8, the Chess 2001's 1 to 12.
fn level_number(model: Model, level: &str) -> Option<u8> {
    let highest = if model == Model::Regence { 8 } else { 12 };
    crate::opponent::number_in(level, 1..=highest)
}

impl Machine {
    /// The level the LEDs show after Level (Ronco's interfaces): La Régence lights as many LEDs
    /// of the a-file; the Chess 2001 as many of the h-file, or above 8 the g-file's from the
    /// eighth rank down.
    fn level_shown(&mut self, stop: &dyn Fn() -> bool) -> Result<u8, Halt> {
        self.lit();
        self.run(0.25, stop)?;
        let lit = self.lit();
        Ok(match self.model {
            Model::Regence => lit.row(0).count_ones() as u8,
            Model::Chess2001 => match (lit.row(7) & 0xff).count_ones() {
                0 => 8 + (lit.row(6) & 0xf0).count_ones() as u8,
                n => n as u8,
            },
        })
    }

    /// Sets the level as Ronco's interfaces do: Level until the LEDs show it. Whether they did.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        let Some(n) = level_number(self.model, level) else {
            return Ok(false);
        };
        for _ in 0..14 {
            self.press(Key::Level, TAP, stop)?;
            if self.level_shown(stop)? == n {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The key of a promotion's piece.
    fn piece_key(role: Role) -> Key {
        match role {
            Role::Rook => Key::Rook,
            Role::Bishop => Key::Bishop,
            Role::Knight => Key::Knight,
            _ => Key::Queen,
        }
    }
}

impl Sensory for Machine {
    fn magnets(&self) -> bool {
        true
    }

    fn press_square(
        &mut self,
        _square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.run(seconds, stop)
    }

    fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::set_square(self, square, occupied, seconds, stop)
    }

    /// The piece's key.
    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Machine::piece_key(role), FINGER, stop)
    }

    fn look(&mut self) -> Bitboard {
        self.leds()
    }

    /// The piece's square flashes, a little faster than once a second.
    fn look_time(&self) -> f64 {
        1.5
    }

    /// La Régence's own promotion, asked once the pawn is down (Ronco's interface): each
    /// piece's key, queen, knight, bishop, rook, until the promotion square's LED lights; the
    /// Chess 2001 promotes to a queen.
    fn promotion(&mut self, to: Square) -> Result<Option<Role>, Halt> {
        if self.model == Model::Chess2001 {
            return Ok(Some(Role::Queen));
        }
        if self.put != Some(to) {
            // Not yet: the pawn is not down.
            return Ok(None);
        }
        for role in [Role::Queen, Role::Knight, Role::Bishop, Role::Rook] {
            self.press(Machine::piece_key(role), TAP, &|| false)?;
            for _ in 0..5 {
                self.lit();
                self.run(0.1, &|| false)?;
                if self.leds().contains(to) {
                    return Ok(Some(role));
                }
            }
        }
        Ok(Some(Role::Queen))
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        with_run!(&mut self.hw, r => r.run(seconds, stop))
    }

    fn seconds(&self) -> f64 {
        with_run!(&self.hw, r => r.time.seconds())
    }
}

impl Hands for Machine {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        sensory::play(self, position, m, stop)
    }

    /// Move: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Move, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        sensory::answer(self, position, longest, stop)
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = String;

    /// `Level`: La Régence's `1` to `8`, the Chess 2001's `1` to `12`.
    fn level(&self, text: &str) -> Option<String> {
        level_number(self.model, text).map(|n| n.to_string())
    }

    fn first_level(&self) -> String {
        "2".to_owned()
    }

    /// The machine switched on, its game new and set to `level` (Ronco's interfaces: La Régence's
    /// Set Up and New Game, the Chess 2001's New Game; the level unless it is the one the machine
    /// starts at, 2).
    fn begin(&mut self, level: String, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1.0, stop)?;
        if self.model == Model::Regence {
            self.press(Key::SetUp, 1.0, stop)?;
        }
        self.press(Key::NewGame, 1.0, stop)?;
        self.run(1.0, stop)?;
        if level_number(self.model, &level) != Some(2) {
            self.set_level(&level, stop)?;
        }
        Ok(())
    }
}
