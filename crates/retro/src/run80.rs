//! The run loop of the Z80 and 8080 machines: the CPU stepped in slices of its own clock cycles
//! up to the next deadline (an edge of the machine's periodic signal, a pressed square let go,
//! a look at its LEDs, the end of the run), where the board is serviced. Nothing is polled per
//! instruction. Time is kept in integer cycles; seconds only at the edges.
//!
//! The LEDs and displays are looked at every few thousand cycles, a prime number of them, never
//! in step with the program's multiplexing: a [`Sampler`] counts how often each lamp of a
//! matrix was lit, and a lamp lit at enough looks is lit ([`Lit`]).

use crate::cpu::{i8080, z80};
use crate::follow::Halt;

/// A CPU of the 8080 family as the run loop drives it.
pub(crate) trait Cpu80<B>: Clone {
    /// Runs one instruction (or takes an interrupt); the clock cycles it took.
    fn step(&mut self, bus: &mut B) -> u32;
    /// The CPU idles in HALT until an interrupt.
    fn halted(&self) -> bool;
    /// Lets `cycles` go by while halted (the cycles HALT would have run).
    fn idle(&mut self, cycles: u32);
    /// The INT line's level.
    fn set_irq(&mut self, asserted: bool);
    /// INT asserted until the CPU acknowledges it (MAME's `HOLD_LINE`).
    fn hold_irq(&mut self);
    /// The NMI line's level (its rising edge interrupts).
    fn set_nmi(&mut self, asserted: bool);
}

impl<B: z80::Bus> Cpu80<B> for z80::Cpu {
    #[inline(always)]
    fn step(&mut self, bus: &mut B) -> u32 {
        z80::Cpu::step(self, bus)
    }

    #[inline]
    fn halted(&self) -> bool {
        z80::Cpu::halted(self)
    }

    /// A halted Z80 runs an M1 cycle every 4 clock cycles: R counts them.
    fn idle(&mut self, cycles: u32) {
        let r = self.r();
        let counted = (cycles / 4) as u8;
        self.set_r((r & 0x80) | (r.wrapping_add(counted) & 0x7f));
    }

    #[inline]
    fn set_irq(&mut self, asserted: bool) {
        z80::Cpu::set_irq(self, asserted);
    }

    #[inline]
    fn hold_irq(&mut self) {
        z80::Cpu::hold_irq(self);
    }

    #[inline]
    fn set_nmi(&mut self, asserted: bool) {
        z80::Cpu::set_nmi(self, asserted);
    }
}

impl<B: i8080::Bus> Cpu80<B> for i8080::Cpu {
    #[inline(always)]
    fn step(&mut self, bus: &mut B) -> u32 {
        i8080::Cpu::step(self, bus)
    }

    #[inline]
    fn halted(&self) -> bool {
        i8080::Cpu::halted(self)
    }

    fn idle(&mut self, _cycles: u32) {}

    #[inline]
    fn set_irq(&mut self, asserted: bool) {
        i8080::Cpu::set_irq(self, asserted);
    }

    #[inline]
    fn hold_irq(&mut self) {
        i8080::Cpu::hold_irq(self);
    }

    /// The 8080 has no NMI.
    fn set_nmi(&mut self, _asserted: bool) {}
}

/// The board around the CPU, as the run loop drives it.
pub(crate) trait Board80 {
    /// The board's devices keep time to the instruction (a monostable the program polls):
    /// [`Board80::set_now`] is told the cycle count before each instruction, else before each
    /// slice.
    const CLOCKED: bool = false;
    /// The cycle count the next slice (or instruction) starts at, for the devices that keep
    /// time.
    #[inline]
    fn set_now(&mut self, _now: u64) {}
    /// A look at the LEDs and displays.
    fn sample(&mut self);
    /// When the board next changes by itself (a pressed square let go); `u64::MAX` if never.
    #[inline]
    fn next_event(&self) -> u64 {
        u64::MAX
    }
    /// The change due at `now`.
    fn service(&mut self, _now: u64) {}
    /// An edge of the periodic signal, for a board it drives ([`Line::Board`]).
    fn signal(&mut self, _high: bool) {}
    /// A request of the board's devices for an interrupt (a Z80 PIO's), looked at the end of
    /// each slice: `Some(true)` asserts INT until the CPU acknowledges it (the device then drops
    /// it), `Some(false)` withdraws it.
    fn take_int(&mut self) -> Option<bool> {
        None
    }
}

/// What the machine's periodic signal (a 555 timer, a clock) drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Line {
    /// The INT line, high while the signal is.
    Irq,
    /// The INT line, asserted at each rising edge until the CPU acknowledges it.
    HoldIrq,
    /// The NMI line, high while the signal is: its rising edge interrupts.
    Nmi,
    /// A device of the board ([`Board80::signal`]).
    Board,
}

/// The periodic signal: a rising edge `hz` times a second, high for `width` cycles; the
/// fraction of a cycle carried from one period to the next.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Signal {
    line: Line,
    whole: u32,
    rest: u32,
    hz: u32,
    carried: u32,
    width: u32,
    rise: u64,
    fall: u64,
    high: bool,
}

impl Signal {
    /// A signal of `hz` on `line`, from a `clock` Hz CPU clock, high `width` cycles each time.
    pub(crate) fn new(line: Line, clock: u32, hz: u32, width: u32) -> Signal {
        let hz = hz.max(1);
        let whole = clock / hz;
        Signal {
            line,
            whole,
            rest: clock % hz,
            hz,
            carried: 0,
            width: width.clamp(1, whole.max(2) - 1),
            rise: u64::from(whole),
            fall: u64::MAX,
            high: false,
        }
    }

    /// When the signal next changes.
    #[inline]
    fn deadline(&self) -> u64 {
        if self.high { self.fall } else { self.rise }
    }

    /// The edge due at `now`, if any: `Some(level)`.
    #[inline]
    fn update(&mut self, now: u64) -> Option<bool> {
        if self.high {
            if now < self.fall {
                return None;
            }
            self.high = false;
            return Some(false);
        }
        if now < self.rise {
            return None;
        }
        self.high = true;
        // High at least an instruction, however late the one before ended.
        self.fall = (self.rise + u64::from(self.width)).max(now + 1);
        self.rise += u64::from(self.whole);
        self.carried += self.rest;
        if self.carried >= self.hz {
            self.carried -= self.hz;
            self.rise += 1;
        }
        Some(true)
    }
}

/// Cycles between two looks at the LEDs: a prime, never in step with the program.
pub(crate) const SAMPLE: u32 = 4099;
/// Cycles between two looks at the stop flag.
const STOP_EVERY: u64 = 1 << 17;

/// A machine's clock: its cycles, its periodic signal, the next look at its LEDs.
#[derive(Clone, Debug)]
pub(crate) struct Timebase {
    clock: u32,
    now: u64,
    signal: Option<Signal>,
    to_sample: u32,
    next_stop: u64,
}

impl Timebase {
    /// A clock of `clock` Hz, with the periodic signal `signal` if the machine has one.
    pub(crate) fn new(clock: u32, signal: Option<Signal>) -> Timebase {
        Timebase {
            clock,
            now: 0,
            signal,
            to_sample: SAMPLE,
            next_stop: STOP_EVERY,
        }
    }

    /// Clock cycles since the machine was switched on.
    pub(crate) fn cycles(&self) -> u64 {
        self.now
    }

    /// The machine's time since it was switched on.
    pub(crate) fn seconds(&self) -> f64 {
        self.now as f64 / f64::from(self.clock)
    }

    /// `seconds` of the machine's time, in cycles.
    pub(crate) fn cycles_in(&self, seconds: f64) -> u64 {
        (seconds.max(0.0) * f64::from(self.clock)) as u64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub(crate) fn run<B: Board80, C: Cpu80<B>>(
        &mut self,
        cpu: &mut C,
        board: &mut B,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let end = self.now + self.cycles_in(seconds);
        self.run_until(cpu, board, end, stop)
    }

    /// Runs the machine until its cycle count reaches `end`.
    pub(crate) fn run_until<B: Board80, C: Cpu80<B>>(
        &mut self,
        cpu: &mut C,
        board: &mut B,
        end: u64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        while self.now < end {
            let signal = self.signal.map_or(u64::MAX, |s| s.deadline());
            let deadline = end.min(signal).min(board.next_event().max(self.now + 1));
            let budget = (deadline - self.now).min(u64::from(self.to_sample)) as u32;
            board.set_now(self.now);
            let mut done = 0u32;
            if cpu.halted() {
                // A step takes an interrupt waiting; else nothing runs until one comes, and
                // the time goes by at once.
                done = cpu.step(board);
                if cpu.halted() && done < budget {
                    cpu.idle(budget - done);
                    done = budget;
                }
            }
            while done < budget {
                if B::CLOCKED {
                    board.set_now(self.now + u64::from(done));
                }
                done += cpu.step(board);
            }
            self.now += u64::from(done);
            if done >= self.to_sample {
                board.sample();
                self.to_sample = SAMPLE;
            } else {
                self.to_sample -= done;
            }
            if let Some(signal) = &mut self.signal
                && let Some(high) = signal.update(self.now)
            {
                match signal.line {
                    Line::Irq => cpu.set_irq(high),
                    Line::HoldIrq => {
                        if high {
                            cpu.hold_irq();
                        }
                    }
                    Line::Nmi => cpu.set_nmi(high),
                    Line::Board => board.signal(high),
                }
            }
            if self.now >= board.next_event() {
                board.service(self.now);
            }
            match board.take_int() {
                Some(true) => cpu.hold_irq(),
                Some(false) => cpu.set_irq(false),
                None => {}
            }
            if self.now >= self.next_stop {
                self.next_stop = self.now + STOP_EVERY;
                if stop() {
                    return Err(Halt::Stopped);
                }
            }
        }
        Ok(())
    }
}

/// A matrix of lamps (LEDs, or a display's segments), up to 16 rows of 32 columns, looked at
/// now and then: how often each one was lit.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sampler {
    looks: u32,
    counts: [[u16; 32]; 16],
}

impl Sampler {
    /// A look: `rows` (bit n for row n) driven with `columns` (bit n for column n).
    #[inline]
    pub(crate) fn sample(&mut self, rows: u16, columns: u32) {
        self.looks = self.looks.saturating_add(1);
        if columns == 0 {
            return;
        }
        let mut rows = rows;
        while rows != 0 {
            let row = rows.trailing_zeros() as usize & 15;
            rows &= rows - 1;
            let mut lit = columns;
            while lit != 0 {
                let column = lit.trailing_zeros() as usize & 31;
                lit &= lit - 1;
                self.counts[row][column] = self.counts[row][column].saturating_add(1);
            }
        }
    }

    /// The lamps lit at one look in `share` or more since the last call, and at one look in
    /// `dim` of the most lit one's at least (a segment lit only while the program goes from one
    /// digit to the next is not); the counts started again.
    pub(crate) fn take(&mut self, share: u32, dim: u32) -> Lit {
        let most = self.counts.iter().flatten().copied().max().unwrap_or(0);
        let least = (self.looks / share.max(1))
            .max(1)
            .max(u32::from(most).div_ceil(dim.max(1)));
        let mut rows = [0u32; 16];
        for (row, counts) in rows.iter_mut().zip(&self.counts) {
            for (column, &count) in counts.iter().enumerate() {
                if u32::from(count) >= least {
                    *row |= 1 << column;
                }
            }
        }
        *self = Sampler::default();
        Lit { rows }
    }
}

/// The lamps of a matrix lit over a look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lit {
    rows: [u32; 16],
}

impl Lit {
    /// The columns lit in `row` (bit n for column n).
    pub fn row(&self, row: usize) -> u32 {
        self.rows[row & 15]
    }
}
