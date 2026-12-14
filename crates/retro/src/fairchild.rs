//! What the Fairchild F8 machines share: the CPU and its support chip's timer run by
//! deadlines, the reset line held, their LED digits read by their on-times.
//!
//! The CPU runs in slices of a few dozen instructions: each slice ends at the next deadline (a
//! pressed square let go, the end of the run, or at most [`SLICE`] clock cycles), where the board
//! is serviced. The support chip's timer is clocked with every instruction, as it must be to
//! interrupt the instruction after it times out.

use std::sync::Arc;

use crate::cpu::f8::{Bus, Cpu, Timer};
use crate::follow::Halt;
use crate::r65c02::Leds;

/// The longest slice, in clock cycles: the resolution of the LEDs' timing.
pub(crate) const SLICE: u64 = 128;
/// Slices between two looks at the stop flag (at 2 MHz, about 60 a second).
const STOP_EVERY: u32 = 256;

/// The board around the CPU, as the run loop drives it.
pub(crate) trait Board: Bus + Clone {
    /// The support chip's timer, clocked with the CPU.
    fn timer(&mut self) -> &mut Timer;
    /// The cycle count the next slice starts at.
    fn set_now(&mut self, _now: u64) {}
    /// When the board next changes by itself (a pressed square let go); `u64::MAX` if never.
    fn next_event(&self) -> u64 {
        u64::MAX
    }
    /// The change due at `now`.
    fn service(&mut self, _now: u64) {}
}

/// The CPU and its board, its time counted in its clock cycles.
#[derive(Clone)]
pub(crate) struct Core<B: Board> {
    pub(crate) cpu: Cpu,
    pub(crate) board: B,
    pub(crate) clock: u64,
    /// The reset line is held: the CPU does nothing.
    held: bool,
}

impl<B: Board> Core<B> {
    /// The CPU at power-on, on `board`, clocked at `clock` Hz.
    pub(crate) fn new(board: B, clock: u64) -> Core<B> {
        Core {
            cpu: Cpu::new(),
            board,
            clock,
            held: false,
        }
    }

    pub(crate) fn cycles(&self) -> u64 {
        self.cpu.cycles
    }

    /// The machine's time since it was switched on.
    pub(crate) fn seconds(&self) -> f64 {
        self.cpu.cycles as f64 / self.clock as f64
    }

    /// `seconds` of the machine's time in clock cycles.
    pub(crate) fn cycles_in(&self, seconds: f64) -> u64 {
        (seconds.max(0.0) * self.clock as f64) as u64
    }

    /// Holds the reset line, or lets it go: the program starts again at 0 (RAM and the timer
    /// keep their contents).
    pub(crate) fn hold_reset(&mut self, held: bool) {
        if self.held && !held {
            self.cpu.reset();
        }
        self.held = held;
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub(crate) fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles + self.cycles_in(seconds);
        self.run_until(end, stop)
    }

    /// Runs the machine until its cycle count reaches `end`.
    pub(crate) fn run_until(&mut self, end: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let mut slices = 0u32;
        loop {
            let now = self.cpu.cycles;
            if now >= end {
                return Ok(());
            }
            if now >= self.board.next_event() {
                self.board.service(now);
            }
            let deadline = end
                .min(now + SLICE)
                .min(self.board.next_event().max(now + 1));
            self.board.set_now(now);
            if self.held {
                // The timer runs on, its chip not reset.
                self.board.timer().clock((deadline - now) as u32);
                self.cpu.cycles = deadline;
            } else {
                while self.cpu.cycles < deadline {
                    let cycles = self.cpu.step(&mut self.board);
                    self.board.timer().clock(cycles);
                }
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
    crate::r65c02::image(parts)
}

/// The segments lit on each of the first `digits` rows of `leds` (up to 16) over a look: those
/// on for at least a third of the time of the brightest segment of the display, so that the
/// multiplexing's share of the time does not matter. Bit n is column n.
pub(crate) fn lit(leds: &Leds, digits: usize) -> [u8; 16] {
    let digits = digits.min(16);
    let mut brightest = 0f32;
    for row in 0..digits {
        for column in 0..8 {
            brightest = brightest.max(leds.duty(row, column));
        }
    }
    let mut lit = [0u8; 16];
    if brightest <= 0.0 {
        return lit;
    }
    for (row, segments) in lit.iter_mut().enumerate().take(digits) {
        for column in 0..8 {
            if leds.duty(row, column) * 3.0 >= brightest {
                *segments |= 1 << column;
            }
        }
    }
    lit
}
