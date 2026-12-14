//! What Fidelity's 6502 chess computers share, after MAME's drivers (`src/mame/fidelity/`,
//! BSD-3-Clause, copyright hap, Kevin Horton, Jonathan Gevaryahu, Sandro Ronco; thanks to
//! Berger and yoyo_chessboard):
//!
//! - the CPU: an NMOS 6502 or Rockwell's R65C02, its time counted in cycles of its crystal;
//! - the IRQ, from a 555 timer or a divided crystal: a pulse a few µs long, 600 times a second
//!   on most boards;
//! - the dynamic clock divider of the Prestige, Elite, SC12 and Elegance boards
//!   (`fidelity/clockdiv.cpp`): the CPU runs at half or a quarter of its clock while A13 or A14
//!   is high on the address bus, for their slow ROMs;
//! - the squares the board's sensors see: occupied (magnets) or pressed (pressure);
//! - the LEDs and digits, a matrix driven a row at a time, read by how long each was lit.
//!
//! Time is kept in whole cycles; the machine runs until its next event (an edge of the IRQ, a
//! pressed square let go, a look at `stop`), with nothing polled between two instructions.

use std::sync::Arc;

use mos6502::Variant;
use mos6502::cpu::CPU;
use mos6502::instruction::{Mos65C02, Nmos6502};
use mos6502::memory::Bus;
use shakmaty::{Bitboard, CastlingSide, Chess, Move, Position, Square};

use crate::follow::Halt;
use crate::pressure::{FINGER, LOOK, PAUSE, PressureBoard};

/// How long a finger holds a square of a pressure board down, in ms. MAME's sensor boards read a
/// click for 100 to 200 ms; a Sensory 9 misses so short a press when it comes while the program
/// is busy elsewhere (a beep), and half a second, a hand's, does not fall in such moments.
const PRESS_MS: u64 = 500;

/// Rows of the LED matrix kept.
pub(crate) const ROWS: usize = 10;

/// The squares the sensors see, a byte a file and a byte a rank.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Squares {
    /// By file: bit `r` for rank `r` (0 the first).
    files: [u8; 8],
    /// By rank: bit `f` for file `f` (0 the a-file).
    ranks: [u8; 8],
}

impl Squares {
    /// The pieces of the starting position.
    pub(crate) fn starting() -> Squares {
        Squares {
            files: [0xc3; 8],
            ranks: [0xff, 0xff, 0, 0, 0, 0, 0xff, 0xff],
        }
    }

    pub(crate) fn set(&mut self, square: Square, on: bool) {
        let (f, r) = (usize::from(square.file()), usize::from(square.rank()));
        if on {
            self.files[f] |= 1 << r;
            self.ranks[r] |= 1 << f;
        } else {
            self.files[f] &= !(1 << r);
            self.ranks[r] &= !(1 << f);
        }
    }

    pub(crate) fn contains(&self, square: Square) -> bool {
        self.files[usize::from(square.file())] >> u32::from(square.rank()) & 1 != 0
    }

    /// File `f` (0 to 7): bit `r` for rank `r`.
    #[inline]
    pub(crate) fn file(&self, f: usize) -> u8 {
        self.files[f & 7]
    }

    /// Rank `r` (0 to 7): bit `f` for file `f`.
    #[inline]
    pub(crate) fn rank(&self, r: usize) -> u8 {
        self.ranks[r & 7]
    }
}

/// A matrix of LEDs (and digits' segments) driven a row at a time: the rows and columns driven
/// now, and how long each LED was lit since the last look.
#[derive(Clone)]
pub(crate) struct Pwm {
    rows: u16,
    columns: u16,
    since: u64,
    on: [[u32; 16]; ROWS],
}

impl Default for Pwm {
    fn default() -> Self {
        Pwm {
            rows: 0,
            columns: 0,
            since: 0,
            on: [[0; 16]; ROWS],
        }
    }
}

impl Pwm {
    /// The rows and columns driven from cycle `now`.
    #[inline]
    pub(crate) fn drive(&mut self, now: u64, rows: u16, columns: u16) {
        if rows != self.rows || columns != self.columns {
            self.settle(now);
            self.rows = rows;
            self.columns = columns;
        }
    }

    /// Adds the time since the last change to the LEDs that were lit.
    fn settle(&mut self, now: u64) {
        let elapsed = u32::try_from(now.saturating_sub(self.since)).unwrap_or(u32::MAX);
        self.since = now;
        if elapsed == 0 || self.columns == 0 {
            return;
        }
        for (row, on) in self.on.iter_mut().enumerate() {
            if self.rows >> row & 1 == 0 {
                continue;
            }
            for (column, on) in on.iter_mut().enumerate() {
                if self.columns >> column & 1 != 0 {
                    *on = on.saturating_add(elapsed);
                }
            }
        }
    }

    /// What was lit since `looked`, until `now`; the next look starts now.
    fn look(&mut self, looked: u64, now: u64) -> Glow {
        self.settle(now);
        Glow {
            on: std::mem::replace(&mut self.on, [[0; 16]; ROWS]),
            span: u32::try_from(now.saturating_sub(looked))
                .unwrap_or(u32::MAX)
                .max(1),
        }
    }
}

/// The LEDs over a look: how long each was lit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Glow {
    on: [[u32; 16]; ROWS],
    span: u32,
}

impl Glow {
    /// The share of the look the LED of `row` and `column` was lit.
    pub fn share(&self, row: usize, column: usize) -> f32 {
        let on = self.on.get(row).and_then(|r| r.get(column)).copied();
        on.unwrap_or(0) as f32 / self.span as f32
    }

    /// The LED was lit for more than `share` of the look.
    pub fn lit(&self, row: usize, column: usize, share: f32) -> bool {
        self.share(row, column) > share
    }

    /// The columns of `row` lit for more than `share` of the look, as bits.
    pub fn row(&self, row: usize, share: f32) -> u16 {
        (0..16)
            .filter(|&c| self.lit(row, c, share))
            .fold(0, |bits, c| bits | 1 << c)
    }

    /// A 7-segment digit on `row`, columns 0 (segment a) to 6 (g), as MAME numbers them.
    pub fn digit(&self, row: usize, share: f32) -> u8 {
        (self.row(row, share) & 0x7f) as u8
    }
}

/// What the last looks showed, for the LEDs that flash: the square a move goes to flashes about
/// once a second, lit for a quarter of it or more. Squares, and a row of status LEDs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Recent {
    looks: [(Bitboard, u16); 3],
}

impl Recent {
    /// What this look and the three before showed (a second, at a look every 0.25 s).
    pub(crate) fn seen(&mut self, now: (Bitboard, u16)) -> (Bitboard, u16) {
        let [a, b, c] = self.looks;
        self.looks = [b, c, now];
        (a.0 | b.0 | c.0 | now.0, a.1 | b.1 | c.1 | now.1)
    }

    /// Forgets the looks before.
    pub(crate) fn clear(&mut self) {
        *self = Recent::default();
    }
}

/// The 7-segment patterns of 0 to 9.
pub(crate) const DIGITS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x67];

/// What a board's chips share with the CPU's loop.
#[derive(Clone, Default)]
pub(crate) struct Lines {
    /// The cycle count at the instruction running (the LEDs' time).
    pub now: u64,
    pub irq: bool,
    /// Bus accesses of the instruction, and those with A13 or A14 high (for the divider).
    pub accesses: u32,
    pub slow: u32,
    /// The keys held, a bit each as the driver numbers them.
    pub keys: u32,
    /// The squares the sensors see.
    pub board: Squares,
    pub leds: Pwm,
}

impl Lines {
    /// Counts an access for the clock divider.
    #[inline]
    pub(crate) fn count(&mut self, address: u16) {
        self.accesses += 1;
        self.slow += u32::from(address & 0x6000 != 0);
    }

    /// Drives the LED matrix from now.
    #[inline]
    pub(crate) fn drive(&mut self, rows: u16, columns: u16) {
        self.leds.drive(self.now, rows, columns);
    }
}

/// A board's memory and I/O, as the CPU sees them.
pub(crate) trait Wiring: Bus + Clone {
    fn lines(&mut self) -> &mut Lines;
    fn lines_ref(&self) -> &Lines;
}

/// The CPUs of these boards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chip {
    Nmos,
    Rockwell,
}

/// A board's clocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Clocks {
    pub chip: Chip,
    /// The CPU's crystal, in Hz.
    pub clock: u32,
    /// The IRQ's frequency (Hz) and pulse (ns).
    pub irq_hz: u32,
    pub irq_ns: u32,
    /// The clock divider on A13/A14: 1 (none), 2 or 4.
    pub divider: u32,
}

#[derive(Clone)]
enum Cpu<W: Wiring> {
    Nmos(CPU<W, Nmos6502>),
    Rockwell(CPU<W, Mos65C02<true, false>>),
}

macro_rules! with_cpu {
    ($cpu:expr, $c:ident => $body:expr) => {
        match $cpu {
            Cpu::Nmos($c) => $body,
            Cpu::Rockwell($c) => $body,
        }
    };
}

/// Runs the CPU until cycle `deadline`, counting its instructions in `count`; false if it met an
/// instruction it cannot run. With the divider (`DIV`), each cycle with A13 or A14 high lasts
/// `extra` cycles more: the accesses the bus counted, and the instruction's other cycles if it
/// runs from there.
#[inline]
fn steps<W: Wiring, V: Variant, const DIV: bool>(
    cpu: &mut CPU<W, V>,
    deadline: u64,
    extra: u32,
    count: &mut u32,
) -> bool {
    while cpu.cycles < deadline {
        *count = count.wrapping_add(1);
        cpu.memory.lines().now = cpu.cycles;
        if DIV {
            let before = cpu.cycles as u32;
            let slow_pc = cpu.registers.program_counter & 0x6000 != 0;
            if !cpu.single_step() {
                return false;
            }
            let spent = (cpu.cycles as u32).wrapping_sub(before);
            let lines = cpu.memory.lines();
            let internal = spent.saturating_sub(lines.accesses);
            let slow = lines.slow + if slow_pc { internal } else { 0 };
            lines.accesses = 0;
            lines.slow = 0;
            cpu.cycles += u64::from(slow * extra);
        } else if !cpu.single_step() {
            return false;
        }
    }
    true
}

/// A Fidelity 6502 machine: its CPU, its board's wiring `W`, its time in cycles.
#[derive(Clone)]
pub(crate) struct Machine6502<W: Wiring> {
    cpu: Cpu<W>,
    clock: u64,
    /// Cycles between two IRQs, and how long the line is held.
    period: u64,
    pulse: u64,
    /// Cycles a slow cycle lasts more (divider − 1).
    extra: u32,
    /// Cycles a pressed square reads pressed ([`PRESS_MS`]).
    press: u64,
    next_irq: u64,
    irq_off: u64,
    /// When the pressed square is let go.
    release: u64,
    pressed: Option<Square>,
    /// When `stop` is next looked at, and how often.
    check: u64,
    check_every: u64,
    looked: u64,
    /// Instructions run.
    instructions: u64,
}

impl<W: Wiring> Machine6502<W> {
    /// The machine switched on: reset, its wiring `io`.
    pub(crate) fn new(clocks: Clocks, io: W) -> Machine6502<W> {
        let mut cpu = match clocks.chip {
            Chip::Nmos => Cpu::Nmos(CPU::new(io, Nmos6502)),
            Chip::Rockwell => Cpu::Rockwell(CPU::new(io, Mos65C02::<true, false>)),
        };
        with_cpu!(&mut cpu, c => c.reset());
        let clock = u64::from(clocks.clock);
        let period = clock / u64::from(clocks.irq_hz.max(1));
        Machine6502 {
            cpu,
            clock,
            period,
            pulse: (clock * u64::from(clocks.irq_ns) / 1_000_000_000).max(1),
            extra: clocks.divider.max(1) - 1,
            press: clock * PRESS_MS / 1000,
            next_irq: period,
            irq_off: u64::MAX,
            release: u64::MAX,
            pressed: None,
            check: 0,
            check_every: (clock / 500).max(1),
            looked: 0,
            instructions: 0,
        }
    }

    pub(crate) fn io(&mut self) -> &mut W {
        with_cpu!(&mut self.cpu, c => &mut c.memory)
    }

    pub(crate) fn io_ref(&self) -> &W {
        with_cpu!(&self.cpu, c => &c.memory)
    }

    pub(crate) fn cycles(&self) -> u64 {
        with_cpu!(&self.cpu, c => c.cycles)
    }

    /// The instructions the CPU ran since it was switched on.
    pub(crate) fn instructions(&self) -> u64 {
        self.instructions
    }

    /// The machine's time since it was switched on.
    pub(crate) fn seconds(&self) -> f64 {
        self.cycles() as f64 / self.clock as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub(crate) fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let cycles = (seconds.max(0.0) * self.clock as f64) as u64;
        self.run_cycles(cycles, stop)
    }

    /// Runs the machine for `cycles` of its clock.
    pub(crate) fn run_cycles(&mut self, cycles: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cycles() + cycles;
        loop {
            let now = self.cycles();
            if now >= self.next_irq {
                self.irq_off = self.next_irq + self.pulse;
                self.next_irq += self.period;
                self.io().lines().irq = true;
            }
            if now >= self.irq_off {
                self.irq_off = u64::MAX;
                self.io().lines().irq = false;
            }
            if now >= self.release {
                self.release = u64::MAX;
                if let Some(square) = self.pressed.take() {
                    self.io().lines().board.set(square, false);
                }
            }
            if now >= self.check {
                self.check = now + self.check_every;
                if stop() {
                    return Err(Halt::Stopped);
                }
            }
            if now >= end {
                return Ok(());
            }
            let deadline = end
                .min(self.next_irq)
                .min(self.irq_off)
                .min(self.release)
                .min(self.check);
            let extra = self.extra;
            let mut count = 0;
            let ran = with_cpu!(&mut self.cpu, c => if extra == 0 {
                steps::<W, _, false>(c, deadline, 0, &mut count)
            } else {
                steps::<W, _, true>(c, deadline, extra, &mut count)
            });
            self.instructions += u64::from(count);
            if !ran {
                return Err(Halt::Crashed);
            }
        }
    }

    /// Holds the keys `bits` down for two thirds of `seconds`, then lets them go for the rest.
    pub(crate) fn press_keys(
        &mut self,
        bits: u32,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.io().lines().keys |= bits;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io().lines().keys &= !bits;
        self.run(seconds / 3.0, stop)
    }

    /// Presses `square` (a pressure board): it reads pressed for the board's moment, then the
    /// machine runs for the rest of `seconds`.
    pub(crate) fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        if let Some(old) = self.pressed.take() {
            self.io().lines().board.set(old, false);
        }
        self.io().lines().board.set(square, true);
        self.pressed = Some(square);
        self.release = self.cycles() + self.press;
        self.run(seconds, stop)
    }

    /// Puts a piece on `square` or lifts it (a board of magnets), then runs for `seconds`.
    pub(crate) fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.io().lines().board.set(square, occupied);
        self.run(seconds, stop)
    }

    /// The LEDs since the last look.
    pub(crate) fn look(&mut self) -> Glow {
        let (looked, now) = (self.looked, self.cycles());
        self.looked = now;
        self.io().lines().leds.look(looked, now)
    }
}

/// Copies `bytes` into `image` from `at`, as much as fits.
pub(crate) fn put(image: &mut [u8], at: usize, bytes: &[u8]) {
    let end = (at + bytes.len()).min(image.len());
    if at < end {
        image[at..end].copy_from_slice(&bytes[..end - at]);
    }
}

/// The 64 KB address space of a board's ROMs, unmapped bytes high.
pub(crate) fn blank() -> Vec<u8> {
    vec![0xff; 0x1_0000]
}

/// A 64 KB image as the CPU reads it.
pub(crate) fn rom64(image: &[u8]) -> Arc<[u8; 0x1_0000]> {
    let mut rom = Box::new([0xff; 0x1_0000]);
    put(&mut rom[..], 0, image);
    Arc::from(rom)
}

/// The rook of a castling and the pawn taken en passant, pressed on a pressure board once the
/// machine asks for them, after the move's piece: each when its square lights up, two seconds at
/// most (Ronco's interfaces wait a second); a machine shows them only after it has taken the
/// move's piece, and misses them pressed sooner.
pub(crate) fn extra_pieces<M: PressureBoard>(
    machine: &mut M,
    position: &Chess,
    m: Move,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    let back = position.turn().backrank();
    let squares = match m {
        Move::Castle { king, rook } => {
            let side = CastlingSide::from_queen_side(rook < king);
            [
                Some(rook),
                Some(Square::from_coords(side.rook_to_file(), back)),
            ]
        }
        Move::EnPassant { from, to } => [Some(Square::from_coords(to.file(), from.rank())), None],
        _ => return Ok(()),
    };
    for square in squares.into_iter().flatten() {
        machine.look_squares();
        for _ in 0..8 {
            machine.run(LOOK, stop)?;
            if machine.look_squares().0.contains(square) {
                break;
            }
        }
        machine.press_square(square, FINGER, stop)?;
        machine.run(PAUSE, stop)?;
    }
    Ok(())
}
