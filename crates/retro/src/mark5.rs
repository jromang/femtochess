//! SciSys's Chess Champion Mark V (1981) and Mark VI/Philidor (1982), David Broughton's program
//! ported to the 6502 by Mark Taylor (Philidor Software, with David Levy and Kevin O'Connell).
//! The hardware follows MAME's driver (`src/mame/saitek/mark5.cpp`, BSD-3-Clause, copyright hap,
//! thanks to Berger):
//!
//! - a 6502 at 1.966 MHz (a 19.6608 MHz crystal divided by 10), 16 KB of RAM, 256 × 4 bits of
//!   battery-backed RAM, the program's 32 KB at `$8000`;
//! - an interrupt 480 times a second from an MC14020 counter, held 34.6 µs, the counter reset
//!   when the program reads or writes `$4C00`; its next stage drives the LCD's frames;
//! - an LCD with a board on it, driven by three HLCD0538/0539 shift registers fed a bit at a
//!   time: the first one's eight row lines and 26 columns show, among others, the level's mode
//!   and whether it is thinking;
//! - 35 keys read through an address mux, with diodes for the language and the slots.
//!
//! The Mark VI's sensory board is left out: it is played on its keys, as the Mark V.
//!
//! Played as Sandro Ronco's `mame-chessengine` interface plays it (BSD-3-Clause): New Game, Yes;
//! the level by its mode (Mode until the LCD shows it) and its digits, then Start Clock; a move
//! typed as its two squares (letters and digits share keys) and Enter; Go to start as White; the
//! machine's move, and its promotion's piece, read in the text the program writes for its LCD
//! (in memory at `$3E70`), once it is no longer thinking.
//!
//! The ROMs are the user's own (`engines/retro/ccmk5.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::m6502::{Bus, Pins};
use shakmaty::{File, Rank, Square};

pub use crate::follow::Halt;
use crate::m6502::{self, Chip, Core, Hardware};

/// The CPU clock: 19.6608 MHz divided by 10.
pub const CLOCK: u64 = 1_966_080;

/// Cycles between two interrupts: the crystal divided by 10, then by 0x1000 (480 Hz).
const TICK: u64 = 0x1000;
/// Cycles the interrupt is held: 34.61 µs.
const PULSE: u64 = 68;

/// The machines, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Mark5,
    Mark6,
}

impl Model {
    pub const ALL: [Model; 2] = [Model::Mark5, Model::Mark6];

    /// The MAME set, the name on the card (`ccmk5.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Mark5 => "ccmk5",
            Model::Mark6 => "ccmk6",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Mark5 => "Mark V 1981",
            Model::Mark6 => "Mark VI/Philidor 1982",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The program's 32 KB at `$8000`, from its set's ROMs in order (`rom::load_set`; the Mark
    /// VI's sensory board's ROM after them left out).
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        let mut image = vec![0xff; 0x8000];
        let n = set.len().min(0x8000);
        image[..n].copy_from_slice(&set[..n]);
        image
    }
}

/// The keys, as MAME's `IN.0` to `IN.4` ports: (port, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    EnterPosition,
    NewGame,
    Draw,
    Peripheral,
    NextSimult,
    Swap,
    NextBest,
    Auto,
    Comment,
    Analysis,
    Clock,
    StopClock,
    /// No, 0, CS.
    No,
    /// A to H, 1 to 8: a file or a rank, by its number (1 to 8); also the pieces (1 pawn to
    /// 6 king), White (7) and Black (8).
    Square(u8),
    /// Yes, 9, CB.
    Yes,
    Backward,
    Forward,
    Replay,
    Go,
    Enter,
    /// CE: clear entry.
    Clear,
    Mode,
    StartClock,
}

impl Key {
    fn port_bit(self) -> (usize, u8) {
        match self {
            Key::EnterPosition => (0, 0x01),
            Key::NewGame => (0, 0x02),
            Key::Draw => (0, 0x04),
            Key::Peripheral => (0, 0x08),
            Key::NextSimult => (0, 0x10),
            Key::Swap => (0, 0x20),
            Key::NextBest => (1, 0x01),
            Key::Auto => (1, 0x02),
            Key::Comment => (1, 0x04),
            Key::Analysis => (1, 0x08),
            Key::Clock => (1, 0x10),
            Key::StopClock => (1, 0x20),
            Key::No => (2, 0x01),
            Key::Square(n) => match n.clamp(1, 8) {
                n @ 1..=5 => (2, 1 << n),
                n => (3, 1 << (n - 6)),
            },
            Key::Yes => (3, 0x08),
            Key::Backward => (3, 0x10),
            Key::Forward => (3, 0x20),
            Key::Replay => (4, 0x01),
            Key::Go => (4, 0x02),
            Key::Enter => (4, 0x04),
            Key::Clear => (4, 0x08),
            Key::Mode => (4, 0x10),
            Key::StartClock => (4, 0x20),
        }
    }

    /// The key of a digit, 0 to 9.
    fn digit(n: u8) -> Key {
        match n {
            0 => Key::No,
            9 => Key::Yes,
            n => Key::Square(n),
        }
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    ram: Box<[u8; 0x4000]>,
    nvram: [u8; 0x100],
    rom: Arc<[u8; 0x8000]>,
    /// The keys, by port (IN.0 to IN.4), then the diodes (IN.5, IN.6).
    keys: [u8; 7],
    /// The next interrupt, and when the one raised lets go.
    next_irq: u64,
    irq_until: u64,
    irq: bool,
    /// The LCD's frame line (the counter's next stage).
    lcd_frame: bool,
    /// The first LCD driver's shift register, and its row 7 as last latched.
    lcd_shift: u64,
    row7: u32,
    now: u64,
    /// The end of the slice running: brought forward when the program resets the counter.
    deadline: u64,
}

impl Io {
    fn input(&self, offset: u16) -> u8 {
        let mut data = 0;
        for (i, keys) in self.keys.iter().enumerate() {
            if (offset ^ 0x40) >> i & 1 != 0 {
                data |= keys;
            }
        }
        !data
    }

    /// The LCD's frame line: its rising edge latches the shift registers.
    fn lcd_frame(&mut self, state: bool) {
        if state && !self.lcd_frame {
            let rows = self.lcd_shift as u8;
            if rows & 0x80 != 0 {
                self.row7 = (self.lcd_shift >> 8) as u32 & 0x03ff_ffff;
            }
            self.lcd_shift = 0;
        }
        self.lcd_frame = state;
    }

    /// The counter reset: the next interrupt in half a period, the LCD's frame line low.
    fn reset_counter(&mut self) {
        self.next_irq = self.now + TICK / 2;
        self.deadline = self.deadline.min(self.next_irq);
        self.lcd_frame(false);
    }
}

impl Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        match address {
            0x0000..=0x3fff => self.ram[usize::from(address & 0x3fff)],
            0x8000..=0xffff => self.rom[usize::from(address & 0x7fff)],
            0x4000..=0x43ff => self.input(address & 0x7f),
            0x4c00..=0x4fff => {
                self.reset_counter();
                0xff
            }
            0x5000..=0x5fff => self.nvram[usize::from(address & 0xff)] & 0x0f,
            _ => 0xff,
        }
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        match address {
            0x0000..=0x3fff => self.ram[usize::from(address & 0x3fff)] = value,
            // The LCD drivers' data, a bit each (the first's in d0), clocked in.
            0x4400..=0x47ff => {
                self.lcd_shift = (self.lcd_shift << 1 | u64::from(value & 1)) & 0x3_ffff_ffff;
            }
            0x4c00..=0x4fff => self.reset_counter(),
            0x5000..=0x5fff => self.nvram[usize::from(address & 0xff)] = value & 0x0f,
            _ => {}
        }
    }
}

impl Pins for Io {
    #[inline]
    fn irq(&mut self) -> bool {
        self.irq
    }
}

impl Hardware for Io {
    const CLOCKED: bool = true;
    const RESCHEDULES: bool = true;

    #[inline]
    fn set_now(&mut self, now: u64) {
        self.now = now;
    }

    #[inline]
    fn deadline(&self) -> u64 {
        self.deadline
    }

    fn set_deadline(&mut self, at: u64) {
        self.deadline = at;
    }

    fn next_event(&self) -> u64 {
        if self.irq {
            self.irq_until.min(self.next_irq)
        } else {
            self.next_irq
        }
    }

    fn advance(&mut self, now: u64) {
        self.now = now;
        if self.irq && now >= self.irq_until {
            self.irq = false;
        }
        if now >= self.next_irq {
            self.next_irq += TICK;
            self.irq = true;
            self.irq_until = now + PULSE;
            let frame = !self.lcd_frame;
            self.lcd_frame(frame);
        }
    }
}

/// A Mark V or VI, its time counted in its own cycles.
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
    /// The machine switched on for the first time (its memories blank), from its set's ROMs in
    /// order (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let image: Box<[u8; 0x8000]> = model
            .image(set)
            .into_boxed_slice()
            .try_into()
            .unwrap_or_else(|_| Box::new([0xff; 0x8000]));
        let ram: Box<[u8; 0x4000]> = vec![0; 0x4000]
            .into_boxed_slice()
            .try_into()
            .unwrap_or_else(|_| Box::new([0; 0x4000]));
        let mut keys = [0; 7];
        // The diodes: the speed's (1M/3M/4M), English, no peripheral in the slots.
        keys[6] = 0x03;
        let io = Io {
            ram,
            nvram: [0; 0x100],
            rom: Arc::from(image),
            keys,
            next_irq: TICK / 2,
            irq_until: 0,
            irq: false,
            lcd_frame: false,
            lcd_shift: 0,
            row7: 0,
            now: 0,
            deadline: 0,
        };
        Machine {
            model,
            core: Core::new(Chip::Nmos, io),
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.core.cycles() as f64 / CLOCK as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        m6502::run(&mut self.core, (seconds * CLOCK as f64) as u64, stop)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (port, bit) = key.port_bit();
        self.core.io_mut().keys[port] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.io_mut().keys[port] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// The LCD's row 7, as the first driver last showed it (a bit a column).
    pub fn lcd_row7(&self) -> u32 {
        self.core.io().row7
    }

    /// Whether it is thinking: its LCD's row 7, column 11.
    pub fn thinking(&self) -> bool {
        self.lcd_row7() >> 11 & 1 != 0
    }

    /// The level's mode the LCD shows: 1 (time a move), 2 (problems), 3 (speed), 4
    /// (tournament); row 7's columns 10, 9, 8 for the last three.
    pub fn level_mode(&self) -> u8 {
        let row = self.lcd_row7();
        [(2, 10), (3, 9), (4, 8)]
            .into_iter()
            .find(|&(_, col)| row >> col & 1 != 0)
            .map_or(1, |(mode, _)| mode)
    }

    /// The level's time a move in the machine's memory (seconds, at `$A9`).
    pub fn seconds_a_move(&self) -> u16 {
        let ram = &self.core.io().ram;
        u16::from(ram[0xa9]) | u16::from(ram[0xaa]) << 8
    }

    /// The text the program writes for its LCD (16 characters at `$3E70`).
    pub fn text(&self) -> [u8; 16] {
        let ram = &self.core.io().ram;
        std::array::from_fn(|i| ram[0x3e70 + i])
    }

    /// Sets the level (`10`, `TOURN 40/90`…: [`Level`]): CE, Mode until its mode, its digits
    /// (Enter between groups), Enter, then Start Clock (Ronco's interface).
    pub fn set_level(&mut self, level: &Level, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Clear, 0.25, stop)?;
        let shown = self.level_mode();
        let presses = (level.mode + 4 - shown) % 4 + 1;
        for _ in 0..presses {
            self.press(Key::Mode, 0.25, stop)?;
        }
        let mut groups = 0;
        for c in level.digits.bytes() {
            match c {
                b'0'..=b'9' => self.press(Key::digit(c - b'0'), 0.25, stop)?,
                _ => {
                    groups += 1;
                    if groups == 15 {
                        break;
                    }
                    self.press(Key::Enter, 0.25, stop)?;
                }
            }
        }
        self.press(Key::Enter, 0.25, stop)?;
        if level.mode == 4 {
            self.press(Key::Clear, 0.25, stop)?;
        }
        self.press(Key::StartClock, 0.25, stop)
    }
}

/// A level as Ronco's interface takes it: seconds a move (`0` to `999`), `PROBLEM n` or `MATE n`
/// (1 to 7), `SPEED n` or `BLITZ n`, `TOURN` and its controls (`TOURN 40/90`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level {
    /// The level's mode, 1 to 4.
    mode: u8,
    /// What is typed after it: its digits, a space or `/` for Enter.
    digits: String,
}

impl Level {
    pub fn parse(text: &str) -> Option<Level> {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let text = text.to_ascii_uppercase();
        let number = |s: &str| s.parse::<u32>().ok();
        let after = |s: &str| s.split_once(' ').map(|(_, rest)| rest.to_string());
        if number(&text).is_some_and(|n| n <= 999) {
            return Some(Level {
                mode: 1,
                digits: text,
            });
        }
        let word = text.split(' ').next()?;
        let mode = match word {
            "PROBLEM" | "MATE" | "MATT" => {
                let n = number(&after(&text)?)?;
                (1..=7).contains(&n).then_some(2)?
            }
            "SPEED" | "BLITZ" => {
                let n = number(&after(&text)?)?;
                (n <= 999).then_some(3)?
            }
            "TOURN" | "TURN" => 4,
            _ => return None,
        };
        Some(Level {
            mode,
            digits: after(&text).unwrap_or_default(),
        })
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Color, Move, Position, Role};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to, target};
use crate::keypad::{self, Keypad};

/// How long a finger stays on a key.
const FINGER: f64 = 0.5;

/// A square as the program writes it: a letter and a digit.
fn text_square(file: u8, rank: u8) -> Option<Square> {
    let file = file.wrapping_sub(b'A');
    let rank = rank.wrapping_sub(b'1');
    (file < 8 && rank < 8)
        .then(|| Square::from_coords(File::new(u32::from(file)), Rank::new(u32::from(rank))))
}

/// The move of `side` in the text the program writes for its LCD: White's from its fourth
/// character, Black's from its seventh (`E2-E4`, `O-O-` or `O-O:` for the castlings), and the
/// promotion's piece after it.
fn text_move(text: &[u8; 16], side: Color) -> Option<(Square, Square, Option<Role>)> {
    let at = if side == Color::White { 3 } else { 6 };
    let d = &text[at..at + 5];
    let back = side.backrank();
    let castle = |king_to: File| {
        Some((
            Square::from_coords(File::E, back),
            Square::from_coords(king_to, back),
            None,
        ))
    };
    match d {
        [b'O', b'-', b'O', b'-', _] => return castle(File::C),
        [b'O', b'-', b'O', b':', _] => return castle(File::G),
        _ => {}
    }
    let from = text_square(d[0], d[1])?;
    let to = text_square(d[3], d[4])?;
    let promotion = match text.get(at + 5) {
        Some(b'Q') => Some(Role::Queen),
        Some(b'R') => Some(Role::Rook),
        Some(b'B') => Some(Role::Bishop),
        Some(b'N') => Some(Role::Knight),
        _ => None,
    };
    Some((from, to, promotion))
}

impl Keypad for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The move in the program's text, once it is no longer thinking.
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        if self.thinking() {
            return None;
        }
        let (from, to, promotion) = text_move(&self.text(), position.turn())?;
        move_from_to(position, from, to, promotion)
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
    /// The move typed: its two squares (a castling's king's), Enter; a promotion's piece key
    /// instead of Enter, then Enter.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(from) = m.from() else {
            return Ok(());
        };
        for square in [from, target(position, m)] {
            self.press(Key::Square(u8::from(square.file()) + 1), FINGER, stop)?;
            self.press(Key::Square(u8::from(square.rank()) + 1), FINGER, stop)?;
        }
        if let Some(role) = m.promotion() {
            let piece = match role {
                Role::Rook => 4,
                Role::Bishop => 3,
                Role::Knight => 2,
                _ => 5,
            };
            self.press(Key::Square(piece), FINGER, stop)?;
        }
        self.press(Key::Enter, FINGER, stop)
    }

    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Go, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        keypad::answer(self, position, longest, stop)
    }
}

/// The machine switched on, New Game and Yes pressed, and set to `level`.
fn switched_on(fresh: &Machine, level: &Level, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(2.0, stop)?;
    m.press(Key::NewGame, FINGER, stop)?;
    m.run(0.5, stop)?;
    m.press(Key::Yes, FINGER, stop)?;
    m.run(0.5, stop)?;
    m.set_level(level, stop)?;
    Ok(m)
}

/// A Mark V or VI playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Mark5 {
    model: Model,
    fresh: Machine,
    level: Level,
    follower: Follower<Machine>,
}

impl Mark5 {
    /// The machine from its set's ROMs in order (`rom::load_set`), at `level` ([`Level::parse`];
    /// ten seconds a move if it is not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> Mark5 {
        Mark5 {
            model,
            fresh: Machine::new(model, set),
            level: Level::parse(level).unwrap_or(Level {
                mode: 1,
                digits: "10".to_string(),
            }),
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
        let (fresh, level) = (&self.fresh, &self.level);
        self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )
    }
}

impl Engine for Mark5 {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: seconds a move, `PROBLEM n`, `SPEED n`, `TOURN …` ([`Level::parse`]).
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
