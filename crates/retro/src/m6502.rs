//! The 6502 family as the vintage machines on it run, on [`crate::cpu::m65`]: the interrupt
//! lines a machine's hardware drives ([`Pins`]), looked at before each instruction, and the CPU
//! run in slices up to the next event the hardware schedules (a periodic interrupt, a sensor let
//! go, a timer's expiry) for the machines on [`Core`].
//!
//! [`step`] is the one place a run loop runs an instruction: each call site of the CPU's step is
//! a copy of the core, so a loop calls it once per CPU model.

pub(crate) use crate::cpu::m65::Bus;
use crate::cpu::m65::{Cpu, M6502, Model, R65c02, State, W65c02s};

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

/// A machine's hardware around its CPU: memory, I/O, and the events it schedules.
pub(crate) trait Hardware: Pins {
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

/// The CPU, of the machine's kind.
#[derive(Clone, Debug)]
enum Kind {
    Nmos(Cpu<M6502>),
    Rockwell(Cpu<R65c02>),
    Wdc(Cpu<W65c02s>),
}

macro_rules! with_cpu {
    ($kind:expr, $cpu:ident => $body:expr) => {
        match $kind {
            Kind::Nmos($cpu) => $body,
            Kind::Rockwell($cpu) => $body,
            Kind::Wdc($cpu) => $body,
        }
    };
}

/// The CPU and its hardware.
#[derive(Clone)]
pub(crate) struct Core<H: Hardware + Clone> {
    cpu: Kind,
    io: H,
}

impl<H: Hardware + Clone> Core<H> {
    /// The CPU reset, its hardware as given.
    pub(crate) fn new(chip: Chip, io: H) -> Core<H> {
        let cpu = match chip {
            Chip::Nmos => Kind::Nmos(Cpu::new()),
            Chip::Rockwell => Kind::Rockwell(Cpu::new()),
            Chip::Wdc => Kind::Wdc(Cpu::new()),
        };
        let mut core = Core { cpu, io };
        core.reset();
        core
    }

    /// Resets the CPU (its hardware as it is).
    pub(crate) fn reset(&mut self) {
        let io = &mut self.io;
        with_cpu!(&mut self.cpu, cpu => cpu.reset(io));
    }

    pub(crate) fn io(&self) -> &H {
        &self.io
    }

    pub(crate) fn io_mut(&mut self) -> &mut H {
        &mut self.io
    }

    /// The cycles run since the machine was switched on.
    pub(crate) fn cycles(&self) -> u64 {
        with_cpu!(&self.cpu, cpu => cpu.cycles())
    }

    /// Runs until cycle `end`; `false` if the CPU stopped for good.
    pub(crate) fn run_to(&mut self, end: u64) -> bool {
        let io = &mut self.io;
        with_cpu!(&mut self.cpu, cpu => run_cpu(cpu, io, end))
    }
}

/// Runs a CPU until cycle `end`, its hardware's events serviced on time.
fn run_cpu<H: Hardware, M: Model>(cpu: &mut Cpu<M>, io: &mut H, end: u64) -> bool {
    loop {
        let next = io.next_event().min(end);
        if H::RESCHEDULES {
            io.set_deadline(next);
        }
        while cpu.cycles() < if H::RESCHEDULES { io.deadline() } else { next } {
            if H::CLOCKED {
                io.set_now(cpu.cycles());
            }
            step(cpu, io);
            if cpu.state() != State::Running {
                if halted(cpu) {
                    return false;
                }
                // Waiting (WAI): nothing changes the lines before the next event.
                let deadline = if H::RESCHEDULES { io.deadline() } else { next };
                cpu.idle(deadline.saturating_sub(cpu.cycles()));
            }
        }
        io.advance(cpu.cycles());
        if cpu.cycles() >= end {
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
