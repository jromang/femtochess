//! Fidelity's first Chess Challengers, Ron Nelson's programs on an Intel 8080: the Chess
//! Challenger (1977), the first chess computer sold, its upgraded version known as the Chess
//! Challenger 3 (1977), and the Chess Challenger 10 version C (model UCC10, 1979). The hardware
//! follows MAME's driver (`src/mame/fidelity/cc1.cpp`, BSD-3-Clause, copyright hap, thanks to
//! Berger and Sean Riddle):
//!
//! - an 8080A at 2 MHz, 2 or 4 KB of ROM at `$0000` (the UCC10's 8 KB at `$0000` and `$2000`),
//!   512 bytes of RAM at `$1000`, no interrupt;
//! - an 8255: port A reads the keypad through a 74148 priority encoder (bits 0 to 3, `$F` with
//!   no key), its three other keys (bits 5 to 7, low when pressed) and a 555 monostable (bit
//!   4), the program's clock: port C's bit 6 falling triggers it for 17 ms; port B writes the
//!   digits' segments, port C selects the digits (bits 0 to 3);
//! - the RE key resets the CPU.
//!
//! No board: the moves are typed on the keypad (castling and en passant as two moves after DM
//! on the first two) and read on the display. The Chess Challenger numbers the files 1 to 8 and
//! the ranks A to H; the first two play from the top of the board, so the board is turned round
//! when they play White. CB-Emu's modified Chess Challenger 1 displays files A to H and ranks
//! 1 to 8. Its keypad and the orientation when playing White stay the same.
//!
//! The ROMs are the user's own (`engines/retro/cc1.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{CastlingSide, Chess, File, Move, Position, Rank, Role, Square};

use crate::bus8::{Io80, Map, Pins80};
use crate::cpu::i8080;
pub use crate::follow::Halt;
use crate::i8255::I8255;
use crate::keypad::{self, ENTER, FILES_LOW_G, KEY, Keypad, RANKS};
use crate::run80::{Lit, Memories, Sampler, Timebase};

/// The machines of this driver, by their ROM set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// Chess Challenger, 1977.
    Cc1,
    /// Chess Challenger with conventional file and rank labels.
    Cc1Modified,
    /// Chess Challenger (upgraded version, 3 levels), 1977.
    Cc3,
    /// Chess Challenger (model UCC10, 10 levels), 1979.
    Cc10c,
}

/// The CPU clock: 2 MHz (an 18 MHz crystal through an 8224).
pub const CLOCK: u32 = 2_000_000;

impl Model {
    pub const ALL: [Model; 4] = [Model::Cc1, Model::Cc1Modified, Model::Cc3, Model::Cc10c];

    /// The ROM set, the name on the card (`cc1.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Cc1 => "cc1",
            Model::Cc1Modified => "cc1x",
            Model::Cc3 => "cc3",
            Model::Cc10c => "cc10c",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Cc1 => "Chess Challenger 1977",
            Model::Cc1Modified => "Chess Challenger 1 (modified) 1977",
            Model::Cc3 => "Chess Challenger 3 1977",
            Model::Cc10c => "Chess Challenger 10 C 1979",
        }
    }

    /// The model of a ROM set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The ROM from `$0000`, 16 KB, from the set's ROM (`rom::load_set`): the UCC10's 8 KB
    /// file's halves at `$0000` and `$2000`; `$FF` where there is none.
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x4000]> {
        let low = &set[..set.len().min(0x1000)];
        let high = set.get(0x1000..).unwrap_or(&[]);
        crate::r65c02::image(&[(0, low), (0x2000, high)])
    }

    /// The highest level the machine takes.
    fn levels(self) -> u8 {
        match self {
            Model::Cc1 | Model::Cc1Modified => 1,
            Model::Cc3 => 3,
            Model::Cc10c => 10,
        }
    }
}

/// The keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A square's file or rank: 1 (A1) to 8 (H8).
    Number(u8),
    /// EN: enters a move.
    Enter,
    /// DM: the machine's move; before a castling or an en passant capture, a move in two; on
    /// the UCC10, PB too.
    DisplayMove,
    /// CL: clears; the UCC10's level.
    Clear,
}

/// What serves each page: A12 high the RAM (512 bytes, mirrored), low the ROM, mirrored every
/// 8 KB; the UCC10's every 16 KB, its second 4 KB at `$2000`.
fn map(ucc10: bool) -> Map {
    let mut map = Map::new().window(0x0000..0x1000, 0);
    let block = if ucc10 { 0x4000 } else { 0x2000 };
    for base in (0..0x1_0000).step_by(block) {
        map = map
            .rom(base..base + 0x1000, 0, 0xfff)
            .ram(base + 0x1000..base + 0x2000, 0, 0x1ff);
        if ucc10 {
            map = map.rom(base + 0x2000..base + 0x3000, 0x2000, 0xfff).ram(
                base + 0x3000..base + 0x4000,
                0,
                0x1ff,
            );
        }
    }
    map
}

/// Everything the CPU sees beyond its memory.
#[derive(Clone)]
struct Io {
    ppi: I8255,
    /// Port C: the digits selected (bits 0 to 3), the 555's trigger (bit 6).
    select: u8,
    segments: u8,
    /// The 555's output is high until this cycle.
    monostable: u64,
    now: u64,
    /// The 74148's code of the number key held (0 for 1 … 7 for 8, `$F` for none), the other
    /// keys (bit 0 EN, 1 DM, 2 CL).
    code: u8,
    keys: u8,
    display: Sampler,
}

/// The 555's time: 17 ms.
const MONOSTABLE: u64 = CLOCK as u64 * 17 / 1000;

impl Io {
    /// Port A: the 74148's code of the highest key held, the other keys (low when pressed),
    /// the 555.
    fn port_a(&self) -> u8 {
        let mut data = self.code | (!self.keys << 5 & 0xe0);
        if self.now < self.monostable {
            data |= 0x10;
        }
        data
    }

    fn port_c(&mut self, data: u8) {
        // Bit 6 falling triggers the 555, unless it runs.
        if !data & self.select & 0x40 != 0 && self.monostable < self.now {
            self.monostable = self.now + MONOSTABLE;
        }
        self.select = data;
    }
}

impl Io80 for Io {
    fn input(&mut self, pins: &mut Pins80, port: u16) -> u8 {
        self.now = pins.now();
        if port & 0x08 != 0 {
            return 0xff;
        }
        let offset = (port & 3) as u8;
        let input = if offset == 0 { self.port_a() } else { 0 };
        self.ppi.read(offset, input)
    }

    fn output(&mut self, pins: &mut Pins80, port: u16, value: u8) {
        self.now = pins.now();
        if port & 0x08 != 0 {
            return;
        }
        let changed = self.ppi.write((port & 3) as u8, value);
        if changed & 2 != 0 {
            self.segments = self.ppi.pins(1).reverse_bits() >> 1;
        }
        if changed & 4 != 0 {
            let data = self.ppi.pins(2);
            self.port_c(data);
        }
    }

    fn sample(&mut self) {
        self.display.sample(
            u16::from(self.select & 0x0f),
            u32::from(self.segments & 0x7f),
        );
    }
}

/// A first Chess Challenger, its time counted in its own cycles.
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
            memories: Memories::new(map(model == Model::Cc10c), model.image(set), vec![0; 0x200]),
            io: Box::new(Io {
                ppi: I8255::new([0xff, 0, 0]),
                select: 0,
                segments: 0,
                monostable: 0,
                now: 0,
                code: 0x0f,
                keys: 0,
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

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (code, keys) = match key {
            Key::Number(n) => (n.clamp(1, 8) - 1, 0),
            Key::Enter => (0x0f, 0x01),
            Key::DisplayMove => (0x0f, 0x02),
            Key::Clear => (0x0f, 0x04),
        };
        self.io.code = code;
        self.io.keys |= keys;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io.code = 0x0f;
        self.io.keys &= !keys;
        self.run(seconds / 3.0, stop)
    }

    /// Holds the RE key (the CPU's reset line) for `seconds`.
    pub fn reset(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.cpu.reset();
        self.run(seconds, stop)
    }

    /// The display's four digits over the look since the last call, left to right, as
    /// 7-segment patterns (bit 0 segment a … bit 6 g). The program lights the last digit for a
    /// fifth of the others' time.
    pub fn display(&mut self) -> [u8; 4] {
        let lit: Lit = self.io.display.take(100, 8);
        std::array::from_fn(|digit| lit.row(digit) as u8)
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};

use crate::follow::{Clocked, Follower, Hands, Shown};

/// The Chess Challenger's ranks A to H and files 1 to 8 (its 6 without a top bar).
const CC1_RANKS: [u8; 8] = FILES_LOW_G;
const CC1_FILES: [u8; 8] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7c, 0x07, 0x7f];
/// The UCC10's digits for its levels 1 to 10 (10: `0`), as Ronco's interface reads them.
const LEVEL_DIGITS: [u8; 10] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x67, 0x3f];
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
    /// Sets the level as Ronco's interfaces do: on the upgraded version, RE then CL once per
    /// level above the first; on the UCC10, CL until the last digit shows it. Whether the last
    /// digit shows it (the Chess Challenger, with one level, always).
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        let Some(n) = level_number(self.model, level) else {
            return Ok(false);
        };
        match self.model {
            Model::Cc1 | Model::Cc1Modified => Ok(true),
            Model::Cc3 => {
                self.reset(KEY, stop)?;
                for _ in 1..n {
                    self.press(Key::Clear, KEY, stop)?;
                    self.run(KEY, stop)?;
                }
                self.display();
                self.run(ENTER, stop)?;
                Ok(self.display()[3] == LEVEL_DIGITS[usize::from(n - 1)])
            }
            Model::Cc10c => {
                let wanted = LEVEL_DIGITS[usize::from(n - 1)];
                for _ in 0..12 {
                    self.display();
                    self.run(keypad::LOOK, stop)?;
                    if self.display()[3] == wanted {
                        return Ok(true);
                    }
                    self.press(Key::Clear, KEY, stop)?;
                }
                Ok(false)
            }
        }
    }
}

impl Player {
    /// A square on the real board as the machine sees it.
    fn seen(&self, square: Square) -> Square {
        if !self.turned {
            return square;
        }
        let rank = Rank::new(7 - u32::from(square.rank()));
        let file = if matches!(self.machine.model, Model::Cc1 | Model::Cc1Modified) {
            square.file()
        } else {
            File::new(7 - u32::from(square.file()))
        };
        Square::from_coords(file, rank)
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
        let (files, ranks) = if self.machine.model == Model::Cc1 {
            (&CC1_FILES, &CC1_RANKS)
        } else {
            (&FILES_LOW_G, &RANKS)
        };
        let from = keypad::square_in(d[0], d[1], files, ranks).map(|s| self.seen(s));
        let to = keypad::square_in(d[2], d[3], files, ranks).map(|s| self.seen(s));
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
    /// The piece's square, the square it goes to, EN. On the first two, a castling is DM, the
    /// king's move, then the rook's; an en passant capture is DM, the pawn taking sideways,
    /// then its step forward (Ronco's interfaces). These machines promote to a queen: another
    /// piece cannot be given to them.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Stopped);
        }
        let two_steps = self.machine.model != Model::Cc10c;
        match m {
            Move::Castle { king, rook } if two_steps => {
                let side = CastlingSide::from_queen_side(rook < king);
                let back = position.turn().backrank();
                self.machine.press(Key::DisplayMove, KEY, stop)?;
                self.type_move(king, Square::from_coords(side.king_to_file(), back), stop)?;
                self.type_move(rook, Square::from_coords(side.rook_to_file(), back), stop)
            }
            Move::EnPassant { from, to } if two_steps => {
                let beside = Square::from_coords(to.file(), from.rank());
                self.machine.press(Key::DisplayMove, KEY, stop)?;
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

    /// The machine plays White (Ronco's interfaces): the Chess Challenger is given a move from
    /// a1 to a1, the upgraded version DM twice and EN, both then play from the top; the UCC10
    /// DM and EN.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match self.machine.model {
            Model::Cc1 | Model::Cc1Modified => {
                self.type_move(Square::A1, Square::A1, stop)?;
                self.turned = true;
            }
            Model::Cc3 => {
                for key in [Key::DisplayMove, Key::DisplayMove, Key::Enter] {
                    self.machine.press(key, KEY, stop)?;
                    self.machine.run(KEY, stop)?;
                }
                self.turned = true;
            }
            Model::Cc10c => {
                self.machine.press(Key::DisplayMove, KEY, stop)?;
                self.machine.press(Key::Enter, KEY, stop)?;
            }
        }
        Ok(())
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

/// The machine switched on and set to `level` (Ronco's interfaces: RE, a second, the level).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Player, Halt> {
    let mut m = fresh.clone();
    m.run(0.5, stop)?;
    m.reset(ENTER, stop)?;
    m.run(ENTER, stop)?;
    if level_number(m.model, level) != Some(1) {
        m.set_level(level, stop)?;
    }
    Ok(Player {
        machine: m,
        turned: false,
    })
}

/// A first Chess Challenger playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct FirstChallenger {
    model: Model,
    fresh: Machine,
    level: String,
    follower: Follower<Player>,
}

impl FirstChallenger {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: the Chess Challenger has
    /// one; the upgraded version `1` (the quickest) to `3`, the UCC10 `1` to `10`.
    pub fn new(model: Model, set: &[u8], level: &str) -> FirstChallenger {
        let n = level_number(model, level).unwrap_or(1);
        FirstChallenger {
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

impl Engine for FirstChallenger {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `1` to `3` on the upgraded version, `1` to `10` on the UCC10.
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
