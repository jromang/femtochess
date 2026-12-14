//! What the machines on a Hitachi HMCS40 ([`crate::cpu::hmcs40`]) share: the CPU run by
//! deadlines, the RESET line held by a key, their displays read by their on-times.
//!
//! The CPU runs in slices: each ends at the next deadline (the end of the run, a pressed square
//! let go, or at most [`SLICE`] cycles), where the board is serviced. The board is told the
//! cycle count of each instruction it sees, so the displays' on-times are timed to the cycle
//! (the machines run 100 000 instructions a second: the cost does not matter).
//!
//! Time is counted in instruction cycles, a quarter of the oscillator's frequency.

use std::sync::Arc;

use crate::cpu::hmcs40::{Bus, Cpu, Part, ROM_WORDS};
use crate::follow::Halt;

/// The longest slice, in cycles.
const SLICE: u64 = 256;
/// Slices between two looks at the stop flag (at 100 kHz, about 6 a second).
const STOP_EVERY: u32 = 64;

/// The machine around the CPU, as the run loop drives it.
pub(crate) trait Board: Bus + Clone {
    /// The cycle count the CPU's next instruction starts at.
    fn set_now(&mut self, now: u64);
    /// When the board next changes by itself (a pressed square let go); `u64::MAX` if never.
    fn next_event(&self) -> u64 {
        u64::MAX
    }
    /// The change due at `now`.
    fn service(&mut self, _now: u64) {}
}

/// The CPU and the machine around it, its time counted in instruction cycles.
#[derive(Clone)]
pub(crate) struct Core<B: Board> {
    pub(crate) cpu: Cpu,
    pub(crate) board: B,
    /// Instruction cycles a second.
    clock: u64,
    cycles: u64,
    /// The RESET line is held: the CPU does nothing.
    held: bool,
}

impl<B: Board> Core<B> {
    /// The CPU, a `part` with `rom`, switched on in `board`, its oscillator at `oscillator` Hz.
    pub(crate) fn new(
        part: Part,
        rom: Arc<[u16; ROM_WORDS]>,
        mut board: B,
        oscillator: u64,
    ) -> Core<B> {
        let cpu = Cpu::new(part, rom, &mut board);
        Core {
            cpu,
            board,
            clock: (oscillator / 4).max(1),
            cycles: 0,
            held: false,
        }
    }

    pub(crate) fn cycles(&self) -> u64 {
        self.cycles
    }

    /// The machine's time since it was switched on.
    pub(crate) fn seconds(&self) -> f64 {
        self.cycles as f64 / self.clock as f64
    }

    /// `seconds` of the machine's time in cycles.
    pub(crate) fn cycles_in(&self, seconds: f64) -> u64 {
        (seconds.max(0.0) * self.clock as f64) as u64
    }

    /// Holds the RESET line, or lets it go: the CPU is reset while it is held.
    pub(crate) fn hold_reset(&mut self, held: bool) {
        if held && !self.held {
            self.cpu.reset(&mut self.board);
        }
        self.held = held;
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub(crate) fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cycles + self.cycles_in(seconds);
        self.run_until(end, stop)
    }

    /// Runs the machine until its cycle count reaches `end`.
    pub(crate) fn run_until(&mut self, end: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let mut slices = 0u32;
        loop {
            let now = self.cycles;
            if now >= end {
                return Ok(());
            }
            if now >= self.board.next_event() {
                self.board.service(now);
            }
            let deadline = end
                .min(now + SLICE)
                .min(self.board.next_event().max(now + 1));
            // At most SLICE cycles: counted in 32 bits.
            let budget = (deadline - now) as u32;
            if self.held {
                self.cycles = deadline;
            } else {
                let mut used = 0u32;
                while used < budget {
                    self.board.set_now(now + u64::from(used));
                    used += self.cpu.step(&mut self.board);
                }
                self.cycles = now + u64::from(used);
            }
            slices = slices.wrapping_add(1);
            if slices.is_multiple_of(STOP_EVERY) && stop() {
                return Err(Halt::Stopped);
            }
        }
    }
}

/// The ROM image, from the set's ROM (`rom::load_set`): MAME's 16-bit words.
pub(crate) fn image(set: &[u8]) -> Arc<[u16; ROM_WORDS]> {
    crate::cpu::hmcs40::rom_image(set)
}
