//! What the R65C02 machines of [`crate::sexpert`], [`crate::cexpert`], [`crate::dominator`] and
//! [`crate::yeno`] share: the CPU run by deadlines, their periodic interrupt, the LEDs' on-times,
//! and how a machine on a sensory board is played.
//!
//! The CPU runs in slices of a few dozen instructions: each slice ends at the next deadline (the
//! interrupt line rising or falling, a pressed square let go, the end of the run, or at most
//! [`SLICE`] cycles), where the board is serviced. Nothing is polled per instruction; the board
//! knows the time a slice started, close enough for the LEDs' duty.

use std::sync::Arc;

use crate::bus65::{self, Io65, Memory};
use crate::cpu::m65::{Cpu, R65c02};
use shakmaty::Square;

use crate::follow::Halt;

/// The longest slice, in cycles: the resolution of the LEDs' timing.
pub(crate) const SLICE: u64 = 128;
/// Slices between two looks at the stop flag (at 4 MHz, about 30 a second).
const STOP_EVERY: u32 = 1024;

/// A periodic interrupt: every `cycles / per` cycles (`clock / hz` for `hz` times a second), the
/// fraction of a cycle carried from one period to the next; the line held `pulse` cycles each
/// time.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ticker {
    whole: u64,
    fraction: u32,
    per: u32,
    carried: u32,
    pulse: u64,
    next: u64,
    falls: u64,
    high: bool,
}

impl Ticker {
    pub(crate) fn new(cycles: u64, per: u32, pulse: u64) -> Ticker {
        let per = per.max(1);
        let whole = cycles / u64::from(per);
        Ticker {
            whole,
            fraction: (cycles % u64::from(per)) as u32,
            per,
            carried: 0,
            pulse: pulse.max(1),
            next: whole,
            falls: 0,
            high: false,
        }
    }

    /// The next time the line changes.
    #[inline]
    fn deadline(&self) -> u64 {
        if self.high { self.falls } else { self.next }
    }

    /// The line's change due at `now`, if any: `Some(level)`. A line raised stays up for at
    /// least an instruction, however late the instruction before ended: the CPU sees every
    /// pulse.
    #[inline]
    fn update(&mut self, now: u64) -> Option<bool> {
        if self.high && now >= self.falls {
            self.high = false;
            return Some(false);
        }
        if !self.high && now >= self.next {
            self.high = true;
            self.falls = (self.next + self.pulse).max(now + 1);
            self.next += self.whole;
            self.carried += self.fraction;
            if self.carried >= self.per {
                self.carried -= self.per;
                self.next += 1;
            }
            return Some(true);
        }
        None
    }
}

/// The board around the CPU on the shared bus, as the run loop drives it.
pub(crate) trait Board: Io65 + Clone {
    /// The cycle count the next slice starts at.
    fn set_now(&mut self, now: u64);
    /// The periodic interrupt's line, high or low: the IRQ or the NMI in `pins`.
    fn set_interrupt(&mut self, pins: &mut bus65::Pins, on: bool);
    /// When the board next changes by itself (a pressed square let go); `u64::MAX` if never.
    fn next_event(&self) -> u64 {
        u64::MAX
    }
    /// The change due at `now`.
    fn service(&mut self, _now: u64) {}
}

/// The CPU (a Rockwell R65C02, or a CMOS part running the same code), its memory and its
/// board, on the shared bus, its time counted in its own cycles.
#[derive(Clone)]
pub(crate) struct Core<B: Board> {
    cpu: Cpu<R65c02>,
    mem: Memory,
    board: B,
    ticker: Ticker,
    pub(crate) clock: u64,
}

impl<B: Board> Core<B> {
    /// The CPU reset, on `mem` and `board`, clocked at `clock` Hz, its interrupt from `ticker`.
    /// A CPU that waits (WAI) idles to the end of the slice.
    pub(crate) fn new(mut mem: Memory, mut board: B, clock: u64, ticker: Ticker) -> Core<B> {
        let mut cpu = Cpu::new();
        mem.pins.idle_on_wait = true;
        cpu.reset(&mut mem.bus(&mut board));
        Core {
            cpu,
            mem,
            board,
            ticker,
            clock,
        }
    }

    pub(crate) fn board(&mut self) -> &mut B {
        &mut self.board
    }

    /// The memories.
    pub(crate) fn mem(&mut self) -> &mut Memory {
        &mut self.mem
    }

    pub(crate) fn cycles(&self) -> u64 {
        self.cpu.cycles()
    }

    /// The machine's time since it was switched on.
    pub(crate) fn seconds(&self) -> f64 {
        self.cpu.cycles() as f64 / self.clock as f64
    }

    /// `seconds` of the machine's time in cycles.
    pub(crate) fn cycles_in(&self, seconds: f64) -> u64 {
        (seconds.max(0.0) * self.clock as f64) as u64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub(crate) fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles() + self.cycles_in(seconds);
        self.run_until(end, stop)
    }

    /// Runs the machine until its cycle count reaches `end`.
    pub(crate) fn run_until(&mut self, end: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let mut slices = 0u32;
        loop {
            let now = self.cpu.cycles();
            if now >= end {
                return Ok(());
            }
            if let Some(level) = self.ticker.update(now) {
                self.board.set_interrupt(&mut self.mem.pins, level);
            }
            let event = self.board.next_event();
            if now >= event {
                self.board.service(now);
            }
            let deadline = end
                .min(now + SLICE)
                .min(self.ticker.deadline())
                .min(self.board.next_event().max(now + 1));
            self.board.set_now(now);
            // The lines change only here, between two slices. WAI waits for the next interrupt;
            // anything else is a CPU gone astray.
            self.mem.pins.deadline = deadline;
            if !bus65::run(&mut self.cpu, &mut self.mem.bus(&mut self.board)) {
                return Err(Halt::Crashed);
            }
            slices = slices.wrapping_add(1);
            if slices.is_multiple_of(STOP_EVERY) && stop() {
                return Err(Halt::Stopped);
            }
        }
    }
}

/// The ROM image, `N` bytes (a power of two), from `bytes` placed at `at`; the rest `0xFF`.
pub(crate) fn image<const N: usize>(parts: &[(usize, &[u8])]) -> Arc<[u8; N]> {
    let mut bytes = vec![0xff; N];
    for &(at, part) in parts {
        let end = (at + part.len()).min(N);
        if at < end {
            bytes[at..end].copy_from_slice(&part[..end - at]);
        }
    }
    let bytes: Arc<[u8]> = Arc::from(bytes);
    // Built on the heap: an array this size would not fit a small task's stack.
    Arc::<[u8; N]>::try_from(bytes).unwrap_or_else(|_| unreachable!("the image has N bytes"))
}

/// LEDs in a matrix: rows chosen by a select mask, columns by a data byte (a row's column
/// lit when both are); their on-times added up as the program drives them.
#[derive(Clone, Debug)]
pub(crate) struct Lamps {
    select: u16,
    data: u8,
    since: u64,
    on: [u64; 128],
}

impl Default for Lamps {
    fn default() -> Self {
        Lamps {
            select: 0,
            data: 0,
            since: 0,
            on: [0; 128],
        }
    }
}

impl Lamps {
    /// The program drives rows `select` (bit n for row n) with columns `data`, at `now`.
    #[inline]
    pub(crate) fn drive(&mut self, now: u64, select: u16, data: u8) {
        if select == self.select && data == self.data {
            return;
        }
        self.settle(now);
        self.select = select;
        self.data = data;
    }

    /// Adds the time since the last change to the LEDs that were lit.
    fn settle(&mut self, now: u64) {
        let elapsed = now.saturating_sub(self.since);
        self.since = now;
        if elapsed == 0 || self.data == 0 {
            return;
        }
        let mut rows = self.select;
        while rows != 0 {
            let row = rows.trailing_zeros() as usize & 15;
            rows &= rows - 1;
            let mut columns = self.data;
            while columns != 0 {
                let column = columns.trailing_zeros() as usize & 7;
                columns &= columns - 1;
                self.on[row * 8 + column] += elapsed;
            }
        }
    }

    /// The LEDs' duty since `since` (the last look), up to `now`; their counts started again.
    pub(crate) fn take(&mut self, since: u64, now: u64) -> Leds {
        self.settle(now);
        let span = now.saturating_sub(since).max(1) as f32;
        let on = std::mem::replace(&mut self.on, [0; 128]);
        Leds {
            duty: on.map(|t| t as f32 / span),
        }
    }
}

/// The LEDs over a look: the share of the time each was on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leds {
    duty: [f32; 128],
}

impl Leds {
    /// The share of the look the LED of `row` (0 to 15) and `column` (0 to 7) was on.
    pub fn duty(&self, row: usize, column: usize) -> f32 {
        self.duty[(row & 15) * 8 + (column & 7)]
    }
}

/// A sensory board's squares pressed one at a time: the one pressed reads as pressed until
/// `until` (MAME's sensor board delay).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Press {
    pub(crate) square: Option<Square>,
    pub(crate) until: u64,
}

impl Press {
    /// The rank's squares pressed, for `rank` 0 (the first) to 7: bit 0 for the a-file.
    #[inline]
    pub(crate) fn rank(&self, rank: u32) -> u8 {
        match self.square {
            Some(s) if u32::from(s.rank()) == rank => 1 << (u32::from(s.file()) & 7),
            _ => 0,
        }
    }

    /// The file's squares pressed, for `file` 0 (a) to 7: bit 0 for the first rank.
    #[inline]
    pub(crate) fn file(&self, file: u32) -> u8 {
        match self.square {
            Some(s) if u32::from(s.file()) == file => 1 << (u32::from(s.rank()) & 7),
            _ => 0,
        }
    }

    pub(crate) fn next_event(&self) -> u64 {
        if self.square.is_some() {
            self.until
        } else {
            u64::MAX
        }
    }

    pub(crate) fn service(&mut self, now: u64) {
        if now >= self.until {
            self.square = None;
        }
    }
}

// ---- Playing a machine on its sensory board ----

use shakmaty::{Bitboard, CastlingSide, Chess, Move, Position, Role};

use crate::follow::{Shown, move_from_to, target};

/// How long a hand stays on a square or a finger on a key, and the pause between two touches
/// (seconds of the machine's time).
pub(crate) const FINGER: f64 = 1.0;
pub(crate) const PAUSE: f64 = 0.5;
/// How often the LEDs are looked at while the machine thinks.
pub(crate) const LOOK: f64 = 0.25;
/// A square shown for this many looks is the machine's.
const STEADY: u32 = 3;

/// A machine on a sensory board: buttons pressed under the pieces, or magnets (reed switches)
/// that see where pieces stand, as Sandro Ronco's `mame-chessengine` interfaces play them
/// (BSD-3-Clause): a move is made on the board's squares; the machine shows its own on LEDs
/// (both squares, or the piece's first and then, once it is touched, where it goes).
pub(crate) trait Sensory {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    fn seconds(&self) -> f64;
    /// The board sees pieces (magnets): they are lifted and put down; else squares are pressed.
    fn magnets(&self) -> bool;
    /// Presses `square` (a button board), then waits for the rest of `seconds`.
    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt>;
    /// Lifts the piece on `square` or puts one there (a magnet board), then waits `seconds`.
    fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt>;
    /// Presses the key of a promotion's piece.
    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    /// The squares lit since the last look.
    fn look(&mut self) -> Bitboard;
    /// How long a look lasts: longer than the LEDs' flashing (a machine that shows its move's
    /// two squares in turn shows both in one look).
    fn look_time(&self) -> f64 {
        LOOK
    }
    /// Presses the taken pawn's square after an en passant capture (else it is taken off the
    /// board unseen, as on Yeno's board).
    fn presses_taken_pawn(&self) -> bool {
        true
    }
    /// Presses a castling's rook's squares on a button board (else the machine moves the rook
    /// on its own, as Fidelity's sensory boards do).
    fn presses_castling_rook(&self) -> bool {
        true
    }
    /// The piece of the machine's own promotion to `to`, if it shows it now (on its display or
    /// in its memory), or showed it at the last look (on its LEDs).
    fn promotion(&mut self, to: Square) -> Option<Role>;
    /// What the machine needs between two looks while it thinks (an announcement cleared).
    fn between_looks(&mut self, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
    /// The squares touched once the machine's promotion is read (CXG's machines want the
    /// promotion square pressed once more).
    fn after_promotion(&mut self, _to: Square, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
}

/// Picks up the piece on `square`: a press, or a lift.
fn pick<M: Sensory>(machine: &mut M, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    if machine.magnets() {
        machine.set_square(square, false, FINGER, stop)
    } else {
        machine.press_square(square, FINGER, stop)?;
        machine.run(PAUSE, stop)
    }
}

/// Puts a piece down on `square`, taking the one there first if `capture`.
fn drop<M: Sensory>(
    machine: &mut M,
    square: Square,
    capture: bool,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    if machine.magnets() {
        if capture {
            machine.set_square(square, false, PAUSE, stop)?;
        }
        machine.set_square(square, true, FINGER, stop)
    } else {
        machine.press_square(square, FINGER, stop)
    }
}

/// The rest of a move once its piece is down: a castling's rook, a pawn taken en passant.
fn finish<M: Sensory>(
    machine: &mut M,
    position: &Chess,
    m: Move,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    match m {
        Move::Castle { king, rook } => {
            if !machine.magnets() && !machine.presses_castling_rook() {
                return Ok(());
            }
            let side = CastlingSide::from_queen_side(rook < king);
            let to = Square::from_coords(side.rook_to_file(), position.turn().backrank());
            pick(machine, rook, stop)?;
            drop(machine, to, false, stop)
        }
        Move::EnPassant { from, to } => {
            let taken = Square::from_coords(to.file(), from.rank());
            if machine.magnets() {
                machine.set_square(taken, false, FINGER, stop)
            } else if machine.presses_taken_pawn() {
                machine.press_square(taken, FINGER, stop)?;
                machine.run(PAUSE, stop)
            } else {
                Ok(())
            }
        }
        _ => Ok(()),
    }
}

/// Plays `m`, the other side's move in `position`, on the machine's board: the piece taken up
/// and put down where it goes, then a castling's rook, a pawn taken en passant, a promotion's
/// piece key.
pub(crate) fn play<M: Sensory>(
    machine: &mut M,
    position: &Chess,
    m: Move,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    let Some(from) = m.from() else {
        return Ok(());
    };
    pick(machine, from, stop)?;
    drop(
        machine,
        target(position, m),
        m.is_capture() && !m.is_en_passant(),
        stop,
    )?;
    finish(machine, position, m, stop)?;
    if let Some(role) = m.promotion() {
        machine.run(PAUSE + FINGER, stop)?;
        machine.press_promotion(role, stop)?;
    }
    Ok(())
}

/// Lets the machine run until its LEDs show the same square, the only lit one `wanted`
/// accepts, for a few looks; the square, and the machine's time at the first of those looks.
/// `None` if none shows within `longest` seconds of the machine's time, or it was stopped.
fn shown<M: Sensory>(
    machine: &mut M,
    wanted: Bitboard,
    longest: f64,
    stop: &dyn Fn() -> bool,
) -> Option<(Square, f64)> {
    let start = machine.seconds();
    let mut steady = 0;
    let mut last = None;
    let mut since = start;
    machine.look();
    while machine.seconds() - start < longest {
        machine.run(machine.look_time(), stop).ok()?;
        let square = (machine.look() & wanted).single_square();
        if square.is_some() && square == last {
            steady += 1;
        } else {
            steady = 0;
            since = machine.seconds();
        }
        last = square;
        if steady >= STEADY {
            return square.map(|s| (s, since));
        }
        machine.between_looks(stop).ok()?;
    }
    None
}

/// The machine's move in `position`: the square of the piece it moves, taken up, then the
/// square it goes to, where it is put down; the move completed on its board (a castling's rook,
/// a pawn taken en passant, a promotion's piece read on the machine), shown since its piece's
/// square was. `None` if a square does not show within `longest` seconds of the machine's time,
/// or it was stopped.
pub(crate) fn answer<M: Sensory>(
    machine: &mut M,
    position: &Chess,
    longest: f64,
    stop: &dyn Fn() -> bool,
) -> Option<Shown> {
    let moves = position.legal_moves();
    let movable = moves
        .iter()
        .filter_map(|m| m.from())
        .fold(Bitboard::EMPTY, |b, s| b | Bitboard::from_square(s));
    let (from, at) = shown(machine, movable, longest, stop)?;
    pick(machine, from, stop).ok()?;
    let targets = moves
        .iter()
        .filter(|m| m.from() == Some(from))
        .fold(Bitboard::EMPTY, |b, &m| {
            b | Bitboard::from_square(target(position, m))
        });
    let (to, _) = shown(
        machine,
        targets & !Bitboard::from_square(from),
        longest,
        stop,
    )?;
    let promotes = moves
        .iter()
        .any(|&m| m.from() == Some(from) && m.is_promotion() && target(position, m) == to);
    let mut promotion = None;
    if promotes {
        promotion = machine.promotion(to);
    }
    let capture = position.board().piece_at(to).is_some();
    drop(machine, to, capture, stop).ok()?;
    let m = if promotes {
        // Some machines tell their piece only once the pawn is down.
        for _ in 0..5 {
            if promotion.is_some() {
                break;
            }
            machine.look();
            machine.run(machine.look_time(), stop).ok()?;
            machine.look();
            promotion = machine.promotion(to);
        }
        if promotion.is_some() {
            machine.after_promotion(to, stop).ok()?;
        }
        move_from_to(position, from, to, promotion)?
    } else {
        move_from_to(position, from, to, None)?
    };
    finish(machine, position, m, stop).ok()?;
    Some(Shown { m, at })
}
