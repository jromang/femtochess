//! The run loop of the Z80 and 8080 machines: the CPU stepped in slices of its own clock cycles
//! up to the next deadline (an edge of the machine's periodic signal, a pressed square let go,
//! a look at its LEDs, the end of the run), where the board is serviced. Nothing is polled per
//! instruction. Time is kept in integer cycles; seconds only at the edges.
//!
//! Every machine drives its CPU through the same bus, [`Bus80`]: its memory map as data
//! ([`Memories`]), its own code ([`Io80`]) behind a call. Each core and the run loop are built
//! once.
//!
//! The LEDs and displays are looked at every few thousand cycles, a prime number of them, never
//! in step with the program's multiplexing: a [`Sampler`] counts how often each lamp of a
//! matrix was lit, and a lamp lit at enough looks is lit ([`Lit`]).

use std::sync::Arc;

use crate::bus8::{Bus80, Io80, Map, Pins80};
use crate::cpu::{i8080, z80};
use crate::follow::Halt;

/// A CPU of the 8080 family as the run loop drives it.
pub(crate) trait Cpu80: Clone {
    /// Runs one instruction (or takes an interrupt); the clock cycles it took.
    fn step(&mut self, bus: &mut Bus80<'_>) -> u32;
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

impl Cpu80 for z80::Cpu {
    #[inline(always)]
    fn step(&mut self, bus: &mut Bus80<'_>) -> u32 {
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

impl Cpu80 for i8080::Cpu {
    #[inline(always)]
    fn step(&mut self, bus: &mut Bus80<'_>) -> u32 {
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

/// A machine's memories, kept with it: what serves each page, its ROM image (the map and the ROM
/// shared by the machine's snapshots), its RAM (all its chips in one array, battery-backed ones
/// included), and the pins its bus shares with the run loop.
#[derive(Clone)]
pub(crate) struct Memories {
    map: Arc<Map>,
    rom: Arc<[u8]>,
    pub(crate) ram: Box<[u8]>,
    pins: Pins80,
}

impl Memories {
    pub(crate) fn new(map: Map, rom: Arc<[u8]>, ram: Vec<u8>) -> Memories {
        Memories {
            map: Arc::new(map),
            rom,
            ram: ram.into_boxed_slice(),
            pins: Pins80::default(),
        }
    }

    /// The bus to the memories and `io`, for the time of a run.
    pub(crate) fn bus<'a>(&'a mut self, io: &'a mut dyn Io80) -> Bus80<'a> {
        Bus80::new(&self.map, &self.rom, &mut self.ram, &mut self.pins, io)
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
    /// A device of the board ([`Io80::signal`]).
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
    pub(crate) fn run<C: Cpu80>(
        &mut self,
        cpu: &mut C,
        bus: &mut Bus80<'_>,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let end = self.now + self.cycles_in(seconds);
        self.run_until(cpu, bus, end, stop)
    }

    /// Runs the machine until its cycle count reaches `end`: the one run loop of all the
    /// machines (one for each CPU).
    #[inline(never)]
    pub(crate) fn run_until<C: Cpu80>(
        &mut self,
        cpu: &mut C,
        bus: &mut Bus80<'_>,
        end: u64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        while self.now < end {
            let signal = self.signal.map_or(u64::MAX, |s| s.deadline());
            let deadline = end.min(signal).min(bus.io.next_event().max(self.now + 1));
            let budget = (deadline - self.now).min(u64::from(self.to_sample)) as u32;
            // The board is told the cycle count of each instruction.
            bus.pins.start = self.now;
            bus.pins.elapsed = 0;
            let mut done = 0u32;
            if cpu.halted() {
                // A step takes an interrupt waiting; else nothing runs until one comes, and
                // the time goes by at once.
                done = cpu.step(bus);
                if cpu.halted() && done < budget {
                    cpu.idle(budget - done);
                    done = budget;
                }
            }
            while done < budget {
                bus.pins.elapsed = done;
                done += cpu.step(bus);
            }
            self.now += u64::from(done);
            if done >= self.to_sample {
                bus.io.sample();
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
                    Line::Board => bus.io.signal(high),
                }
            }
            if self.now >= bus.io.next_event() {
                bus.io.service(self.now);
            }
            match bus.io.take_int() {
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
pub(crate) struct Lit {
    rows: [u32; 16],
}

impl Lit {
    /// The columns lit in `row` (bit n for column n).
    pub(crate) fn row(&self, row: usize) -> u32 {
        self.rows[row & 15]
    }
}
