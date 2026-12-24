//! SciSys and Novag's Chess Champion Delta-1 (1980), on a Fairchild F8: Boris Master's program
//! rewritten for a 4-digit display, played by its keys alone. The hardware follows MAME's driver
//! (`src/mame/saitek/delta1.cpp`, BSD-3-Clause, copyright hap, thanks to Sean Riddle and
//! bataais):
//!
//! - a 3850 CPU at 2 MHz and a 3853 memory interface (its timer interrupts), the 4 KB ROM at 0,
//!   256 bytes of RAM at `$2000`;
//! - port 0 selects a digit or a row of keys (a 4028 decoder, inverted) and reads the keys,
//!   port 1 drives the segments of a 4-digit display and a circuit that makes it flash.
//!
//! A move is typed as its squares (the keys A 1 to H 8, a letter then a digit, twice), then
//! Enter; the machine shows its own on the display (Ronco's interface), steady once it has
//! chosen it (its best move so far flashes while it thinks). New Game is the reset line.
//!
//! The ROM is the user's own (`engines/retro/ccdelta1.zip` on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Role, Square};

use crate::cpu::f8::{self, Chip, Timer};
use crate::fairchild::{self, Board, Core};
pub use crate::follow::Halt;
use crate::r65c02::Lamps;

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Delta1,
}

/// The CPU clock: 2 MHz.
pub const CLOCK: u64 = 2_000_000;

impl Model {
    pub const ALL: [Model; 1] = [Model::Delta1];

    /// The MAME set, the name on the card (`ccdelta1.zip`).
    pub fn set(self) -> &'static str {
        "ccdelta1"
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        "Delta-1 1980"
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The 4 KB of ROM, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x1000]> {
        fairchild::image(&[(0, set)])
    }
}

/// The keys, as MAME's `IN.0` to `IN.4`: (row, bit). The digits 1 to 8 are also the files A to
/// H.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    TimeSet,
    One,
    Two,
    Three,
    Four,
    Five,
    Six,
    Seven,
    Eight,
    Nine,
    Zero,
    TimeDisplay,
    /// Clear Entry.
    Ce,
    /// Find Position.
    Find,
    /// Enter Position.
    Position,
    ChangeColor,
    Enter,
}

impl Key {
    /// The key of a digit, 0 to 9.
    pub fn digit(n: u8) -> Key {
        [
            Key::Zero,
            Key::One,
            Key::Two,
            Key::Three,
            Key::Four,
            Key::Five,
            Key::Six,
            Key::Seven,
            Key::Eight,
            Key::Nine,
        ][usize::from(n.min(9))]
    }

    fn row_bit(self) -> (usize, u8) {
        match self {
            Key::TimeSet => (0, 0x02),
            Key::One => (1, 0x01),
            Key::Two => (1, 0x02),
            Key::Three => (1, 0x04),
            Key::Four => (1, 0x08),
            Key::Five => (2, 0x01),
            Key::Six => (2, 0x02),
            Key::Seven => (2, 0x04),
            Key::Eight => (2, 0x08),
            Key::Nine => (3, 0x01),
            Key::Zero => (3, 0x02),
            Key::TimeDisplay => (3, 0x04),
            Key::Ce => (3, 0x08),
            Key::Find => (4, 0x01),
            Key::Position => (4, 0x02),
            Key::ChangeColor => (4, 0x04),
            Key::Enter => (4, 0x08),
        }
    }
}

/// Everything the CPU sees: memory, the ports, the timer.
#[derive(Clone)]
struct Io {
    rom: Arc<[u8; 0x1000]>,
    ram: [u8; 0x100],
    /// Port 0 as last written.
    mux: u8,
    /// The rows of keys selected.
    rows: u8,
    /// The digit lit.
    digit: u8,
    segments: u8,
    keys: [u8; 5],
    timer: Timer,
    lamps: Lamps,
    now: u64,
}

impl f8::Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        let address = address & 0x3fff;
        if address & 0x2000 != 0 {
            self.ram[usize::from(address & 0xff)]
        } else {
            self.rom[usize::from(address & 0x0fff)]
        }
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        if address & 0x2000 != 0 {
            self.ram[usize::from(address & 0xff)] = value;
        }
    }

    fn port_read(&mut self, port: u8) -> u8 {
        match port {
            0 => {
                let mut data = 0;
                for (i, &row) in self.keys.iter().enumerate() {
                    if self.rows & (1 << i) != 0 {
                        data |= row;
                    }
                }
                data << 4 | self.mux | 8
            }
            0x0c..=0x0f => self.timer.read(port),
            _ => 0,
        }
    }

    fn port_write(&mut self, port: u8, value: u8) {
        match port {
            0 => {
                // A 4028: outputs 3 to 7 select the keys, 4 to 7 the digits.
                let select = 1u16 << (!value & 7);
                self.rows = (select >> 3) as u8 & 0x1f;
                self.digit = (select >> 4) as u8;
                self.mux = value;
                self.lamps
                    .drive(self.now, u16::from(self.digit), self.segments);
            }
            1 => {
                // Bit 7 makes the display flash by itself (a check): not needed to read it.
                // bitswap<7>(data, 0,1,2,3,4,5,6)
                self.segments = value.reverse_bits() >> 1;
                self.lamps
                    .drive(self.now, u16::from(self.digit), self.segments);
            }
            0x0c..=0x0f => self.timer.write(port, value),
            _ => {}
        }
    }

    #[inline]
    fn interrupt(&mut self) -> Option<u16> {
        self.timer.acknowledge()
    }
}

impl Board for Io {
    #[inline]
    fn timer(&mut self) -> &mut Timer {
        &mut self.timer
    }

    fn set_now(&mut self, now: u64) {
        self.now = now;
    }
}

/// A Delta-1, its time counted in its own clock cycles.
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
    /// The machine switched on, from its set's ROM (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let io = Io {
            rom: model.image(set),
            ram: [0; 0x100],
            mux: 0,
            rows: 0,
            digit: 0,
            segments: 0,
            keys: [0; 5],
            timer: Timer::new(Chip::F3853),
            lamps: Lamps::default(),
            now: 0,
        };
        Machine {
            model,
            core: Core::new(io, CLOCK),
            looked: 0,
        }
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
        self.core.board.keys[row % 5] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board.keys[row % 5] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Presses New Game (the reset line) for two thirds of `seconds`, then lets it go.
    pub fn new_game(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.hold_reset(true);
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.hold_reset(false);
        self.run(seconds / 3.0, stop)
    }

    /// The display since the last look, left to right: 7-segment patterns (bit 0 segment a …
    /// bit 6 g).
    pub fn display(&mut self) -> [u8; 4] {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        let leds = self.core.board.lamps.take(since, now);
        let lit = fairchild::lit(&leds, 4);
        // MAME's digit3 is the leftmost.
        [lit[3], lit[2], lit[1], lit[0]]
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to, target};
use crate::keypad::{self, Keypad};

/// How long a finger stays on a key (Ronco's interface), seconds of the machine's time.
const FINGER: f64 = 0.5;

/// A level as Randy's table gives it: up to six digits, hours, minutes and seconds a move.
fn level_digits(level: &str) -> Option<String> {
    let level = level.trim();
    (!level.is_empty() && level.len() <= 6 && level.bytes().all(|b| b.is_ascii_digit()))
        .then(|| format!("{level:0>6}"))
}

impl Machine {
    /// Sets the time a move, `HHMMSS` (Ronco's interface): Time Set, the six digits, Enter.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(digits) = level_digits(level) else {
            return Ok(());
        };
        self.press(Key::TimeSet, FINGER, stop)?;
        self.run(FINGER, stop)?;
        for d in digits.bytes() {
            self.press(Key::digit(d - b'0'), FINGER, stop)?;
        }
        self.press(Key::Enter, FINGER, stop)?;
        self.run(FINGER, stop)
    }

    /// Types a square: its file's key, its rank's.
    fn type_square(&mut self, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::digit(square.file() as u8 + 1), FINGER, stop)?;
        self.press(Key::digit(square.rank() as u8 + 1), FINGER, stop)
    }
}

impl Keypad for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// Short: while it thinks, the machine shows its best move so far, flashing.
    fn look_time(&self) -> f64 {
        0.05
    }

    /// The piece's square in the first two digits, the square it goes to in the last two
    /// (Ronco's interface).
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let d = self.display();
        let from = keypad::square_shown(d[0], d[1])?;
        let to = keypad::square_shown(d[2], d[3])?;
        move_from_to(position, from, to, None)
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
    /// The move's squares (a castling's king's), then Enter. The machine is not told an
    /// underpromotion.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Crashed);
        }
        let Some(from) = m.from() else {
            return Ok(());
        };
        self.type_square(from, stop)?;
        self.type_square(target(position, m), stop)?;
        self.press(Key::Enter, FINGER, stop)?;
        self.run(0.25, stop)
    }

    /// Change Color, Enter: the machine plays White.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::ChangeColor, FINGER, stop)?;
        self.press(Key::Enter, FINGER, stop)?;
        self.run(0.25, stop)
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

/// The machine switched on, its game new at `level` (Ronco's interface).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(0.5, stop)?;
    m.new_game(FINGER, stop)?;
    m.run(1.0, stop)?;
    m.set_level(level, stop)?;
    Ok(m)
}

/// The Delta-1 playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Delta1 {
    model: Model,
    fresh: Machine,
    /// The time a move, `HHMMSS`.
    level: String,
    follower: Follower<Machine>,
}

impl Delta1 {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: the time a move, up to six
    /// digits `HHMMSS` (`000005`, five seconds, if it is not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> Delta1 {
        Delta1 {
            model,
            fresh: Machine::new(model, set),
            level: level_digits(level).unwrap_or_else(|| "000005".to_string()),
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

impl Engine for Delta1 {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: the time a move, `HHMMSS`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = level_digits(value)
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
