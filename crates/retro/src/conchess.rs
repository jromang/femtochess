//! The Conchess modular chess computers, Ulf Rathsman's programs: the standard module (1982,
//! Consumenta Computer, Waltham Electronics), and Princhess and Systemhuset's Glasgow (1984),
//! Glasgow Plus (1984), Amsterdam (1985) and Victoria (1990, a prototype). The hardware follows
//! MAME's driver (`src/mame/chess/conchess.cpp`, BSD-3-Clause, copyright hap, thanks to Berger,
//! Mr. Lars):
//!
//! - a 6502 at 2 MHz (standard module), an R65C02 at 4 MHz (Glasgow), 4, 5.5 or 8 MHz
//!   (Amsterdam), or a W65C02 at 6.144 MHz (Victoria), with 4 KB of RAM and the program's
//!   ROM at the top of memory;
//! - an interrupt from the crystal's divider (about 488 times a second on the 2 and 4 MHz
//!   modules, 671, 750 and 977 on faster ones), held until the program reads its inputs or
//!   writes its LEDs;
//! - reed switches under the squares (magnets in the pieces), read a file at a time through a
//!   CD4028 that also selects the LEDs' line; two lines of keys at either end;
//! - an LED on each square, and two lines of status LEDs that show a promotion's piece and the
//!   side to move.
//!
//! Played as Sandro Ronco's `mame-chessengine` interface plays it (BSD-3-Clause): the level
//! (P1 to P5, T1 to T5, A, M) chosen with Level, the digit's key once or twice (P, then T), and
//! Stop; the colour's key to start as White; Continue when it waits after a time limit.
//!
//! The ROMs are the user's own (`engines/retro/conc.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory, Pins};
use shakmaty::{Bitboard, File, Rank, Square};

use crate::board::{Click, Magnets};
pub use crate::follow::Halt;
use crate::leds::{Duty, Matrix};
use crate::m6502::{self, Chip, Core, Every, Hardware};

/// The modules, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// The standard module.
    Standard,
    /// Another dump of the standard module.
    StandardB,
    Glasgow,
    GlasgowPlus,
    /// Another dump of the Glasgow Plus.
    GlasgowPlusB,
    Amsterdam,
    Amsterdam55,
    /// CB-Emu A2/8, also known as T8 in early MAME releases.
    Amsterdam8,
    Victoria,
}

impl Model {
    pub const ALL: [Model; 9] = [
        Model::Standard,
        Model::StandardB,
        Model::Glasgow,
        Model::GlasgowPlus,
        Model::GlasgowPlusB,
        Model::Amsterdam,
        Model::Amsterdam55,
        Model::Amsterdam8,
        Model::Victoria,
    ];

    /// The MAME set, the name on the card (`conc.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Standard => "conc",
            Model::StandardB => "conca",
            Model::Glasgow => "concgla",
            Model::GlasgowPlus => "concglap",
            Model::GlasgowPlusB => "concglapa",
            Model::Amsterdam => "concams",
            Model::Amsterdam55 => "concams5",
            Model::Amsterdam8 => "concams8",
            Model::Victoria => "concvicp",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Standard => "Conchess 1982",
            Model::StandardB => "Conchess (2) 1982",
            Model::Glasgow => "Princhess Glasgow 1984",
            Model::GlasgowPlus => "Plymate Glasgow Plus 1984",
            Model::GlasgowPlusB => "Plymate Glasgow Plus (2) 1984",
            Model::Amsterdam => "Plymate Amsterdam 1985",
            Model::Amsterdam55 => "Plymate Amsterdam 5.5 MHz 1985",
            Model::Amsterdam8 => "Plymate Amsterdam A2/8 1985",
            Model::Victoria => "Plymate Victoria 1990",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The CPU clock.
    pub fn clock(self) -> u64 {
        match self {
            Model::Standard | Model::StandardB => 2_000_000,
            Model::Amsterdam55 => 5_500_000,
            Model::Amsterdam8 => 8_000_000,
            Model::Victoria => 6_144_000,
            _ => 4_000_000,
        }
    }

    fn chip(self) -> Chip {
        match self {
            Model::Standard | Model::StandardB => Chip::Nmos,
            Model::Victoria => Chip::Wdc,
            _ => Chip::Rockwell,
        }
    }

    /// Cycles between two interrupts: the crystal divided by 0x2000 (0x4000 on the faster
    /// modules, whose crystal is twice the CPU's clock).
    fn irq_period(self) -> u64 {
        match self {
            Model::Standard | Model::StandardB => 0x1000,
            _ => 0x2000,
        }
    }

    /// The 64 KB its addresses read, from its set's ROMs in order (`rom::load_set`): the
    /// program up to the top of memory.
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        let mut image = vec![0; 0x10000];
        let n = set.len().min(0x8000);
        image[0x10000 - n..].copy_from_slice(&set[..n]);
        image
    }
}

/// The keys, as MAME's `IN.0` and `IN.1` ports: (port, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// O.: Clear.
    Clear,
    Stop,
    /// The dice: Alternate.
    Alternate,
    /// ?: Analyze.
    Analyze,
    /// §: Referee.
    Referee,
    /// The four-way arrow: Piece.
    Piece,
    /// The two-way arrow: Level.
    Level,
    /// .: Continue.
    Continue,
    /// Pawn, 1.
    Pawn,
    /// Knight, 2.
    Knight,
    /// Bishop, 3.
    Bishop,
    /// Rook, 4.
    Rook,
    /// Queen, 5.
    Queen,
    /// King, 6.
    King,
    White,
    Black,
}

impl Key {
    fn port_bit(self) -> (usize, u8) {
        match self {
            Key::Clear => (0, 0x01),
            Key::Stop => (0, 0x02),
            Key::Alternate => (0, 0x04),
            Key::Analyze => (0, 0x08),
            Key::Referee => (0, 0x10),
            Key::Piece => (0, 0x20),
            Key::Level => (0, 0x40),
            Key::Continue => (0, 0x80),
            Key::Pawn => (1, 0x01),
            Key::Knight => (1, 0x02),
            Key::Bishop => (1, 0x04),
            Key::Rook => (1, 0x08),
            Key::Queen => (1, 0x10),
            Key::King => (1, 0x20),
            Key::White => (1, 0x40),
            Key::Black => (1, 0x80),
        }
    }

    /// The key of digit `n`, 1 to 6.
    fn digit(n: u8) -> Key {
        [
            Key::Pawn,
            Key::Knight,
            Key::Bishop,
            Key::Rook,
            Key::Queen,
            Key::King,
        ][usize::from(n.clamp(1, 6) - 1)]
    }
}

/// The LEDs: ten lines of eight.
const LEDS: usize = 10 * 8;

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    /// The CD4028's line: keys (0 and 9) or a file (1 to 8, h to a).
    mux: u8,
    keys: [u8; 2],
    magnets: Magnets,
    tick: Every,
    now: u64,
    leds: Matrix<LEDS>,
}

impl Io {
    fn input(&mut self, pins: &mut Pins) -> u8 {
        pins.set_irq(false);
        let data = match self.mux {
            0 | 9 => self.keys[usize::from(self.mux & 1)],
            line => self.magnets.file((line - 1) ^ 7),
        };
        !data
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.now = mem.pins.now();
        match address {
            0x0000..=0x0fff => mem.ram[usize::from(address & 0x0fff)],
            0x8000..=0xffff => mem.rom[usize::from(address)],
            0x1000..=0x17ff => self.input(mem.pins),
            // The empty library module slot.
            0x4000..=0x7fff => 0xff,
            _ => 0,
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.now = mem.pins.now();
        match address {
            0x0000..=0x0fff => mem.ram[usize::from(address & 0x0fff)] = value,
            0x1000..=0x17ff => {
                mem.pins.set_irq(false);
                let mut mux = (address & 0x0f) as u8;
                if mux & 8 != 0 {
                    mux &= 9;
                }
                self.mux = mux;
                self.leds.set(self.now, 1 << mux, u32::from(value));
            }
            _ => {}
        }
    }
}

impl Hardware for Io {
    fn next_event(&self) -> u64 {
        self.tick.at()
    }

    fn advance(&mut self, pins: &mut Pins, now: u64) {
        self.now = now;
        if self.tick.due(now) {
            pins.set_irq(true);
        }
    }
}

/// An LED lit for this share of a look is on: ten lines share the time.
const LIT: f32 = 0.02;

/// What the LEDs showed over a look.
#[derive(Clone, Debug, PartialEq)]
pub struct Leds {
    duty: Duty<LEDS>,
}

impl Leds {
    /// The squares lit.
    pub fn squares(&self) -> Bitboard {
        let mut lit = Bitboard::EMPTY;
        for file in 0..8u32 {
            for rank in 0..8u32 {
                if self.duty.lit(8 - file, rank, LIT) {
                    lit.add(Square::from_coords(File::new(file), Rank::new(rank)));
                }
            }
        }
        lit
    }

    /// The status LED `col` of line 0 or 9.
    pub fn status(&self, line: u32, col: u32) -> bool {
        self.duty.lit(line, col, LIT)
    }

    /// The promotion's piece the status LEDs show (queen 4, rook 3, bishop 2, knight 1 of
    /// line 9), unless they are announcing a mate (LED 6 of line 0 off).
    pub fn promotion(&self) -> Option<Role> {
        if !self.status(0, 6) {
            return None;
        }
        [
            (4, Role::Queen),
            (3, Role::Rook),
            (2, Role::Bishop),
            (1, Role::Knight),
        ]
        .into_iter()
        .find(|&(col, _)| self.status(9, col))
        .map(|(_, role)| role)
    }

    /// It waits for Continue after a time limit (LEDs 1 and 7 of line 0).
    pub fn timeout(&self) -> bool {
        self.status(0, 1) && self.status(0, 7)
    }
}

/// A Conchess, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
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
    /// The machine switched on, its pieces in the starting position, from its set's ROMs in
    /// order (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let image: Box<[u8; 0x10000]> = model
            .image(set)
            .into_boxed_slice()
            .try_into()
            .unwrap_or_else(|_| Box::new([0; 0x10000]));
        let mut mem = Memory::new(Arc::<[u8; 0x10000]>::from(image), 0x1000);
        mem.map.ram(0x0000, 0x0fff, usize::from);
        mem.map.rom(0x8000, 0xffff, usize::from);
        let io = Io {
            mux: 0,
            keys: [0; 2],
            magnets: Magnets::start(),
            tick: Every::cycles(model.irq_period()),
            now: 0,
            leds: Matrix::new(8),
        };
        Machine {
            model,
            core: Core::new(model.chip(), mem, io),
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.core.cycles() as f64 / self.model.clock() as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let cycles = (seconds * self.model.clock() as f64) as u64;
        m6502::run(&mut self.core, cycles, stop)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (port, bit) = key.port_bit();
        self.core.io_mut().keys[port] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.io_mut().keys[port] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// A hand on `square`, then a wait for the rest of `seconds`: a piece lifted into the hand,
    /// or the hand's piece put down (on a piece taken, whose square reads empty a moment).
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        if self.core.io_mut().magnets.click(square) == Click::Take {
            self.run(0.15, stop)?;
            self.core.io_mut().magnets.set(square, true);
            return self.run((seconds - 0.15).max(0.0), stop);
        }
        self.run(seconds, stop)
    }

    /// The LEDs since the last look.
    pub fn leds(&mut self) -> Leds {
        let now = self.core.cycles();
        Leds {
            duty: self.core.io_mut().leds.look(now),
        }
    }

    /// The LEDs over a look.
    pub fn look_leds(&mut self, stop: &dyn Fn() -> bool) -> Result<Leds, Halt> {
        self.leds();
        self.run(LOOK * 2.0, stop)?;
        Ok(self.leds())
    }

    /// Sets the level after the machine is switched on (at P2): Level, the digit's key once (P)
    /// or twice (T; for A and M, 6), Stop (Ronco's interface).
    pub fn set_level(&mut self, level: Level, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if level == Level::default() {
            return Ok(());
        }
        let (digit, presses) = match level {
            Level::Practice(n) => (n, 1),
            // P2 to T2: its key once more.
            Level::Tournament(2) => (2, 1),
            Level::Tournament(n) => (n, 2),
            Level::Analysis => (6, 1),
            Level::Mate => (6, 2),
        };
        self.press(Key::Level, 0.5, stop)?;
        self.run(0.5, stop)?;
        for _ in 0..presses {
            self.press(Key::digit(digit), 0.5, stop)?;
        }
        self.run(0.5, stop)?;
        self.press(Key::Stop, 0.5, stop)
    }
}

impl Machine {
    /// The level the machine shows after Level (its digit's status LED, flashing for P and A,
    /// steady for T and M), Stop pressed to close.
    pub fn shown_level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<Level>, Halt> {
        self.press(Key::Level, 0.5, stop)?;
        let leds = self.look_leds(stop)?;
        let shown = (0..6u32).find(|&col| leds.status(9, col)).map(|col| {
            let digit = col as u8 + 1;
            // A steady LED is on for a tenth of the time, a flashing one for half of that.
            let steady = leds.duty.share(9, col) > 0.07;
            match (digit, steady) {
                (6, false) => Level::Analysis,
                (6, true) => Level::Mate,
                (n, false) => Level::Practice(n),
                (n, true) => Level::Tournament(n),
            }
        });
        self.press(Key::Stop, 0.5, stop)?;
        Ok(shown)
    }
}

/// A level: practice (P1 to P5), tournament (T1 to T5), analysis, mate search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Practice(u8),
    Tournament(u8),
    Analysis,
    Mate,
}

impl Default for Level {
    fn default() -> Self {
        Level::Practice(2)
    }
}

impl Level {
    /// A level as Ronco's interface takes it: `P1`…`P5`, `T1`…`T5`, `A`, `M`, or `L1`…`L12` for
    /// all of them in order.
    pub fn parse(text: &str) -> Option<Level> {
        let text = text.trim().to_ascii_uppercase();
        let number = |s: &str| s.parse::<u8>().ok();
        match text.split_at_checked(1)? {
            ("P", n) => number(n)
                .filter(|n| (1..=5).contains(n))
                .map(Level::Practice),
            ("T", n) => number(n)
                .filter(|n| (1..=5).contains(n))
                .map(Level::Tournament),
            ("A", "") => Some(Level::Analysis),
            ("M", "") => Some(Level::Mate),
            ("L", n) => match number(n)? {
                n @ 1..=5 => Some(Level::Practice(n)),
                n @ 6..=10 => Some(Level::Tournament(n - 5)),
                11 => Some(Level::Analysis),
                12 => Some(Level::Mate),
                _ => None,
            },
            _ => None,
        }
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Role};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, LOOK, PAUSE, PressureBoard};

impl Machine {
    /// Continue, if it waits after a time limit.
    fn go_on(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.look_leds(stop)?.timeout() {
            self.press(Key::Continue, 0.15, stop)?;
            self.run(1.5, stop)?;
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

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = match role {
            Role::Rook => Key::Rook,
            Role::Bishop => Key::Bishop,
            Role::Knight => Key::Knight,
            _ => Key::Queen,
        };
        self.press(key, 0.5, stop)
    }

    /// Its own promotion's piece told on its key, which it waits for before it goes on
    /// (Ronco's interface).
    fn own_promotion(
        &mut self,
        _to: Square,
        role: Role,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.run(PAUSE, stop)?;
        self.press_promotion(role, stop)
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let (lit, promotion) = self.look_squares();
        (lit.single_square(), promotion)
    }

    fn look_squares(&mut self) -> (Bitboard, Option<Role>) {
        let leds = self.leds();
        (leds.squares(), leds.promotion())
    }
}

impl Machine {
    /// A pawn taken en passant, lifted from the board, is put aside: the hand empty.
    fn taken_en_passant(&mut self, m: Move) {
        if let Move::EnPassant { .. } = m {
            self.core.io_mut().magnets.drop_hand();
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
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.go_on(stop)?;
        pressure::play(self, position, m, stop)?;
        self.taken_en_passant(m);
        Ok(())
    }

    /// The key of the colour to move, as its status LED shows it (Ronco's interface).
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.go_on(stop)?;
        let leds = self.look_leds(stop)?;
        let key = if leds.status(9, 7) {
            Key::Black
        } else {
            Key::White
        };
        self.press(key, 0.5, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let Shown { m, at } = pressure::answer(self, position, longest, stop)?;
        self.taken_en_passant(m);
        Some(Shown { m, at })
    }
}

/// The machine switched on and set to `level`.
fn switched_on(fresh: &Machine, level: Level, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    m.set_level(level, stop)?;
    Ok(m)
}

/// A Conchess playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Conchess {
    model: Model,
    fresh: Machine,
    level: Level,
    follower: Follower<Machine>,
}

impl Conchess {
    pub(crate) fn with_module(mut self, data: &[u8]) -> Self {
        // L occupies the upper half, with zeros below it. L16 fills both halves.
        let mem = self.fresh.core.mem_mut();
        mem.cartridge(0x8000 - data.len() as u16, data);
        mem.map.rom(0x4000, 0x7fff, usize::from);
        self
    }

    /// The machine from its set's ROMs in order (`rom::load_set`), at `level` ([`Level::parse`];
    /// P2 if it is not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> Conchess {
        Conchess {
            model,
            fresh: Machine::new(model, set),
            level: Level::parse(level).unwrap_or_default(),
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

impl Engine for Conchess {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: P1 to P5, T1 to T5, A, M, or L1 to L12.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = Level::parse(value)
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
    fn amsterdam_profiles_share_the_divider_at_different_clocks() {
        for (set, clock) in [
            ("concams", 4_000_000),
            ("concams5", 5_500_000),
            ("concams8", 8_000_000),
        ] {
            let model = Model::of_set(set).expect("Amsterdam profile");
            assert_eq!(model.clock(), clock);
            assert!(matches!(model.chip(), Chip::Rockwell));
            assert_eq!(model.irq_period(), 8192);
        }
    }
}
