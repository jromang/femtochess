//! The 6502 family as the vintage machines on it run: the `mos6502` crate's cores, run in slices
//! up to the next event the machine's hardware schedules (a periodic interrupt, a sensor let go,
//! a timer's expiry), so nothing is polled after each instruction.

use mos6502::Variant;
use mos6502::cpu::{CPU, WaitState};
use mos6502::instruction::{Mos65C02, Nmos6502};
use mos6502::memory::Bus;

/// A machine's hardware around its CPU: memory, I/O, and the events it schedules.
pub(crate) trait Hardware: Bus {
    /// Whether it needs the time at its accesses (a VIA's timers read back, LEDs timed): the CPU's
    /// cycle count is then handed over before each instruction.
    const CLOCKED: bool = false;

    /// The cycle count at the instruction about to run (machines that are [`Self::CLOCKED`]).
    fn set_now(&mut self, _now: u64) {}

    /// The cycle of its next event; at most `u64::MAX`.
    fn next_event(&self) -> u64;

    /// Brings its devices up to cycle `now`, the events due serviced.
    fn advance(&mut self, now: u64);

    /// Whether the program can schedule an event as it runs (a timer written): the runner then
    /// runs it up to [`Self::deadline`], which its accesses may bring forward.
    const RESCHEDULES: bool = false;

    /// The cycle the slice running ends: the next event when it began, or one scheduled since.
    fn deadline(&self) -> u64 {
        u64::MAX
    }

    /// Sets the end of the slice about to run (machines that [`Self::RESCHEDULES`]).
    fn set_deadline(&mut self, _at: u64) {}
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

/// The CPU, of the machine's kind, with its hardware as its bus.
#[derive(Clone)]
pub(crate) enum Core<H: Hardware + Clone> {
    Nmos(CPU<H, Nmos6502>),
    Rockwell(CPU<H, Mos65C02<true, false>>),
    Wdc(CPU<H, Mos65C02<true, true>>),
}

macro_rules! with_cpu {
    ($core:expr, $cpu:ident => $body:expr) => {
        match $core {
            Core::Nmos($cpu) => $body,
            Core::Rockwell($cpu) => $body,
            Core::Wdc($cpu) => $body,
        }
    };
}

impl<H: Hardware + Clone> Core<H> {
    /// The CPU reset, its hardware as given.
    pub(crate) fn new(chip: Chip, io: H) -> Core<H> {
        let mut core = match chip {
            Chip::Nmos => Core::Nmos(CPU::new(io, Nmos6502)),
            Chip::Rockwell => Core::Rockwell(CPU::new(io, Mos65C02::<true, false>)),
            Chip::Wdc => Core::Wdc(CPU::new(io, Mos65C02::<true, true>)),
        };
        with_cpu!(&mut core, cpu => cpu.reset());
        core
    }

    /// Resets the CPU (its hardware as it is).
    pub(crate) fn reset(&mut self) {
        with_cpu!(self, cpu => cpu.reset());
    }

    pub(crate) fn io(&self) -> &H {
        with_cpu!(self, cpu => &cpu.memory)
    }

    pub(crate) fn io_mut(&mut self) -> &mut H {
        with_cpu!(self, cpu => &mut cpu.memory)
    }

    /// The cycles run since the machine was switched on.
    pub(crate) fn cycles(&self) -> u64 {
        with_cpu!(self, cpu => cpu.cycles)
    }

    /// Runs until cycle `end`; `false` if the CPU met an instruction it cannot run.
    pub(crate) fn run_to(&mut self, end: u64) -> bool {
        with_cpu!(self, cpu => run_cpu(cpu, end))
    }
}

/// Runs a CPU until cycle `end`, its hardware's events serviced on time.
fn run_cpu<H: Hardware, V: Variant>(cpu: &mut CPU<H, V>, end: u64) -> bool {
    loop {
        let next = cpu.memory.next_event().min(end);
        if H::RESCHEDULES {
            cpu.memory.set_deadline(next);
        }
        while cpu.cycles
            < if H::RESCHEDULES {
                cpu.memory.deadline()
            } else {
                next
            }
        {
            if H::CLOCKED {
                cpu.memory.set_now(cpu.cycles);
            }
            if !cpu.single_step() && cpu.wait_state() != WaitState::WaitingForInterrupt {
                return false;
            }
        }
        cpu.memory.advance(cpu.cycles);
        if cpu.cycles >= end {
            return true;
        }
    }
}

/// How often a running machine looks at its `stop` (cycles).
pub(crate) const STOP_EVERY: u64 = 1 << 17;

/// Runs a machine on `core` for `cycles` more, looking at `stop` now and then.
pub(crate) fn run<H: Hardware + Clone>(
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
