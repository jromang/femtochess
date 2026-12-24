//! The Intellect-02 and its two chess cartridges. Hardware after MAME's
//! `ussr/intellect02.cpp` (BSD-3-Clause, hap, Alex_LG, Berger).
//! The first program derives from the Chess Challenger 3 and uses the same
//! two-part moves and reversed board. Key sequences after Sandro Ronco's
//! `intel02_chess` and `intel02_chess2` interfaces.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{CastlingSide, Chess, File, Move, Position, Role, Square};

use crate::bus8::{Io80, Map, Pins80};
use crate::cpu::i8080;
pub use crate::follow::Halt;
use crate::i8255::I8255;
use crate::keypad::{self, FILES, FILES_LOW_G, KEY, Keypad, RANKS};
use crate::run80::{Lit, Memories, Sampler, Timebase};

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Three,
    Four,
}

const CLOCK: u32 = 1_500_000;

impl Model {
    pub const ALL: [Model; 2] = [Model::Three, Model::Four];

    pub fn set(self) -> &'static str {
        match self {
            Self::Three => "chess",
            Self::Four => "chess2",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Three => "Intellect-02 (3 levels) 1986",
            Self::Four => "Intellect-02 (4 levels) 1989",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Self::ALL.into_iter().find(|m| m.set() == set)
    }

    fn levels(self) -> u8 {
        match self {
            Self::Three => 3,
            Self::Four => 4,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Key {
    Number(u8),
    Enter,
    Select,
    Erase,
    Level,
}

#[derive(Clone)]
struct Io {
    ppi: I8255,
    port_a: u8,
    display: Sampler,
}

impl Io80 for Io {
    fn input(&mut self, _: &mut Pins80, port: u16) -> u8 {
        if port & 0xfc != 0xf4 {
            return 0xff;
        }
        let offset = (port & 3) as u8;
        self.ppi
            .read(offset, if offset == 0 { self.port_a } else { 0 })
    }

    fn output(&mut self, _: &mut Pins80, port: u16, value: u8) {
        if port & 0xfc == 0xf4 {
            self.ppi.write((port & 3) as u8, value);
        }
    }

    fn sample(&mut self) {
        self.display.sample(
            u16::from(self.ppi.pins(2) & 0xf),
            u32::from(self.ppi.pins(1).reverse_bits() >> 1),
        );
    }
}

#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: i8080::Cpu,
    memories: Memories,
    io: Box<Io>,
    time: Timebase,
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
        Machine {
            model,
            cpu: i8080::Cpu::new(),
            memories: Memories::new(
                Map::new()
                    .window(0..0x2000, 0)
                    .rom(0..0x2000, 0, 0x1fff)
                    .ram(0xf000..0xf400, 0, 0x3ff),
                Arc::from(set),
                vec![0; 0x400],
            ),
            io: Box::new(Io {
                ppi: I8255::new([0xff, 0, 0x80]),
                port_a: 0xff,
                display: Sampler::default(),
            }),
            time: Timebase::new(CLOCK, None),
        }
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.time.seconds()
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let mut bus = self.memories.bus(&mut *self.io);
        self.time.run(&mut self.cpu, &mut bus, seconds, stop)
    }

    fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // The numeric keys are encoded in the low nibble. The three
        // independent keys pull their respective lines low.
        self.io.port_a = match key {
            Key::Number(n) => 0xf0 | n,
            Key::Level => 0xfa,
            Key::Enter => 0xdf,
            Key::Select => 0xbf,
            Key::Erase => 0x7f,
        };
        let held = self.run(seconds * 2.0 / 3.0, stop);
        self.io.port_a = 0xff;
        held?;
        self.run(seconds / 3.0, stop)
    }

    pub fn display(&mut self) -> [u8; 4] {
        let lit: Lit = self.io.display.take(200, 20);
        std::array::from_fn(|digit| lit.row(digit) as u8)
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};

use crate::follow::{Clocked, Follower, Hands, Shown};

/// A castling on the display: `000` queenside, `00` kingside.
const QUEENSIDE: [u8; 4] = [0x3f, 0x3f, 0x3f, 0];
const KINGSIDE: [u8; 4] = [0x3f, 0x3f, 0, 0];

/// A level of the table: 1 to the model's highest.
fn level_number(model: Model, level: &str) -> Option<u8> {
    let level = level.trim();
    if level.is_empty() {
        return Some(1);
    }
    let n: u8 = level.parse().ok()?;
    (1..=model.levels()).contains(&n).then_some(n)
}

/// The machine's state of the game: its board turned round or not.
#[derive(Clone, Debug)]
pub struct Player {
    machine: Machine,
    /// The machine plays White, from the top of its board: the board is turned round.
    turned: bool,
}

impl Machine {
    /// Set a level from power-on. Only the second program has a Level key.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        let Some(n) = level_number(self.model, level) else {
            return Ok(false);
        };
        if self.model == Model::Three {
            for _ in 1..n {
                self.press(Key::Erase, KEY, stop)?;
                self.run(KEY, stop)?;
            }
            self.display();
            self.run(1.0, stop)?;
            return Ok(self.display()[3] == RANKS[usize::from(n - 1)]);
        }
        if n == 1 {
            return Ok(true);
        }
        for _ in 0..=4 {
            self.press(Key::Level, KEY, stop)?;
            self.display();
            self.run(KEY, stop)?;
            if self.display()[3] == RANKS[usize::from(n - 1)] {
                self.press(Key::Erase, KEY, stop)?;
                self.run(KEY, stop)?;
                return Ok(true);
            }
        }
        Ok(false)
    }
}

impl Player {
    /// A square on the real board as the machine sees it.
    fn seen(&self, square: Square) -> Square {
        if !self.turned {
            return square;
        }
        square.rotate_180()
    }

    /// Types a square: its file's number, then its rank's.
    fn type_square(&mut self, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let square = self.seen(square);
        self.machine
            .press(Key::Number(u8::from(square.file()) + 1), KEY, stop)?;
        self.machine
            .press(Key::Number(u8::from(square.rank()) + 1), KEY, stop)
    }

    /// Types a move from `from` to `to`, then EN.
    fn type_move(&mut self, from: Square, to: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.type_square(from, stop)?;
        self.type_square(to, stop)?;
        self.machine.press(Key::Enter, KEY, stop)
    }
}

impl Keypad for Player {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.machine.run(seconds, stop)
    }

    fn seconds(&self) -> f64 {
        self.machine.seconds()
    }

    /// A look lasts a second: the program lights a digit of the move less often than the
    /// others, or flashes it.
    fn look_time(&self) -> f64 {
        1.0
    }

    /// Three looks.
    fn steady_time(&self) -> f64 {
        3.0
    }

    /// The move on the four digits (`000` or `00` for a castling).
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let d = self.machine.display();
        // A castling: the king two squares towards the machine's a-file or h-file, on its
        // board (turned round, the upgraded version's king stands on its d-file).
        let castling = if d == QUEENSIDE {
            Some(-2)
        } else if d == KINGSIDE {
            Some(2)
        } else {
            None
        };
        if let Some(step) = castling {
            let king = position.board().king_of(position.turn())?;
            let seen = self.seen(king);
            let file = File::try_from(i32::from(u8::from(seen.file())) + step).ok()?;
            let to = self.seen(Square::from_coords(file, seen.rank()));
            return keypad::move_shown(position, Some(king), Some(to));
        }
        let files = if self.machine.model == Model::Three {
            &FILES_LOW_G
        } else {
            &FILES
        };
        let from = keypad::square_in(d[0], d[1], files, &RANKS).map(|s| self.seen(s));
        let to = keypad::square_in(d[2], d[3], files, &RANKS).map(|s| self.seen(s));
        keypad::move_shown(position, from, to)
    }
}

impl Clocked for Player {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.machine.run(seconds, stop)
    }

    fn seconds(&self) -> f64 {
        self.machine.seconds()
    }
}

impl Hands for Player {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Stopped);
        }
        let two_steps = self.machine.model != Model::Four;
        match m {
            Move::Castle { king, rook } if two_steps => {
                let side = CastlingSide::from_queen_side(rook < king);
                let back = position.turn().backrank();
                self.machine.press(Key::Select, KEY, stop)?;
                self.type_move(king, Square::from_coords(side.king_to_file(), back), stop)?;
                self.type_move(rook, Square::from_coords(side.rook_to_file(), back), stop)
            }
            Move::EnPassant { from, to } if two_steps => {
                let beside = Square::from_coords(to.file(), from.rank());
                self.machine.press(Key::Select, KEY, stop)?;
                self.type_move(from, beside, stop)?;
                self.type_move(beside, to, stop)
            }
            _ => {
                let Some(from) = m.from() else {
                    return Ok(());
                };
                self.type_move(from, crate::follow::target(position, m), stop)
            }
        }
    }

    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.machine.model == Model::Three {
            for _ in 0..2 {
                self.machine.press(Key::Select, KEY, stop)?;
                self.machine.run(KEY, stop)?;
            }
            self.turned = true;
        }
        self.machine.press(Key::Enter, KEY, stop)?;
        self.machine.run(KEY, stop)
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

fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Player, Halt> {
    let mut m = fresh.clone();
    m.run(2.5, stop)?;
    if !m.set_level(level, stop)? {
        return Err(Halt::Stopped);
    }
    Ok(Player {
        machine: m,
        turned: false,
    })
}

#[derive(Clone, Debug)]
pub struct Intellect {
    model: Model,
    fresh: Machine,
    level: String,
    follower: Follower<Player>,
}

impl Intellect {
    pub fn new(model: Model, set: &[u8], level: &str) -> Intellect {
        let n = level_number(model, level).unwrap_or(1);
        Intellect {
            model,
            fresh: Machine::new(model, set),
            level: n.to_string(),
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

impl Engine for Intellect {
    fn name(&self) -> &str {
        self.model.name()
    }

    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(n) = level_number(self.model, value) {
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
