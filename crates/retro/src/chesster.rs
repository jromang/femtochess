//! Fidelity's Chesster Challenger (1990) and Kishon Chesster (1991), the talking chess computers
//! of Hegener + Glaser's time, on a 65C02: their program, and their speech played by the CPU
//! through a DAC. The hardware follows MAME's driver (`src/mame/fidelity/chesster.cpp`,
//! BSD-3-Clause, copyright hap, thanks to yoyo_chessboard and Berger):
//!
//! - an R65C02 at 5 MHz (Kishon: 3.58 MHz), 8 KB of RAM, 32 KB of ROM at `$8000`, the speech's
//!   ROM (128 or 512 KB) at `$4000` in banks of 16 KB;
//! - an IRQ 9600 times a second (the speech's sample rate, the program's clock);
//! - two 74259 latches written a bit at a time: a 7442 selects a rank of the board, an LED of
//!   the rows beside and below the board, or the keys; the rows' commons; the speech's bank;
//! - a pressure-sensory board, read a file at a time on D7.
//!
//! The speech is muted in RAM, as Ronco's interfaces do. The ROMs are the user's own
//! (`engines/retro/chesster.zip`… on the card), never in this repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory};
use shakmaty::{File, Rank, Square};

use crate::fidel::{self, Chip, Clocks, Glow, Lines, Machine6502, Squares, Wiring};
pub use crate::follow::Halt;

/// The machines of this family, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// Version 1.3.
    Chesster,
    /// An earlier version.
    ChessterA,
    /// The German Kishon Chesster, version 2.3.
    Kishon,
    /// Version 2.2.
    KishonA,
}

impl Model {
    pub const ALL: [Model; 4] = [
        Model::ChessterA,
        Model::Chesster,
        Model::KishonA,
        Model::Kishon,
    ];

    /// The MAME set, the name on the card (`chesster.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Chesster => "chesster",
            Model::ChessterA => "chesstera",
            Model::Kishon => "kishon",
            Model::KishonA => "kishona",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Chesster => "Chesster 1.3 1990",
            Model::ChessterA => "Chesster 1990",
            Model::Kishon => "Kishon Chesster 2.3 1991",
            Model::KishonA => "Kishon Chesster 2.2 1991",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    fn kishon(self) -> bool {
        matches!(self, Model::Kishon | Model::KishonA)
    }

    /// The CPU clock.
    pub fn clock(self) -> u32 {
        if self.kishon() { 3_579_545 } else { 5_000_000 }
    }

    fn clocks(self) -> Clocks {
        Clocks {
            chip: Chip::Rockwell,
            clock: self.clock(),
            irq_hz: 9600,
            irq_ns: 2600,
            divider: 1,
        }
    }

    /// The CPU's 64 KB, and the speech's banks, from the set's ROMs in order
    /// (`rom::load_set`): 32 KB at `$8000`, then the speech's.
    pub fn image(self, set: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let mut image = fidel::blank();
        fidel::put(&mut image, 0x8000, set.get(..0x8000).unwrap_or(&[]));
        (image, set.get(0x8000..).unwrap_or(&[]).to_vec())
    }

    /// The RAM byte of the speech's switches, and the bits kept to mute it (Ronco's interfaces;
    /// the Kishon's help too).
    fn mute(self) -> (usize, u8) {
        if self.kishon() {
            (0x0496, 0x7d)
        } else {
            (0x0496, 0xfd)
        }
    }
}

/// The keys, as MAME's `IN.0` port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Clear,
    /// Move, No.
    Move,
    /// Hint, Yes.
    Hint,
    /// Take Back, Repeat.
    TakeBack,
    /// Level, New.
    Level,
    /// Option, Replay.
    Option,
    /// Verify, Problem.
    Verify,
    Shift,
}

impl Key {
    fn bit(self) -> u32 {
        match self {
            Key::Clear => 0x01,
            Key::Move => 0x02,
            Key::Hint => 0x04,
            Key::TakeBack => 0x08,
            Key::Level => 0x10,
            Key::Option => 0x20,
            Key::Verify => 0x40,
            Key::Shift => 0x80,
        }
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    lines: Lines,
    /// The speech's ROM, and its banks' mask.
    speech: Arc<[u8]>,
    banks: usize,
    /// The two latches.
    select: u8,
    speech_bank: u8,
    bank: usize,
}

impl Io {
    fn mux(&self) -> usize {
        usize::from(self.select >> 4)
    }

    /// The selected rank (rank 8 first; the a-file in bit 7) or keys, a bit at a time on D7,
    /// low when pressed.
    fn input(&self, offset: u16) -> u8 {
        let mux = self.mux();
        let data = match mux {
            0..8 => self.lines.board.rank(mux ^ 7).reverse_bits(),
            8 => self.lines.keys as u8,
            _ => 0,
        };
        if data >> (offset & 7) & 1 != 0 {
            0
        } else {
            0x80
        }
    }

    fn control(&mut self, offset: u16, value: u8) {
        let mask = 1 << (offset & 7);
        self.select = (self.select & !mask) | if value & 0x80 != 0 { mask } else { 0 };
        self.speech_bank = (self.speech_bank & !mask) | if value & 1 != 0 { mask } else { 0 };
        // The 7442's outputs 0 to 8 light a column of the two rows: the ranks' (bit 0 low) and
        // the files' (bit 1 low).
        let columns = (1u16 << self.mux()) & 0x1ff;
        self.lines.drive(u16::from(!self.select & 3), columns);
        // Banks: latch 1's bits 2 and 3, latch 2's bits 0, 2, 3 above them.
        let b = self.speech_bank;
        let high = (b & 1) << 2 | (b >> 2 & 1) << 1 | (b >> 3 & 1);
        let bank = usize::from((self.select >> 2 & 3) | high << 2);
        self.bank = (bank & self.banks) << 14;
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.lines.now = mem.pins.now();
        match address >> 13 {
            0 => mem.ram[usize::from(address & 0x1fff)],
            1 => self.input(address),
            2 | 3 => self
                .speech
                .get(self.bank | usize::from(address & 0x3fff))
                .copied()
                .unwrap_or(0xff),
            _ => mem.rom[usize::from(address)],
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.lines.now = mem.pins.now();
        match address >> 13 {
            0 => mem.ram[usize::from(address & 0x1fff)] = value,
            1 => self.control(address, value),
            _ => {}
        }
    }
}

impl Wiring for Io {
    #[inline]
    fn lines(&mut self) -> &mut Lines {
        &mut self.lines
    }

    fn lines_ref(&self) -> &Lines {
        &self.lines
    }
}

/// An LED lit this share of a look is lit: a steady one is lit a ninth of the time.
const LIT: f32 = 0.05;

/// A Chesster, its time counted in its clock's cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    m: Machine6502<Io>,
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
    /// The machine switched on, from its set's ROMs in order (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let (image, speech) = model.image(set);
        let banks = (speech.len() / 0x4000).max(1).next_power_of_two() - 1;
        let mut mem = Memory::new(fidel::rom64(&image), 0x2000);
        mem.map.ram(0x0000, 0x1fff, usize::from);
        mem.map.rom(0x8000, 0xffff, usize::from);
        let io = Io {
            lines: Lines {
                board: Squares::default(),
                ..Lines::default()
            },
            speech: Arc::from(speech),
            banks,
            select: 0,
            speech_bank: 0,
            bank: 0,
        };
        Machine {
            model,
            m: Machine6502::new(model.clocks(), mem, io),
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The instructions its CPU ran since it was switched on.
    pub fn instructions(&self) -> u64 {
        self.m.instructions()
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.m.seconds()
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.m.run(seconds, stop)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.m.press_keys(key.bit(), seconds, stop)
    }

    /// Presses a square, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.m.press_square(square, seconds, stop)
    }

    /// The LEDs since the last look.
    pub fn leds(&mut self) -> Glow {
        self.m.look()
    }

    /// The rank LEDs lit in a look, as a byte: bit 0 for the first rank.
    pub fn rank_bits(glow: &Glow) -> u8 {
        (glow.row(0, LIT) & 0xff) as u8
    }

    /// The file LEDs lit in a look, as a byte: bit 0 for the a-file.
    pub fn file_bits(glow: &Glow) -> u8 {
        (glow.row(1, LIT) & 0xff) as u8
    }

    /// The square shown: one rank and one file lit.
    pub fn square(glow: &Glow) -> Option<Square> {
        let (ranks, files) = (Machine::rank_bits(glow), Machine::file_bits(glow));
        (ranks.is_power_of_two() && files.is_power_of_two()).then(|| {
            Square::from_coords(
                File::new(files.trailing_zeros()),
                Rank::new(ranks.trailing_zeros()),
            )
        })
    }

    /// Mutes the speech (Ronco's interfaces: a switch in RAM).
    fn mute(&mut self) {
        let (at, keep) = self.model.mute();
        let ram = &mut self.m.mem().ram;
        ram[at & 0x1fff] &= keep;
    }

    /// Sets the level as Ronco's interface does: Level, the level's square (`a1`…), Clear.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(square) = level_square(level) else {
            return Ok(());
        };
        self.press(Key::Level, 1.0, stop)?;
        self.run(0.5, stop)?;
        self.press_square(square, 1.0, stop)?;
        self.run(0.5, stop)?;
        self.press(Key::Clear, 1.0, stop)
    }
}

/// The square of a level (`a1`…).
fn level_square(level: &str) -> Option<Square> {
    let level = level.trim().to_ascii_lowercase();
    let mut chars = level.chars();
    let file = File::from_char(chars.next()?)?;
    let rank = Rank::from_char(chars.next()?)?;
    chars
        .next()
        .is_none()
        .then(|| Square::from_coords(file, rank))
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Role};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, FINGER, PressureBoard};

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

    /// The piece's key, a moment after the pawn is put down (Ronco's interface).
    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = match role {
            Role::Rook => Key::Level,
            Role::Bishop => Key::TakeBack,
            Role::Knight => Key::Hint,
            _ => Key::Option,
        };
        self.press(key, FINGER, stop)
    }

    /// The rook of a castling and the pawn taken en passant are pressed once the machine
    /// shows them ([`fidel::extra_pieces`]).
    fn follows_extra_pieces(&self) -> bool {
        false
    }

    /// The machine does not show its promotion: a queen.
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (Machine::square(&self.leds()), None)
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
        pressure::play(self, position, m, stop)?;
        fidel::extra_pieces(self, position, m, stop)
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
    ) -> Option<Shown> {
        let Shown { m, at } = pressure::answer(self, position, longest, stop)?;
        fidel::extra_pieces(self, position, m, stop).ok()?;
        Some(Shown { m, at })
    }
}

impl Machine {
    /// Waits for the machine's greeting to end (the d-file's LED lit), and mutes its speech
    /// (Ronco's interfaces).
    pub fn new_game(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        for _ in 0..120 {
            self.leds();
            self.run(0.5, stop)?;
            if Machine::file_bits(&self.leds()) & 0x08 != 0 {
                break;
            }
        }
        self.mute();
        Ok(())
    }

    /// The level's square shown after Level (then Clear).
    pub fn shown_level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<Square>, Halt> {
        self.press(Key::Level, 1.0, stop)?;
        self.leds();
        self.run(0.5, stop)?;
        let square = Machine::square(&self.leds());
        self.press(Key::Clear, 1.0, stop)?;
        Ok(square)
    }
}

/// The machine switched on, its speech muted, at `level`.
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.new_game(stop)?;
    if !level.eq_ignore_ascii_case("a1") {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A Chesster playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Chesster {
    model: Model,
    fresh: Machine,
    /// The level's square: `a1` to `h8`.
    level: String,
    follower: Follower<Machine>,
}

impl Chesster {
    /// The machine from its MAME set's ROMs in order (`rom::load_set`), at `level` (`a1` to
    /// `h8`).
    pub fn new(model: Model, set: &[u8], level: &str) -> Chesster {
        let level = level_square(level).map_or_else(|| "a1".to_string(), |s| s.to_string());
        Chesster {
            model,
            fresh: Machine::new(model, set),
            level,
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

impl Engine for Chesster {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: a square, `a1` to `h8`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(square) = level_square(value)
            && square.to_string() != self.level
        {
            self.level = square.to_string();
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
