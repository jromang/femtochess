//! Kaare Danielsen's Enterprise program for CXG's Super Enterprise (1986), models 210 and 210.C,
//! on an HD6301Y0 at 8 MHz ([`crate::cpu::hd6301`]), made by Newcrest Technology. The hardware
//! follows MAME's driver (`src/mame/newcrest/senterprise.cpp`, BSD-3-Clause, copyright hap,
//! thanks to Sean Riddle and Berger):
//!
//! - the program in the MCU's 16 KB of mask ROM, 2 KB of RAM at `$4000` (mirrored to `$7FFF`);
//! - a button board: port 6 selects its ranks (a low bit each), port 5 reads them (a low bit per
//!   pressed square, a file a bit); port 2 reads two rows of keys through the same selection,
//!   and the 210's frequency selection;
//! - 24 LEDs in three rows chosen by P23 to P25, their columns by port 6: a LED beside each
//!   rank, below each file, and status LEDs (a promotion's piece among them);
//! - the 210.C's LCD clocks on a Sanyo LC7580, which play does not need.
//!
//! The ROMs are the user's own (`engines/retro/senterp.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Bitboard, File, Rank, Role, Square};

use crate::cpu::hd6301::{Bus, Cpu, Variant};
pub use crate::follow::Halt;
use crate::hitachi::{Board, Core, Lamps, Lights, Squares};

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// The model 210.
    SuperEnterprise,
    /// The model 210.C, with LCD clocks.
    SuperEnterpriseC,
}

/// The crystal: 8 MHz.
pub const CRYSTAL: u64 = 8_000_000;

impl Model {
    pub const ALL: [Model; 2] = [Model::SuperEnterprise, Model::SuperEnterpriseC];

    /// The MAME set, the name on the card (`senterp.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::SuperEnterprise => "senterp",
            Model::SuperEnterpriseC => "senterpc",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::SuperEnterprise => "Super Enterprise 1986",
            Model::SuperEnterpriseC => "Super Enterprise 210.C 1986",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The 16 KB of mask ROM at `$C000`, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x4000]> {
        crate::hitachi::image(&[(0, set)])
    }
}

/// The keys, as MAME's `IN.0` and `IN.1` rows: (row, bit).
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
    /// Time (210), Replay (210.C).
    Time,
    /// Library / Clear Board.
    Library,
    /// Sound / Color.
    Sound,
    EnterPosition,
    NewGame,
}

impl Key {
    fn row_bit(self) -> (usize, u8) {
        match self {
            Key::Move => (0, 0x01),
            Key::TakeBack => (0, 0x02),
            Key::Pawn => (0, 0x04),
            Key::Knight => (0, 0x08),
            Key::Bishop => (0, 0x10),
            Key::Rook => (0, 0x20),
            Key::Queen => (0, 0x40),
            Key::King => (0, 0x80),
            Key::MultiMove => (1, 0x01),
            Key::Level => (1, 0x02),
            Key::Hint => (1, 0x04),
            Key::Time => (1, 0x08),
            Key::Library => (1, 0x10),
            Key::Sound => (1, 0x20),
            Key::EnterPosition => (1, 0x40),
            Key::NewGame => (1, 0x80),
        }
    }

    /// The key of a promotion's piece.
    fn of_role(role: Role) -> Key {
        match role {
            Role::Rook => Key::Rook,
            Role::Bishop => Key::Bishop,
            Role::Knight => Key::Knight,
            _ => Key::Queen,
        }
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    rom: Arc<[u8; 0x4000]>,
    ram: [u8; 0x800],
    /// The selected ranks and key columns, high when selected (the LEDs' columns).
    mux: u8,
    /// The LEDs' rows, high when selected.
    rows: u8,
    keys: [u8; 2],
    /// P26 and P27: the 210's frequency selection.
    freq: u8,
    squares: Squares,
    lamps: Lamps,
    now: u64,
}

impl Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        if address >= 0xc000 {
            return self.rom[usize::from(address) & 0x3fff];
        }
        if address >= 0x4000 {
            return self.ram[usize::from(address) & 0x7ff];
        }
        0
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        if (0x4000..0x8000).contains(&address) {
            self.ram[usize::from(address) & 0x7ff] = value;
        }
    }

    fn port_read(&mut self, port: u8) -> u8 {
        match port {
            2 => {
                let mut data = self.freq;
                for (i, &keys) in self.keys.iter().enumerate() {
                    if self.mux & keys != 0 {
                        data |= 1 << i;
                    }
                }
                !data
            }
            5 => {
                let mut data = 0;
                for rank in 0..8u32 {
                    if self.mux & (1 << rank) != 0 {
                        data |= self.squares.pressed_on_rank(rank);
                    }
                }
                !data
            }
            _ => 0xff,
        }
    }

    fn port_write(&mut self, port: u8, value: u8) {
        match port {
            2 => {
                self.rows = !value >> 3 & 7;
                self.lamps
                    .drive(self.now, u16::from(self.rows), u16::from(self.mux));
            }
            6 => {
                self.mux = !value;
                self.lamps
                    .drive(self.now, u16::from(self.rows), u16::from(self.mux));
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

/// How long a pressed square reads pressed (MAME's sensor board delay: 150 ms), in seconds.
const PRESSED: f64 = 0.15;

/// A Super Enterprise, its time counted in its E cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
    looked: u64,
    /// The LEDs at the last look.
    last: Option<Lights>,
    /// The board is turned around: the machine plays White from the top.
    turned: bool,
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
    /// The machine switched on for the first time (its memory blank), its pieces in the
    /// starting position, from its set's ROM (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let io = Io {
            rom: model.image(set),
            ram: [0; 0x800],
            mux: 0,
            rows: 0,
            keys: [0; 2],
            // MAME's custom inputs: P27 active low (reads 1 before the inversion).
            freq: if model == Model::SuperEnterprise {
                0x80
            } else {
                0
            },
            squares: Squares::default(),
            lamps: Lamps::default(),
            now: 0,
        };
        Machine {
            model,
            core: Core::new(Variant::Hd6301Y0, io, CRYSTAL),
            looked: 0,
            last: None,
            turned: false,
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
        let square = if self.turned {
            square.flip_vertical().flip_horizontal()
        } else {
            square
        };
        let until = self.core.cycles() + self.core.cycles_in(PRESSED);
        let squares = &mut self.core.board.squares;
        squares.pressed = Some(square);
        squares.until = until;
        self.run(seconds, stop)
    }

    /// The LEDs since the last look: row 0 the status LEDs, row 1 the ranks' (column 0 the
    /// first), row 2 the files' (column 0 the a-file).
    pub fn leds(&mut self) -> Lights {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        self.core.board.lamps.take(since, now)
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::r65c02::{self, FINGER, PAUSE, Sensory};

/// An LED on for this share of a look is lit.
const LIT: f32 = 0.03;
/// A short press, as Ronco's interface presses keys and squares while setting a level.
const TAP: f64 = 0.5;
/// The level the machine starts at.
const FIRST_LEVEL: Square = Square::A2;

/// A level: the square pressed after Level (`a1` to `e8`, `f1` to `f4`).
fn level_square(level: &str) -> Option<Square> {
    let level = level.trim().to_ascii_lowercase();
    let mut chars = level.chars();
    let file = File::from_char(chars.next()?)?;
    let rank = Rank::from_char(chars.next()?)?;
    (chars.next().is_none() && (file <= File::E || (file == File::F && rank <= Rank::Fourth)))
        .then(|| Square::from_coords(file, rank))
}

impl Machine {
    /// Sets the level as Ronco's interface does: Level, the level's square, Level; with a
    /// pause after each.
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

    /// The squares lit by a file's LED and a rank's, on the machine's board.
    fn lit_squares(leds: &Lights) -> Bitboard {
        let mut lit = Bitboard::EMPTY;
        for f in 0..8usize {
            if leds.duty(2, f) <= LIT {
                continue;
            }
            for r in 0..8usize {
                if leds.duty(1, r) > LIT {
                    lit.add(Square::from_coords(
                        File::new(f as u32),
                        Rank::new(r as u32),
                    ));
                }
            }
        }
        lit
    }

    /// The square the LEDs show (a level, after Level).
    pub fn shown_square(&mut self) -> Option<Square> {
        Machine::lit_squares(&self.leds()).single_square()
    }

    /// The promotion's piece the status LEDs showed at the last look.
    fn shown_promotion(&self) -> Option<Role> {
        let leds = self.last?;
        [
            (4, Role::Queen),
            (3, Role::Rook),
            (2, Role::Bishop),
            (1, Role::Knight),
        ]
        .into_iter()
        .find(|&(c, _)| leds.duty(0, c) > LIT)
        .map(|(_, role)| role)
    }
}

impl Sensory for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    fn magnets(&self) -> bool {
        false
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
        _square: Square,
        _occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.run(seconds, stop)
    }

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::of_role(role), TAP, stop)
    }

    fn look(&mut self) -> Bitboard {
        let leds = self.leds();
        self.last = Some(leds);
        let lit = Machine::lit_squares(&leds);
        if self.turned {
            lit.into_iter()
                .map(|s| s.flip_vertical().flip_horizontal())
                .collect()
        } else {
            lit
        }
    }

    /// The piece's status LED at the last look (Ronco's interface).
    fn promotion(&mut self, _to: Square) -> Option<Role> {
        self.shown_promotion()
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
    /// The other side's move; a promotion's piece key pressed between the pawn's two squares
    /// (Ronco's interface).
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (Some(role), Some(from)) = (m.promotion(), m.from()) else {
            return r65c02::play(self, position, m, stop);
        };
        self.press_square(from, FINGER, stop)?;
        self.run(PAUSE, stop)?;
        self.press(Key::of_role(role), TAP, stop)?;
        self.press_square(m.to(), FINGER, stop)
    }

    /// Move: the machine plays White from the top of the board, which is turned around
    /// (Ronco's interface).
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.turned = true;
        self.press(Key::Move, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        r65c02::answer(self, position, longest, stop)
    }
}

/// How long the machine takes to wake when it is switched on (seconds): a square pressed
/// sooner is not taken.
pub const WAKING: f64 = 4.0;

/// The machine switched on and set to `level` (Ronco's interface: a moment to wake, the level
/// set if it is not the first).
fn switched_on(fresh: &Machine, level: Square, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(WAKING, stop)?;
    if level != FIRST_LEVEL {
        m.set_level(&level.to_string(), stop)?;
    }
    m.run(PAUSE, stop)?;
    Ok(m)
}

/// A Super Enterprise playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct SuperEnterprise {
    model: Model,
    fresh: Machine,
    level: Square,
    follower: Follower<Machine>,
}

impl SuperEnterprise {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: the square pressed after
    /// Level (`a2` plays 5 s a move).
    pub fn new(model: Model, set: &[u8], level: &str) -> SuperEnterprise {
        SuperEnterprise {
            model,
            fresh: Machine::new(model, set),
            level: level_square(level).unwrap_or(FIRST_LEVEL),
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

impl Engine for SuperEnterprise {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: the square pressed after Level, `a1` to `e8` or `f1` to `f4`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = level_square(value)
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
