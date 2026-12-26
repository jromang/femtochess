//! CXG's Sphinx Galaxy (1988), Sphinx Dominator (1989) and Sphinx Commander (1989), Frans
//! Morsch's program on an R65C02 at 4 MHz, made by Newcrest Technology. The hardware follows
//! MAME's driver (`src/mame/newcrest/dominator.cpp`, BSD-3-Clause, copyright hap, thanks to
//! Berger and Mr. Lars):
//!
//! - 8 KB of RAM, the 32 KB ROM at `$8000`;
//! - an NMI every 8192 cycles (about 488 a second);
//! - sixteen ports at `$4000`: eight read the board's ranks (a high bit per square pressed, or
//!   per piece seen on the Commander's magnet board), two the keys; writing one lights a row of
//!   LEDs;
//! - the Dominator and the Commander: a LED on each square (a row a rank) and a row of status
//!   LEDs (the promotion's piece among them); the Galaxy: a LED beside each rank and below each
//!   file, and status LEDs, in eight rows of three;
//! - a two-watch LCD on an LC7582, which play does not need.
//!
//! The ROMs are the user's own (`engines/retro/sdtor.zip`… on the card), never in this
//! repository.

use std::sync::Arc;

use crate::bus65::{Io65, Mem, Memory, Pins};
use crate::devices::leds::{Duty, LedMatrix};
use crate::devices::periodic::{Periodic, Pulse};
use crate::opponent::Program;
use crate::rom::VerifiedSet;
use shakmaty::{Bitboard, File, Rank, Role, Square};

pub use crate::follow::Halt;
use crate::r65c02::{Board, Core, Press};

models! {
    /// The machines of this family, by their MAME set.
    pub enum Model {
        Galaxy = "sgalaxy",
        GalaxyV200 = "sgalaxya",
        GalaxyV103 = "sgalaxyb",
        Dominator = "sdtor",
        DominatorV204 = "sdtora",
        Commander = "scmder",
    }
}

/// The CPU clock: 4 MHz.
pub const CLOCK: u64 = 4_000_000;

impl Model {
    /// The Galaxy's LEDs and keys (else the Dominator's).
    pub fn galaxy(self) -> bool {
        matches!(self, Model::Galaxy | Model::GalaxyV200 | Model::GalaxyV103)
    }

    /// The Commander's magnet board (else buttons).
    pub fn magnets(self) -> bool {
        self == Model::Commander
    }

    /// How long a pressed square reads pressed (MAME's sensor board delay: 150 ms), in cycles.
    fn delay(self) -> u64 {
        CLOCK * 150 / 1000
    }

    /// The 64 KB the CPU's addresses read, the set's ROM at `$8000` (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x8000]> {
        crate::image::placed(&[(0, set)])
    }

    /// The level New Game leaves it at, as the square pressed after Level (Ronco's interfaces).
    fn first_level(self) -> Square {
        if self == Model::Commander {
            Square::A3
        } else {
            Square::A2
        }
    }
}

/// The keys, as MAME's `IN.0` and `IN.1` ports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Move,
    TakeBack,
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
    MultiMove,
    Level,
    Hint,
    Replay,
    /// Library, Clear Board.
    Library,
    /// Sound, Colour.
    Sound,
    EnterPosition,
    NewGame,
}

impl Key {
    /// Its port and bit, on the Dominator and the Commander or on the Galaxy.
    fn port_bit(self, galaxy: bool) -> (usize, u8) {
        let (dominator, galaxy_key) = match self {
            Key::Move => ((0, 0x01), (0, 0x10)),
            Key::TakeBack => ((0, 0x02), (0, 0x20)),
            Key::Pawn => ((0, 0x04), (0, 0x40)),
            Key::Knight => ((0, 0x08), (0, 0x80)),
            Key::Bishop => ((0, 0x10), (0, 0x08)),
            Key::Rook => ((0, 0x20), (0, 0x04)),
            Key::Queen => ((0, 0x40), (0, 0x02)),
            Key::King => ((0, 0x80), (0, 0x01)),
            Key::MultiMove => ((1, 0x01), (1, 0x10)),
            Key::Level => ((1, 0x02), (1, 0x20)),
            Key::Hint => ((1, 0x04), (1, 0x40)),
            Key::Replay => ((1, 0x08), (1, 0x80)),
            Key::Library => ((1, 0x10), (1, 0x08)),
            Key::Sound => ((1, 0x20), (1, 0x04)),
            Key::EnterPosition => ((1, 0x40), (1, 0x02)),
            Key::NewGame => ((1, 0x80), (1, 0x01)),
        };
        if galaxy { galaxy_key } else { dominator }
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    galaxy: bool,
    magnets: bool,
    keys: [u8; 2],
    /// The pieces the magnets see (Commander).
    occupied: Bitboard,
    /// The square pressed now (Dominator, Galaxy).
    pressed: Press,
    lamps: LedMatrix<128>,
    now: u64,
}

impl Io {
    /// Port `offset`: a rank of the board (bit n the file n), or the keys; inverted on the bus.
    #[inline]
    fn input(&self, offset: u16) -> u8 {
        let data = match offset {
            0..=7 if self.magnets => (self.occupied.0 >> (8 * offset)) as u8,
            0..=7 => self.pressed.rank(u32::from(offset)),
            8 | 9 => self.keys[usize::from(offset & 1)],
            _ => 0,
        };
        !data
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        if address >= 0x8000 {
            return mem.rom[usize::from(address) & 0x7fff];
        }
        if address < 0x2000 {
            return mem.ram[usize::from(address) & 0x1fff];
        }
        if address & 0xfff0 == 0x4000 {
            return self.input(address & 0x0f);
        }
        0
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        if address < 0x2000 {
            mem.ram[usize::from(address) & 0x1fff] = value;
            return;
        }
        // Writes from $4000 light a row of LEDs (on the Galaxy, $4008 and up drive the LCD);
        // $4010 drives the LCD and the speaker.
        if address & 0xfff0 == 0x4000 {
            let row = address & 0x0f;
            if !self.galaxy || row < 8 {
                self.lamps.drive(self.now, 1 << row, u32::from(value));
            }
        }
    }
}

impl Board for Io {
    fn set_now(&mut self, now: u64) {
        self.now = now;
    }

    fn set_interrupt(&mut self, pins: &mut Pins, on: bool) {
        pins.set_nmi(on);
    }

    fn next_event(&self) -> u64 {
        self.pressed.next_event()
    }

    fn service(&mut self, now: u64) {
        self.pressed.service(now);
    }
}

/// A Galaxy, Dominator or Commander, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
    /// The LEDs at the last look.
    last: Option<Duty<128>>,
}

debug_by_time!(Machine);

impl Machine {
    /// The machine switched on for the first time (its memory blank), its pieces in the
    /// starting position, from its set's ROM (`rom::load_set`).
    pub fn new(model: Model, set: &VerifiedSet) -> Machine {
        let mut mem = Memory::new(model.image(set.bytes()), 0x2000);
        mem.map.ram(0x0000, 0x1fff, usize::from);
        mem.map.rom(0x8000, 0xffff, |a| usize::from(a & 0x7fff));
        let io = Io {
            galaxy: model.galaxy(),
            magnets: model.magnets(),
            keys: [0; 2],
            occupied: Bitboard::from_rank(Rank::First)
                | Bitboard::from_rank(Rank::Second)
                | Bitboard::from_rank(Rank::Seventh)
                | Bitboard::from_rank(Rank::Eighth),
            pressed: Press::default(),
            lamps: LedMatrix::new(8),
            now: 0,
        };
        // The NMI from a 4020's output: a pulse every 8192 cycles.
        Machine {
            model,
            core: Core::new(mem, io, CLOCK, Pulse::new(Periodic::every(0x2000), 1)),
            last: None,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (port, bit) = key.port_bit(self.model.galaxy());
        self.core.board().keys[port & 1] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board().keys[port & 1] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Presses `square`, then waits for the rest of `seconds`: a button pressed for a moment;
    /// on the Commander the square's sensor turned over for two thirds of the time, as MAME's
    /// sensor board does when it is told to.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        if !self.model.magnets() {
            let until = self.core.cycles() + self.model.delay();
            self.core.board().pressed = Press {
                square: Some(square),
                until,
            };
            return self.run(seconds, stop);
        }
        self.core.board().occupied.toggle(square);
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board().occupied.toggle(square);
        self.run(seconds / 3.0, stop)
    }

    /// Lifts the piece on `square` (or puts one there), then waits `seconds` (Commander).
    pub fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.core.board().occupied.set(square, occupied);
        self.run(seconds, stop)
    }

    /// The LEDs since the last look: on the Dominator and the Commander a row a rank (8 the
    /// status LEDs), a column a file; on the Galaxy row n has the n-th file's LED in column 4,
    /// the rank n + 1's in column 5, status LEDs in column 6.
    pub fn leds(&mut self) -> Duty<128> {
        let now = self.core.cycles();
        self.core.board().lamps.look(now)
    }
}

// ---- The machine as an engine ----

use shakmaty::{Chess, Move};

use crate::follow::{Clocked, Hands, Shown};
use crate::player::sensory::{self, FINGER, LOOK, PAUSE, Sensory};

/// An LED on for this share of a look is lit.
const LIT: f32 = 0.03;
/// A short press, as Ronco's interfaces press keys and squares while setting a level.
const TAP: f64 = 0.5;

/// A level: the square pressed after Level (`a1` to `g8`).
fn level_square(level: &str) -> Option<Square> {
    let level = level.trim().to_ascii_lowercase();
    let mut chars = level.chars();
    let file = File::from_char(chars.next()?)?;
    let rank = Rank::from_char(chars.next()?)?;
    (chars.next().is_none() && file < File::H).then(|| Square::from_coords(file, rank))
}

impl Machine {
    /// Sets the level as Ronco's interfaces do: Level, the level's square (with a pause before
    /// and after, as his plugin switches its sensor board over to pressing), Level.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(square) = level_square(level) else {
            return Ok(());
        };
        self.press(Key::Level, TAP, stop)?;
        self.run(TAP, stop)?;
        self.press_square(square, TAP, stop)?;
        self.run(TAP, stop)?;
        self.press(Key::Level, TAP, stop)
    }
}

impl Sensory for Machine {
    fn magnets(&self) -> bool {
        self.model.magnets()
    }

    /// The Commander shows its move's two squares in turn, each for a second or so: a look
    /// lasts long enough to see both.
    fn look_time(&self) -> f64 {
        if self.model.magnets() { 1.5 } else { LOOK }
    }

    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::press_square(self, square, seconds, stop)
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

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = match role {
            Role::Rook => Key::Rook,
            Role::Bishop => Key::Bishop,
            Role::Knight => Key::Knight,
            _ => Key::Queen,
        };
        self.press(key, FINGER, stop)
    }

    fn look(&mut self) -> Bitboard {
        let leds = self.leds();
        self.last = Some(leds);
        let mut lit = Bitboard::EMPTY;
        for r in 0..8usize {
            for f in 0..8usize {
                let on = if self.model.galaxy() {
                    leds.duty(f, 4) > LIT && leds.duty(r, 5) > LIT
                } else {
                    leds.duty(r, f) > LIT
                };
                if on {
                    lit.add(Square::from_coords(
                        File::new(f as u32),
                        Rank::new(r as u32),
                    ));
                }
            }
        }
        lit
    }

    /// The status LED of the promotion's piece at the last look: on the Dominator row 8, columns 4 (queen), 3,
    /// 2, 1 (knight); on the Galaxy column 6, rows 4 (queen) to 1 (Ronco's interfaces).
    fn promotion(&mut self, _to: Square) -> Option<Role> {
        let leds = self.last?;
        let lit = |n: usize| {
            if self.model.galaxy() {
                leds.duty(n, 6) > LIT
            } else {
                leds.duty(8, n) > LIT
            }
        };
        [
            (4, Role::Queen),
            (3, Role::Rook),
            (2, Role::Bishop),
            (1, Role::Knight),
        ]
        .into_iter()
        .find(|&(n, _)| lit(n))
        .map(|(_, role)| role)
    }

    /// Once its promotion's piece is read, the square it goes to is pressed again (Ronco's
    /// interfaces).
    fn after_promotion(&mut self, to: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model.magnets() {
            self.set_square(to, false, PAUSE, stop)?;
            self.set_square(to, true, FINGER, stop)
        } else {
            self.press_square(to, FINGER, stop)
        }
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
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        sensory::play(self, position, m, stop)
    }

    /// Move: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Move, TAP, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        sensory::answer(self, position, longest, stop)
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = Square;

    /// `Level`: the square pressed after Level, `a1` to `g8`.
    fn level(&self, text: &str) -> Option<Square> {
        level_square(text)
    }

    fn first_level(&self) -> Square {
        self.model.first_level()
    }

    /// The machine switched on and set to `level` (Ronco's interfaces: no New Game).
    fn begin(&mut self, level: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1.0, stop)?;
        if level != self.model.first_level() {
            self.set_level(&level.to_string(), stop)?;
        }
        Ok(())
    }
}
