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

use crate::bus65::{self, Cpu65, Io65, Memory};
use crate::devices::leds::{Duty, LedMatrix};
use shakmaty::{Bitboard, CastlingSide, Chess, Move, Position, Square};

use crate::follow::Halt;
use crate::player::pressure::{FINGER, LOOK, PAUSE, PressureBoard};

/// How long a finger holds a square of a pressure board down, in ms. MAME's sensor boards read a
/// click for 100 to 200 ms; a Sensory 9 misses so short a press when it comes while the program
/// is busy elsewhere (a beep), and half a second, a hand's, does not fall in such moments.
const PRESS_MS: u64 = 500;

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

/// The LEDs of a board: ten rows of sixteen (digits' segments among them).
type Leds = LedMatrix<{ 10 * 16 }>;

/// The LEDs over a look.
pub(crate) type Glow = Duty<{ 10 * 16 }>;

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

/// What a board's chips share with the machine.
#[derive(Clone)]
pub(crate) struct Lines {
    /// The cycle count at the instruction running (the LEDs' time), as its I/O sets it.
    pub now: u64,
    /// The keys held, a bit each as the driver numbers them.
    pub keys: u32,
    /// The squares the sensors see.
    pub board: Squares,
    pub leds: Leds,
}

impl Default for Lines {
    fn default() -> Self {
        Lines {
            now: 0,
            keys: 0,
            board: Squares::default(),
            leds: Leds::new(16),
        }
    }
}

impl Lines {
    /// Drives the LED matrix from now.
    #[inline]
    pub(crate) fn drive(&mut self, rows: u16, columns: u16) {
        self.leds
            .drive(self.now, u32::from(rows), u32::from(columns));
    }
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

/// A board's I/O on the shared bus, as the CPU sees it: the time at an access is
/// [`bus65::Pins::now`], to set in [`Lines::now`] for the LEDs.
pub(crate) trait Wiring: Io65 + Clone {
    fn lines(&mut self) -> &mut Lines;
    fn lines_ref(&self) -> &Lines;
}

/// A Fidelity 6502 machine on the shared bus: its CPU, its memory, its board's wiring `W`, its
/// time in cycles.
#[derive(Clone)]
pub(crate) struct Machine6502<W: Wiring> {
    cpu: Cpu65,
    mem: Memory,
    io: W,
    clock: u64,
    /// Cycles between two IRQs, and how long the line is held.
    period: u64,
    pulse: u64,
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
}

impl<W: Wiring> Machine6502<W> {
    /// The machine switched on: reset, its memory `mem` (its pages mapped), its wiring `io`.
    /// With the divider, every access is counted (out of line); a CPU that waits (WAI) steps a
    /// cycle at a time, the divider applied to each.
    pub(crate) fn new(clocks: Clocks, mut mem: Memory, mut io: W) -> Machine6502<W> {
        let mut cpu = Cpu65::new(match clocks.chip {
            Chip::Nmos => bus65::Chip::M6502,
            Chip::Rockwell => bus65::Chip::R65c02,
        });
        mem.pins.extra = clocks.divider.max(1) - 1;
        if mem.pins.extra != 0 {
            mem.map.counted();
        }
        mem.pins.idle_on_wait = false;
        cpu.reset(&mut mem.bus(&mut io));
        let clock = u64::from(clocks.clock);
        let period = clock / u64::from(clocks.irq_hz.max(1));
        Machine6502 {
            cpu,
            mem,
            io,
            clock,
            period,
            pulse: (clock * u64::from(clocks.irq_ns) / 1_000_000_000).max(1),
            press: clock * PRESS_MS / 1000,
            next_irq: period,
            irq_off: u64::MAX,
            release: u64::MAX,
            pressed: None,
            check: 0,
            check_every: (clock / 500).max(1),
        }
    }

    pub(crate) fn io(&mut self) -> &mut W {
        &mut self.io
    }

    pub(crate) fn io_ref(&self) -> &W {
        &self.io
    }

    /// The memories.
    pub(crate) fn mem(&mut self) -> &mut Memory {
        &mut self.mem
    }

    pub(crate) fn cycles(&self) -> u64 {
        self.cpu.cycles()
    }

    /// The instructions the CPU ran since it was switched on.
    pub(crate) fn instructions(&self) -> u64 {
        self.mem.pins.instructions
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
                self.mem.pins.set_irq(true);
            }
            if now >= self.irq_off {
                self.irq_off = u64::MAX;
                self.mem.pins.set_irq(false);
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
            // The IRQ changes only between two slices.
            self.mem.pins.deadline = end
                .min(self.next_irq)
                .min(self.irq_off)
                .min(self.release)
                .min(self.check);
            if !self.cpu.run(&mut self.mem.bus(&mut self.io)) {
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
        let now = self.cycles();
        self.io().lines().leds.look(now)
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
    let mut rom = crate::image::exact::<0x1_0000>(Vec::new(), 0xff);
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
