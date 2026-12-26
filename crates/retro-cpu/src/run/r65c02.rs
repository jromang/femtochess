//! What the R65C02 machines of Novag, CXG and Yeno share: the CPU run by deadlines and their
//! periodic interrupt.
//!
//! The CPU runs in slices of a few dozen instructions: each slice ends at the next deadline (the
//! interrupt line rising or falling, a pressed square let go, the end of the run, or at most
//! [`SLICE`] cycles), where the board is serviced. Nothing is polled per instruction; the board
//! knows the time a slice started, close enough for the LEDs' duty.

use crate::Halt;
use crate::bus65::{self, Io65, Memory};
use crate::m65::{Cpu, R65c02};
use femtochess_retro_devices::periodic::Pulse;

/// The longest slice, in cycles: the resolution of the LEDs' timing.
pub const SLICE: u64 = 128;
/// Slices between two looks at the stop flag (at 4 MHz, about 30 a second).
const STOP_EVERY: u32 = 1024;

/// The board around the CPU on the shared bus, as the run loop drives it.
pub trait Board: Io65 + Clone {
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
pub struct Core<B: Board> {
    cpu: Cpu<R65c02>,
    mem: Memory,
    board: B,
    interrupt: Pulse,
    pub clock: u64,
}

debug_of! { [impl<B: Board> std::fmt::Debug for Core<B>] "Core", clock }

impl<B: Board> Core<B> {
    /// The CPU reset, on `mem` and `board`, clocked at `clock` Hz, its interrupt line driven by
    /// `interrupt`.
    /// A CPU that waits (WAI) idles to the end of the slice.
    pub fn new(mut mem: Memory, mut board: B, clock: u64, interrupt: Pulse) -> Core<B> {
        let mut cpu = Cpu::new();
        mem.pins.idle_on_wait = true;
        cpu.reset(&mut mem.bus(&mut board));
        Core {
            cpu,
            mem,
            board,
            interrupt,
            clock,
        }
    }

    pub fn board(&mut self) -> &mut B {
        &mut self.board
    }

    /// The memories.
    pub fn mem(&mut self) -> &mut Memory {
        &mut self.mem
    }

    pub fn cycles(&self) -> u64 {
        self.cpu.cycles()
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cpu.cycles() as f64 / self.clock as f64
    }

    /// `seconds` of the machine's time in cycles.
    pub fn cycles_in(&self, seconds: f64) -> u64 {
        (seconds.max(0.0) * self.clock as f64) as u64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles() + self.cycles_in(seconds);
        self.run_until(end, stop)
    }

    /// Runs the machine until its cycle count reaches `end`.
    pub fn run_until(&mut self, end: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let mut slices = 0u32;
        loop {
            let now = self.cpu.cycles();
            if now >= end {
                return Ok(());
            }
            if let Some(level) = self.interrupt.update(now) {
                self.board.set_interrupt(&mut self.mem.pins, level);
            }
            let event = self.board.next_event();
            if now >= event {
                self.board.service(now);
            }
            let deadline = end
                .min(now + SLICE)
                .min(self.interrupt.at())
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
