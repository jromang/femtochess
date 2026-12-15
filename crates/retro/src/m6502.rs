//! The 6502 family as the vintage machines on it run, on [`crate::cpu::m65`]: the CPU run on
//! the shared bus ([`crate::bus65`]) in slices up to the next event the hardware schedules (a
//! periodic interrupt, a sensor let go, a timer's expiry) for the machines on [`Core`].
//!
//! [`step`] runs an instruction for the machines with their own bus ([`Pins`]): each call site
//! of the CPU's step is a copy of the core.

use crate::bus65::{self, Cpu65, Io65, Memory};
pub(crate) use crate::cpu::m65::Bus;
use crate::cpu::m65::{Cpu, Model, State};

/// The interrupt lines a machine's hardware drives, looked at before each instruction.
pub(crate) trait Pins: Bus {
    /// The IRQ line's level.
    #[inline(always)]
    fn irq(&mut self) -> bool {
        false
    }

    /// The NMI line's level: its rising edge requests the interrupt (a line that reads `true`
    /// once, then `false`, is a pulse).
    #[inline(always)]
    fn nmi(&mut self) -> bool {
        false
    }

    /// The IRQ is held until the CPU takes it (MAME's `HOLD_LINE`): [`Pins::irq`] is then a
    /// request that reads `true` once, the line raised until the interrupt is taken.
    const HOLD_IRQ: bool = false;
}

/// Runs one instruction (or an interrupt's entry, or a cycle of a waiting CPU), the interrupt
/// lines handed to the CPU first; its cycles.
#[inline(always)]
pub(crate) fn step<M: Model, P: Pins>(cpu: &mut Cpu<M>, pins: &mut P) -> u32 {
    if P::HOLD_IRQ {
        if pins.irq() {
            cpu.hold_irq();
        }
    } else {
        cpu.set_irq(pins.irq());
    }
    cpu.set_nmi(pins.nmi());
    cpu.step(pins)
}

/// The CPU stopped for good (STP, an NMOS KIL): only a reset starts it again.
#[inline(always)]
pub(crate) fn halted<M: Model>(cpu: &Cpu<M>) -> bool {
    matches!(cpu.state(), State::Stopped | State::Jammed)
}

/// The 6502 a machine has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chip {
    /// An NMOS 6502 (also the 6504, whose 13 address lines its bus masks).
    Nmos,
    /// A Rockwell R65C02.
    Rockwell,
    /// A WDC W65C02S: Rockwell's instructions, WAI and STP.
    Wdc,
}

/// A machine's hardware around its CPU on the shared bus: its I/O, and the events it schedules.
/// The time at an access is [`bus65::Pins::now`]; the I/O brings the slice's end forward with
/// [`bus65::Pins::set_deadline`] (a timer set).
pub(crate) trait Hardware: Io65 + Clone {
    /// The cycle of its next event; at most `u64::MAX`.
    fn next_event(&self) -> u64;

    /// Brings its devices up to cycle `now`, the events due serviced, the lines they drive set.
    fn advance(&mut self, pins: &mut bus65::Pins, now: u64);

    /// Sets the lines its state drives (before each slice: the state may have changed between
    /// two runs). The I/O sets them too when an access changes them.
    fn lines(&self, _pins: &mut bus65::Pins) {}
}

/// The CPU, its memory and its hardware, on the shared bus.
#[derive(Clone)]
pub(crate) struct Core<H: Hardware> {
    cpu: Cpu65,
    mem: Memory,
    io: H,
}

impl<H: Hardware> Core<H> {
    /// The CPU reset, its memory and hardware as given. A CPU that waits (WAI) idles to the
    /// next event.
    pub(crate) fn new(chip: Chip, mut mem: Memory, io: H) -> Core<H> {
        let cpu = Cpu65::new(match chip {
            Chip::Nmos => bus65::Chip::M6502,
            Chip::Rockwell => bus65::Chip::R65c02,
            Chip::Wdc => bus65::Chip::W65c02s,
        });
        mem.pins.idle_on_wait = true;
        let mut core = Core { cpu, mem, io };
        core.reset();
        core
    }

    /// Resets the CPU (its hardware as it is).
    pub(crate) fn reset(&mut self) {
        self.cpu.reset(&mut self.mem.bus(&mut self.io));
    }

    pub(crate) fn io(&self) -> &H {
        &self.io
    }

    pub(crate) fn io_mut(&mut self) -> &mut H {
        &mut self.io
    }

    /// The memories and the lines.
    pub(crate) fn mem(&self) -> &Memory {
        &self.mem
    }

    /// The cycles run since the machine was switched on.
    pub(crate) fn cycles(&self) -> u64 {
        self.cpu.cycles()
    }

    /// Runs until cycle `end`, the hardware's events serviced on time; `false` if the CPU
    /// stopped for good.
    pub(crate) fn run_to(&mut self, end: u64) -> bool {
        loop {
            self.mem.pins.deadline = self.io.next_event().min(end);
            self.io.lines(&mut self.mem.pins);
            if !self.cpu.run(&mut self.mem.bus(&mut self.io)) {
                return false;
            }
            let now = self.cpu.cycles();
            self.io.advance(&mut self.mem.pins, now);
            if now >= end {
                return true;
            }
        }
    }
}

/// Runs a machine on `core` for `cycles` more, looking at `stop` now and then.
pub(crate) fn run<H: Hardware>(
    core: &mut Core<H>,
    cycles: u64,
    stop: &dyn Fn() -> bool,
) -> Result<(), crate::follow::Halt> {
    let end = core.cycles() + cycles;
    while core.cycles() < end {
        let slice = (core.cycles() + STOP_EVERY).min(end);
        if !core.run_to(slice) {
            return Err(crate::follow::Halt::Crashed);
        }
        if stop() {
            return Err(crate::follow::Halt::Stopped);
        }
    }
    Ok(())
}

/// How often a running machine looks at its `stop` (cycles).
pub(crate) const STOP_EVERY: u64 = 1 << 17;

/// A regular event: a periodic interrupt, LEDs looked at. Periods are in cycles, with a
/// fraction in 1/65536 for those the clock does not divide exactly.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Every {
    /// The next one, in 1/65536 cycle.
    next: u64,
    period: u64,
}

impl Every {
    /// `hz` times a second on a `clock` Hz CPU.
    pub(crate) fn new(clock: u64, hz: f64) -> Every {
        let period = ((clock as f64 / hz) * 65536.0) as u64;
        Every {
            next: period,
            period: period.max(1),
        }
    }

    /// Every `cycles` exactly.
    pub(crate) fn cycles(cycles: u64) -> Every {
        Every {
            next: cycles << 16,
            period: (cycles << 16).max(1),
        }
    }

    /// The cycle of the next one.
    #[inline]
    pub(crate) fn at(&self) -> u64 {
        self.next >> 16
    }

    /// Whether one is due at `now`; the next one scheduled if so.
    #[inline]
    pub(crate) fn due(&mut self, now: u64) -> bool {
        if now >= self.at() {
            self.next += self.period;
            true
        } else {
            false
        }
    }
}
