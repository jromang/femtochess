//! Novag's Chess Robot Adversary (1982), David Kittinger's MyChess program on a Z80, with a robot
//! arm that makes the machine's moves on the board itself. The hardware follows MAME's driver
//! (`src/mame/novag/robotadv.cpp`, BSD-3-Clause, copyright hap), its arm simulation included:
//!
//! - a Z80 at 6 MHz, 40 KB of ROM (`$0000`–`$5FFF`, `$8000`–`$BFFF`), 4 KB of RAM at `$C000`,
//!   1 KB of battery-backed RAM at `$D400`, an IRQ 1200 times a second (10 µs);
//! - ports `$C0` and `$C1` switch the arm's four DC motors (upper arm, forearm, lever, claw)
//!   and their directions, select the keys' lines and a row of LEDs; `$C4` latches the LEDs'
//!   data and the board's files; `$C3` reads the limit switches, `$C6` the board (inverted, a
//!   magnet sensor per square, bit 0 the eighth rank) and the keys, `$C7` the forearm's and the
//!   upper arm's optical counters;
//! - the arm: each motor counts microseconds while it runs; the claw and the lever turn round
//!   (their switches closed half a turn), the forearm and the upper arm swing (a switch at the
//!   home position). When the claw opens or closes, its place over the board (from the two
//!   arms' angles) is where it drops or picks up a piece: on the board, or on the spots for
//!   taken pieces beside it (two files on each side, without sensors).
//!
//! The machine's move is what its arm does: the board once the arm is still again. A pawn it
//! promotes it leaves on its square: the piece is asked with Verify and put there by hand. Spare
//! pieces wait beside the board, as Ronco's interface leaves them (a queen, two bishops, two
//! knights, two rooks of each colour).
//!
//! The ROMs are the user's own (`engines/retro/robotadv.zip` on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Board, Chess, Color, Move, Piece, Position, Role, Square};

use crate::cpu::z80;
pub use crate::follow::Halt;
use crate::run80::{Board80, Line, Lit, Sampler, Signal, Timebase};

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    RobotAdversary,
}

/// The CPU clock: 6 MHz.
pub const CLOCK: u32 = 6_000_000;
/// The CPU's cycles in a microsecond, the arm's unit.
const US: i32 = 6;

impl Model {
    pub const ALL: [Model; 1] = [Model::RobotAdversary];

    /// The MAME set, the name on the card (`robotadv.zip`).
    pub fn set(self) -> &'static str {
        "robotadv"
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        "Chess Robot Adversary 1982"
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The 48 KB from `$0000`, from the set's ROM (`rom::load_set`: the three 8 KB ROMs, the
    /// orange one of `$A000`, the four 2 KB ones of `$8000`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0xc000]> {
        let part = |from: usize, to: usize| set.get(from..to.min(set.len())).unwrap_or(&[]);
        crate::r65c02::image(&[
            (0, part(0, 0x6000)),
            (0xa000, part(0x6000, 0x8000)),
            (0x8000, part(0x8000, 0xa000)),
        ])
    }
}

/// The keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    TraceForward,
    Verify,
    ChangeColor,
    Review,
    Return,
    Hint,
    Level,
    Go,
    PrintList,
    /// Sound, Bishop.
    Sound,
    /// Solve Mate, Queen.
    SolveMate,
    PrintBoard,
    BestMove,
    /// Promote, King.
    Promote,
    SetUp,
    TraceBack,
    Demo,
    NewGame,
    /// Auto Play, Pawn.
    AutoPlay,
    Test,
    FormSize,
    /// Classic Game, Rook.
    ClassicGame,
    /// Emotions, Knight.
    Emotions,
    PrintMoves,
}

impl Key {
    /// The key's line (0 to 2) and bit.
    fn line_bit(self) -> (usize, u8) {
        match self {
            Key::TraceForward => (0, 0x01),
            Key::Verify => (0, 0x02),
            Key::ChangeColor => (0, 0x04),
            Key::Review => (0, 0x08),
            Key::Return => (0, 0x10),
            Key::Hint => (0, 0x20),
            Key::Level => (0, 0x40),
            Key::Go => (0, 0x80),
            Key::PrintList => (1, 0x01),
            Key::Sound => (1, 0x02),
            Key::SolveMate => (1, 0x04),
            Key::PrintBoard => (1, 0x08),
            Key::BestMove => (1, 0x10),
            Key::Promote => (1, 0x20),
            Key::SetUp => (1, 0x40),
            Key::TraceBack => (1, 0x80),
            Key::Demo => (2, 0x01),
            Key::NewGame => (2, 0x02),
            Key::AutoPlay => (2, 0x04),
            Key::Test => (2, 0x08),
            Key::FormSize => (2, 0x10),
            Key::ClassicGame => (2, 0x20),
            Key::Emotions => (2, 0x40),
            Key::PrintMoves => (2, 0x80),
        }
    }
}

/// The board's squares and the spots beside it: 12 files (8 to 11 the spots, 8 and 9 on the
/// left, 10 and 11 on the right) of 8 ranks, a piece or none on each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pieces {
    at: [Option<Piece>; 96],
}

impl Pieces {
    fn index(file: usize, rank: usize) -> usize {
        (rank & 7) * 12 + file.min(11)
    }

    /// The starting position, and the spare pieces for promotions on the outer spots (Ronco's
    /// interface: White's on the left, Black's on the right, from the seventh rank down: queen,
    /// two bishops, two knights, two rooks).
    fn start() -> Pieces {
        let mut at = [None; 96];
        for (square, piece) in Board::default() {
            at[Pieces::index(usize::from(square.file()), usize::from(square.rank()))] = Some(piece);
        }
        let spares = [
            Role::Queen,
            Role::Bishop,
            Role::Bishop,
            Role::Knight,
            Role::Knight,
            Role::Rook,
            Role::Rook,
        ];
        for (i, role) in spares.into_iter().enumerate() {
            at[Pieces::index(8, 6 - i)] = Some(role.of(Color::White));
            at[Pieces::index(11, 6 - i)] = Some(role.of(Color::Black));
        }
        Pieces { at }
    }

    /// File `file`'s occupied squares, bit n for rank 8 − n.
    fn file(&self, file: usize) -> u8 {
        let mut bits = 0;
        for rank in 0..8 {
            if self.at[Pieces::index(file, rank)].is_some() {
                bits |= 0x80 >> rank;
            }
        }
        bits
    }

    /// The board's 64 squares.
    fn board(&self) -> [Option<Piece>; 64] {
        std::array::from_fn(|i| self.at[Pieces::index(i & 7, i >> 3)])
    }
}

/// The arm: its four motors' counters (microseconds of running, signed by direction), on and
/// direction bits, the limit switches, the piece in its claw.
#[derive(Clone, Copy, Debug, Default)]
struct Arm {
    /// In the CPU's cycles: the claw, the lever, the forearm, the upper arm.
    counter: [i32; 4],
    on: u8,
    reverse: u8,
    limits: u8,
    since: u64,
    hand: Option<Piece>,
}

impl Arm {
    /// The motors' counters brought to `now`.
    fn update_counters(&mut self, now: u64) {
        let elapsed = now.saturating_sub(self.since).min(1 << 30) as i32;
        self.since = now;
        for i in 0..4 {
            if self.on & (1 << i) != 0 {
                if self.reverse & (1 << i) != 0 {
                    self.counter[i] = self.counter[i].saturating_sub(elapsed);
                } else {
                    self.counter[i] = self.counter[i].saturating_add(elapsed);
                }
            }
        }
    }

    fn update_limits(&mut self) {
        self.limits = 0;
        // The claw and the forearm's lever turn round.
        for (i, range) in [300_000 * US, 2_000_000 * US].into_iter().enumerate() {
            self.counter[i] %= range;
            if self.counter[i] > range / 2 {
                self.limits |= 1 << i;
            }
        }
        // The forearm's rotation, the upper arm's.
        if self.counter[2] <= 0 {
            self.counter[2] = 0;
            self.limits |= 4;
        }
        if self.counter[3] >= 0 {
            self.limits |= 8;
        }
    }

    /// Where the claw is, in squares from the arm's base.
    fn claw(&self) -> (f64, f64) {
        use std::f64::consts::PI;
        let us = |c: i32| f64::from(c / US);
        // The upper arm.
        let mut a = us(self.counter[3]) / 12670.0 * (PI / 180.0) + PI;
        let (mut x, mut y) = (5.43 * a.cos(), 5.43 * a.sin());
        // The elbow (home is at a slight angle).
        a += (us(self.counter[2]) / 14730.0 + 8.8) * (PI / 180.0) + 1.5 * PI;
        x += 1.07 * a.cos();
        y += 1.07 * a.sin();
        // The forearm, perpendicular to the elbow.
        a += 1.5 * PI;
        x += 5.62 * a.cos();
        y += 5.62 * a.sin();
        (x, y)
    }

    /// The square or spot under the claw, if any: (file, rank).
    fn under_claw(&self) -> Option<(usize, usize)> {
        let (mut x, mut y) = self.claw();
        let mut at = None;
        x += 4.0;
        y -= 2.1;
        if (0.0..8.0).contains(&x) && (0.0..8.0).contains(&y) {
            at = Some((x as usize, y as usize));
        }
        // The left spots.
        x += 2.4;
        y += 1.0;
        if (0.0..2.0).contains(&x) && (0.0..8.0).contains(&y) {
            at = Some((x as usize + 8, y as usize));
        }
        // The right spots.
        x -= 10.8;
        if (0.0..2.0).contains(&x) && (0.0..8.0).contains(&y) {
            at = Some((x as usize + 10, y as usize));
        }
        at.map(|(file, rank)| (file, 7 - rank.min(7)))
    }
}

/// Everything the CPU sees: memory, the arm, the board, the keys and the LEDs.
#[derive(Clone)]
struct Io {
    rom: Arc<[u8; 0xc000]>,
    ram: [u8; 0x1000],
    nvram: [u8; 0x400],
    control: [u8; 2],
    latch: u8,
    arm: Arm,
    pieces: Pieces,
    /// The board's files as the sensors see them (bit n for rank 8 − n).
    files: [u8; 8],
    keys: [u8; 3],
    leds: Sampler,
    now: u64,
    /// When the arm is next looked at by itself (MAME's 60 Hz refresh).
    next_refresh: u64,
}

impl Io {
    /// The arm brought to now: its counters and switches; when its claw opens or closes, a
    /// piece dropped or picked up under it.
    fn refresh(&mut self) {
        self.arm.update_counters(self.now);
        let before = self.arm.limits;
        self.arm.update_limits();
        if (self.arm.limits ^ before) & 1 != 0 {
            self.claw_moved();
        }
    }

    fn claw_moved(&mut self) {
        let under = self.arm.under_claw();
        if self.arm.limits & 1 != 0 {
            // The claw opens: its piece dropped, where there is room.
            if let (Some(piece), Some((file, rank))) = (self.arm.hand.take(), under) {
                let i = Pieces::index(file, rank);
                if self.pieces.at[i].is_none() {
                    self.pieces.at[i] = Some(piece);
                    self.sense();
                }
            }
        } else if self.arm.limits & 2 != 0
            && let Some((file, rank)) = under
        {
            // The claw closes with the forearm down: the piece under it picked up.
            let i = Pieces::index(file, rank);
            if let Some(piece) = self.pieces.at[i].take() {
                self.arm.hand = Some(piece);
                self.sense();
            }
        }
    }

    /// The sensors see the pieces as they are.
    fn sense(&mut self) {
        self.files = std::array::from_fn(|file| self.pieces.file(file));
    }

    fn input(&mut self) -> u8 {
        let mut data = 0;
        if self.latch != 0 {
            self.refresh();
            for file in 0..8 {
                if self.latch & (1 << file) != 0 {
                    data |= self.files[file];
                }
            }
        }
        for line in 0..3 {
            if self.control[1] >> 2 & (1 << line) != 0 {
                data |= self.keys[line];
            }
        }
        !data
    }

    /// The forearm's and the upper arm's optical counters (a count each 300 µs, 4 bits).
    fn counters(&mut self) -> u8 {
        self.refresh();
        let count = |c: i32| ((c / (300 * US)) & 0x0f) as u8;
        count(self.arm.counter[2]) << 4 | count(self.arm.counter[3])
    }
}

impl z80::Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        match address {
            0x0000..=0x5fff | 0x8000..=0xbfff => self.rom[usize::from(address)],
            0xc000..=0xcfff => self.ram[usize::from(address & 0xfff)],
            0xd400..=0xd7ff => self.nvram[usize::from(address & 0x3ff)],
            _ => 0xff,
        }
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        match address {
            0xc000..=0xcfff => self.ram[usize::from(address & 0xfff)] = value,
            0xd400..=0xd7ff => self.nvram[usize::from(address & 0x3ff)] = value,
            _ => {}
        }
    }

    fn input(&mut self, port: u16) -> u8 {
        match port & 0xff {
            0xc3 => {
                self.refresh();
                self.arm.limits << 1
            }
            0xc6 => self.input(),
            0xc7 => self.counters(),
            _ => 0xff,
        }
    }

    fn output(&mut self, port: u16, value: u8) {
        match port & 0xff {
            0xc0 => {
                // The forearm's and upper arm's motors (bits 5, 7) and directions (4, 6).
                self.refresh();
                self.arm.on = (self.arm.on & 3) | (value >> 3 & 4) | (value >> 4 & 8);
                self.arm.reverse = (self.arm.reverse & 3) | (value >> 2 & 4) | (value >> 3 & 8);
                self.control[0] = value;
            }
            0xc1 => {
                // The claw's and lever's motors; the keys' lines; the LEDs' row.
                self.refresh();
                self.arm.on = (self.arm.on & 0x0c) | (value & 3);
                self.control[1] = value;
            }
            0xc4 => self.latch = value,
            _ => {}
        }
    }
}

impl Board80 for Io {
    const CLOCKED: bool = true;

    #[inline(always)]
    fn set_now(&mut self, now: u64) {
        self.now = now;
    }

    fn sample(&mut self) {
        self.leds
            .sample(u16::from(self.control[1] >> 5), u32::from(self.latch));
    }

    fn next_event(&self) -> u64 {
        self.next_refresh
    }

    fn service(&mut self, now: u64) {
        self.now = now;
        self.refresh();
        self.next_refresh = now + u64::from(CLOCK / 60);
    }
}

/// A Robot Adversary, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: z80::Cpu,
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
    /// The machine switched on for the first time (its battery-backed memory all ones), from
    /// its set's ROM (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let pieces = Pieces::start();
        let mut io = Io {
            rom: model.image(set),
            ram: [0; 0x1000],
            nvram: [0xff; 0x400],
            control: [0; 2],
            latch: 0,
            arm: Arm::default(),
            pieces,
            files: [0; 8],
            keys: [0; 3],
            leds: Sampler::default(),
            now: 0,
            next_refresh: u64::from(CLOCK / 60),
        };
        io.sense();
        io.refresh();
        Machine {
            model,
            cpu: z80::Cpu::new(),
            io: Box::new(io),
            // The IRQ: 1200 times a second, 10 µs.
            time: Timebase::new(CLOCK, Some(Signal::new(Line::Irq, CLOCK, 1200, 60))),
        }
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.time.seconds()
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.time.run(&mut self.cpu, &mut *self.io, seconds, stop)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (line, bit) = key.line_bit();
        self.io.keys[line % 3] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io.keys[line % 3] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Lifts the piece on `square` (or puts `piece` there), then waits `seconds`.
    pub fn set_square(
        &mut self,
        square: Square,
        piece: Option<Piece>,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let i = Pieces::index(usize::from(square.file()), usize::from(square.rank()));
        self.io.pieces.at[i] = piece;
        self.io.sense();
        self.run(seconds, stop)
    }

    /// The pieces on the board's 64 squares.
    pub fn board(&self) -> [Option<Piece>; 64] {
        self.io.pieces.board()
    }

    /// The arm's motors are all still.
    pub fn arm_still(&self) -> bool {
        self.io.arm.on == 0
    }

    /// The LEDs over the look since the last call: three rows of eight.
    pub fn leds(&mut self) -> [u8; 3] {
        let lit: Lit = self.io.leds.take(50, 4);
        std::array::from_fn(|row| lit.row(row) as u8)
    }

    /// Sets the level as Ronco's interface does: written in the program's memory (`$CEB0` and
    /// `$CEB1`; the machine starts at level 2, 10 s a move).
    pub fn set_level(&mut self, level: u8) {
        self.io.ram[0xeb0] = level;
        self.io.ram[0xeb1] = level;
    }

    /// The level the program plays at.
    pub fn level(&self) -> u8 {
        self.io.ram[0xeb0]
    }

    /// Runs the machine until its arm stands still (it goes home when switched on), at most
    /// `seconds`.
    pub fn settle(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let start = self.seconds();
        let mut still = 0;
        while still < 3 && self.seconds() - start < seconds {
            self.run(0.5, stop)?;
            still = if self.arm_still() { still + 1 } else { 0 };
        }
        Ok(())
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};

use crate::follow::{Clocked, Follower, Hands, Shown};

/// How long a hand stays on a square, a finger on a key (Ronco's interface).
const HAND: f64 = 0.5;
const FINGER: f64 = 1.0;
/// How often the board is looked at while the machine thinks or moves.
const LOOK: f64 = 0.5;
/// A board standing still, the arm too, for this many looks is the machine's move made.
const STEADY: u32 = 3;

/// A level of the table: 0 to 9.
fn level_number(level: &str) -> Option<u8> {
    let n: u8 = level.trim().parse().ok()?;
    (n <= 9).then_some(n)
}

/// The pieces on the board after `m` in `position`.
fn board_after(position: &Chess, m: Move) -> [Option<Piece>; 64] {
    let mut after = position.clone();
    after.play_unchecked(m);
    let board = after.board();
    std::array::from_fn(|i| board.piece_at(Square::new(i as u32)))
}

impl Machine {
    /// Makes the other side's move on the board by hand: the piece lifted and put down where
    /// it goes (a piece taken lifted first), a castling's rook, a pawn taken en passant; a
    /// promotion's piece other than a queen told with Promote and its key (Ronco's interface).
    fn hand_move(
        &mut self,
        position: &Chess,
        m: Move,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let Some(from) = m.from() else {
            return Ok(());
        };
        let us = position.turn();
        let piece = position.board().piece_at(from);
        let to = crate::follow::target(position, m);
        self.set_square(from, None, HAND, stop)?;
        self.run(HAND, stop)?;
        if position.board().piece_at(to).is_some() && !m.is_castle() {
            self.set_square(to, None, HAND, stop)?;
        }
        let put = m.promotion().map(|role| role.of(us)).or(piece);
        self.set_square(to, put, HAND, stop)?;
        self.run(HAND, stop)?;
        match m {
            Move::Castle { king, rook } => {
                let side = shakmaty::CastlingSide::from_queen_side(rook < king);
                let rook_to = Square::from_coords(side.rook_to_file(), us.backrank());
                self.set_square(rook, None, HAND, stop)?;
                self.set_square(rook_to, Some(Role::Rook.of(us)), HAND, stop)?;
            }
            Move::EnPassant { from, to } => {
                self.set_square(
                    Square::from_coords(to.file(), from.rank()),
                    None,
                    HAND,
                    stop,
                )?;
            }
            _ => {}
        }
        if let Some(role) = m.promotion()
            && role != Role::Queen
        {
            self.run(5.0, stop)?;
            self.press(Key::Promote, FINGER, stop)?;
            let key = match role {
                Role::Rook => Key::ClassicGame,
                Role::Knight => Key::Emotions,
                _ => Key::Sound,
            };
            self.press(key, FINGER, stop)?;
        }
        Ok(())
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
        self.hand_move(position, m, stop)
    }

    /// Go: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Go, FINGER, stop)
    }

    /// Lets the machine think and move with its arm until the board, the arm still, stands as
    /// after one of the legal moves for a few looks. Its arm leaves a promoting pawn on its
    /// square: the piece is asked with Verify, the square touched, and read on the LEDs, then
    /// put in the pawn's place by hand (Ronco's interface).
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let pawn = Role::Pawn.of(position.turn());
        let moves: Vec<(Move, [Option<Piece>; 64])> = position
            .legal_moves()
            .into_iter()
            .map(|m| {
                let mut board = board_after(position, m);
                if m.is_promotion() {
                    board[usize::from(m.to())] = Some(pawn);
                }
                (m, board)
            })
            .collect();
        let start = self.seconds();
        let mut steady = 0;
        let mut last = None;
        let mut since = start;
        while self.seconds() - start < longest {
            self.run(LOOK, stop).ok()?;
            let board = self.board();
            let shown = if self.arm_still() {
                moves.iter().find(|(_, b)| *b == board).map(|&(m, _)| m)
            } else {
                None
            };
            if shown.is_some() && shown == last {
                steady += 1;
            } else {
                steady = 0;
                since = self.seconds();
            }
            last = shown;
            if steady >= STEADY {
                let m = shown?;
                if !m.is_promotion() {
                    return Some(Shown { m, at: since });
                }
                let role = self.promotion_asked(m.to(), stop).ok()?;
                let i = Pieces::index(usize::from(m.to().file()), usize::from(m.to().rank()));
                self.io.pieces.at[i] = Some(role.of(position.turn()));
                return crate::follow::move_from_to(position, m.from()?, m.to(), Some(role))
                    .map(|m| Shown { m, at: since });
            }
        }
        None
    }
}

impl Machine {
    /// The piece of the machine's promotion on `to`: Verify, the square touched (the pawn
    /// lifted a moment), the piece's LED of the third row read, Verify again.
    fn promotion_asked(&mut self, to: Square, stop: &dyn Fn() -> bool) -> Result<Role, Halt> {
        self.press(Key::Verify, FINGER, stop)?;
        let i = Pieces::index(usize::from(to.file()), usize::from(to.rank()));
        let piece = self.io.pieces.at[i];
        self.set_square(to, None, FINGER * 2.0 / 3.0, stop)?;
        self.set_square(to, piece, FINGER / 3.0, stop)?;
        self.leds();
        self.run(LOOK, stop)?;
        let row = self.leds()[2];
        self.press(Key::Verify, FINGER, stop)?;
        Ok(if row & 0x20 != 0 {
            Role::Queen
        } else if row & 0x08 != 0 {
            Role::Knight
        } else if row & 0x10 != 0 {
            Role::Bishop
        } else if row & 0x04 != 0 {
            Role::Rook
        } else {
            Role::Queen
        })
    }
}

/// The machine switched on, its arm home, and set to `level` (written in its memory, as Ronco's
/// interface does).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.settle(30.0, stop)?;
    if let Some(n) = level_number(level) {
        m.set_level(n);
    }
    m.run(0.5, stop)?;
    Ok(m)
}

/// The Robot Adversary playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct RobotAdversary {
    model: Model,
    fresh: Machine,
    level: String,
    follower: Follower<Machine>,
}

impl RobotAdversary {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: `0` to `9` (`1`, 5 s a
    /// move, the quickest of Randy's table).
    pub fn new(model: Model, set: &[u8], level: &str) -> RobotAdversary {
        let n = level_number(level).unwrap_or(1);
        RobotAdversary {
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

impl Engine for RobotAdversary {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `0` to `9`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(n) = level_number(value) {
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
