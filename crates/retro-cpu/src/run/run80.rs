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
//! in step with the program's multiplexing: a
//! [`LedSampler`](femtochess_retro_devices::led_sampler::LedSampler) counts how often each was lit.

use std::sync::Arc;

use crate::Halt;
use crate::bus8::{Bus80, Io80, Map, Pins80};
use crate::{Cpu, i8080, z80};
use femtochess_retro_devices::periodic::{Periodic, Pulse};

/// A CPU of the 8080 family as the run loop drives it.
pub trait Cpu80: Clone + for<'a> Cpu<Bus80<'a>> {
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
    /// [`Timebase::run_until`], compiled here for all the machines: a generic function is compiled
    /// in the crate that calls it.
    fn run_until(
        &mut self,
        time: &mut Timebase,
        bus: &mut Bus80<'_>,
        end: u64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt>;
}

impl Cpu80 for z80::Cpu {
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

    #[inline(never)]
    fn run_until(
        &mut self,
        time: &mut Timebase,
        bus: &mut Bus80<'_>,
        end: u64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        time.step_until(self, bus, end, stop)
    }
}

impl Cpu80 for i8080::Cpu {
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

    #[inline(never)]
    fn run_until(
        &mut self,
        time: &mut Timebase,
        bus: &mut Bus80<'_>,
        end: u64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        time.step_until(self, bus, end, stop)
    }
}

/// A machine's memories, kept with it: what serves each page, its ROM image (the map and the ROM
/// shared by the machine's snapshots), its RAM (all its chips in one array, battery-backed ones
/// included), and the pins its bus shares with the run loop.
#[derive(Clone)]
pub struct Memories {
    map: Arc<Map>,
    rom: Arc<[u8]>,
    pub ram: Box<[u8]>,
    pins: Pins80,
}

debug_of! { [impl std::fmt::Debug for Memories] "Memories", pins }

impl Memories {
    pub fn new(map: Map, rom: Arc<[u8]>, ram: Vec<u8>) -> Memories {
        Memories {
            map: Arc::new(map),
            rom,
            ram: ram.into_boxed_slice(),
            pins: Pins80::default(),
        }
    }

    /// The bus to the memories and `io`, for the time of a run.
    pub fn bus<'a>(&'a mut self, io: &'a mut dyn Io80) -> Bus80<'a> {
        Bus80::new(&self.map, &self.rom, &mut self.ram, &mut self.pins, io)
    }
}

/// Runs a Z80 for `budget` cycles, or to the instruction at which the I/O holds it
/// ([`Pins80::stall`], lowered here): the cycles it ran.
pub fn run_to_stall(cpu: &mut z80::Cpu, bus: &mut Bus80<'_>, budget: u32) -> u32 {
    let mut done = 0u32;
    while done < budget {
        done += cpu.step(bus);
        if bus.pins.stall {
            bus.pins.stall = false;
            break;
        }
    }
    done
}

/// What the machine's periodic signal (a 555 timer, a clock) drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// The INT line, high while the signal is.
    Irq,
    /// The INT line, asserted at each rising edge until the CPU acknowledges it.
    HoldIrq,
    /// The NMI line, high while the signal is: its rising edge interrupts.
    Nmi,
    /// A device of the board ([`Io80::signal`]).
    Board,
}

/// The periodic signal and what it drives.
#[derive(Clone, Copy, Debug)]
pub struct Signal {
    line: Line,
    pulse: Pulse,
}

impl Signal {
    /// A signal of `hz` on `line`, from a `clock` Hz CPU clock, high `width` cycles each time.
    pub fn new(line: Line, clock: u32, hz: u32, width: u32) -> Signal {
        let width = width.clamp(1, (clock / hz.max(1)).max(2) - 1);
        Signal {
            line,
            pulse: Pulse::new(Periodic::from_first(u64::from(clock), hz), u64::from(width)),
        }
    }
}

/// Cycles between two looks at the LEDs: a prime, never in step with the program.
pub const SAMPLE: u32 = 4099;
/// Cycles between two looks at the stop flag.
const STOP_EVERY: u64 = 1 << 17;

/// A machine's clock: its cycles, its periodic signal, the next look at its LEDs.
#[derive(Clone, Debug)]
pub struct Timebase {
    clock: u32,
    now: u64,
    signal: Option<Signal>,
    to_sample: u32,
    next_stop: u64,
}

impl Timebase {
    /// A clock of `clock` Hz, with the periodic signal `signal` if the machine has one.
    pub fn new(clock: u32, signal: Option<Signal>) -> Timebase {
        Timebase {
            clock,
            now: 0,
            signal,
            to_sample: SAMPLE,
            next_stop: STOP_EVERY,
        }
    }

    /// Clock cycles since the machine was switched on.
    pub fn cycles(&self) -> u64 {
        self.now
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.now as f64 / f64::from(self.clock)
    }

    /// `seconds` of the machine's time, in cycles.
    pub fn cycles_in(&self, seconds: f64) -> u64 {
        (seconds.max(0.0) * f64::from(self.clock)) as u64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run<C: Cpu80>(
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
    #[inline]
    pub fn run_until<C: Cpu80>(
        &mut self,
        cpu: &mut C,
        bus: &mut Bus80<'_>,
        end: u64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        cpu.run_until(self, bus, end, stop)
    }

    fn step_until<C: Cpu80>(
        &mut self,
        cpu: &mut C,
        bus: &mut Bus80<'_>,
        end: u64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        while self.now < end {
            let signal = self.signal.map_or(u64::MAX, |s| s.pulse.at());
            let deadline = end.min(signal).min(bus.io.next_event().max(self.now + 1));
            let budget = (deadline - self.now).min(u64::from(self.to_sample)) as u32;
            // The board is told the cycle count of each instruction.
            bus.pins.start = self.now;
            bus.pins.elapsed = 0;
            let mut done = 0u32;
            if cpu.halted() {
                // A step takes an interrupt waiting; else nothing runs until one comes, and
                // the time goes by at once.
                done = cpu.step(bus)?;
                if cpu.halted() && done < budget {
                    cpu.idle(budget - done);
                    done = budget;
                }
            }
            while done < budget {
                bus.pins.elapsed = done;
                done += cpu.step(bus)?;
            }
            self.now += u64::from(done);
            if done >= self.to_sample {
                bus.io.sample();
                self.to_sample = SAMPLE;
            } else {
                self.to_sample -= done;
            }
            if let Some(signal) = &mut self.signal
                && let Some(high) = signal.pulse.update(self.now)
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
