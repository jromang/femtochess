//! The run loop of the 68000-family machines: the CPU stepped in slices of its own cycles
//! between the program's periodic interrupt (held until acknowledged, as MAME's
//! `irqN_line_hold`) and the looks at the LEDs, which happen at a pace that is not the
//! program's, so that LEDs the program lights one rank at a time are all seen. Time is kept in
//! integer cycles; seconds only at the edges.

use m68k::{Bus, Processor, Size};

use crate::bus68k::Bus68k;
use crate::follow::Halt;

/// What a machine's bus offers its run loop.
pub(crate) trait Board68k: Bus {
    /// The periodic interrupt is waiting to be acknowledged.
    fn irq(&self) -> bool;
    /// The periodic interrupt comes, at `level`.
    fn raise_irq(&mut self, level: u8);
    /// Wait cycles of the accesses since the last call.
    fn take_waits(&mut self) -> u32 {
        0
    }
    /// A look at the LEDs.
    fn sample(&mut self);
}

impl Board68k for Bus68k<'_> {
    fn irq(&self) -> bool {
        self.pins.ipl != 0
    }

    fn raise_irq(&mut self, level: u8) {
        self.pins.ipl = level;
    }

    fn take_waits(&mut self) -> u32 {
        std::mem::take(&mut self.pins.waits)
    }

    fn sample(&mut self) {
        Bus68k::sample(self);
    }
}

/// A 68k CPU of either of `rc-m68k`'s engines: the bus-cycle-exact 68000 alone (a machine
/// built on it does not carry the family engine's code), or the `Processor` of both.
pub(crate) trait Core<B: Bus> {
    fn set_ipl(&mut self, level: u8);
    /// Runs one instruction; the clocks it took.
    fn step(&mut self, bus: &mut B) -> u32;
    /// The CPU stopped for good.
    fn halted(&self) -> bool;
}

impl<B: Bus> Core<B> for m68k::m68000::Cpu {
    #[inline]
    fn set_ipl(&mut self, level: u8) {
        m68k::m68000::Cpu::set_ipl(self, level);
    }

    #[inline]
    fn step(&mut self, bus: &mut B) -> u32 {
        m68k::m68000::Cpu::step(self, bus)
    }

    fn halted(&self) -> bool {
        self.run_state() == m68k::m68000::RunState::Halted
    }
}

impl<B: Bus> Core<B> for Processor {
    #[inline]
    fn set_ipl(&mut self, level: u8) {
        Processor::set_ipl(self, level);
    }

    #[inline]
    fn step(&mut self, bus: &mut B) -> u32 {
        Processor::step(self, bus)
    }

    fn halted(&self) -> bool {
        match self {
            Processor::M68000(cpu) => cpu.run_state() == m68k::m68000::RunState::Halted,
            Processor::M68k(cpu) => cpu.halted,
        }
    }
}

/// Cycles between two looks at the LEDs: a prime, never in step with the program.
const SAMPLE: u32 = 4099;
/// The longest run of the CPU between two looks at `stop`, in its cycles.
const SLICE: u64 = 1 << 18;

/// A machine's clock: its cycles, and when its periodic interrupt comes.
#[derive(Clone, Debug)]
pub(crate) struct Timebase {
    clock: u64,
    cycles: u64,
    /// Instructions run since the machine was switched on.
    instructions: u64,
    /// The interrupt's level and frequency; when it next comes, and the period between two:
    /// whole cycles, and the rest over the frequency, carried in `carry`.
    level: u8,
    rate: u64,
    next_tick: u64,
    tick: u64,
    rest: u64,
    carry: u64,
    /// Cycles to the next look at the LEDs.
    to_sample: u32,
}

impl Timebase {
    /// A clock of `clock` Hz with an interrupt of `level` `rate` times a second.
    pub(crate) fn new(clock: u64, rate: u64, level: u8) -> Timebase {
        Timebase {
            clock,
            cycles: 0,
            instructions: 0,
            level,
            rate,
            next_tick: clock / rate,
            tick: clock / rate,
            rest: clock % rate,
            carry: 0,
            to_sample: SAMPLE,
        }
    }

    /// The machine's time since it was switched on.
    pub(crate) fn seconds(&self) -> f64 {
        self.cycles as f64 / self.clock as f64
    }

    /// The instructions run since the machine was switched on.
    pub(crate) fn instructions(&self) -> u64 {
        self.instructions
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub(crate) fn run<B: Board68k, C: Core<B>>(
        &mut self,
        cpu: &mut C,
        io: &mut B,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let end = self.cycles + (seconds * self.clock as f64) as u64;
        while self.cycles < end {
            // A slice: up to the next interrupt, look at the LEDs or the end.
            let slice = (end.min(self.next_tick) - self.cycles).min(SLICE) as u32;
            let slice = slice.min(self.to_sample);
            let mut done = 0u32;
            let mut steps = 0u32;
            if io.irq() {
                cpu.set_ipl(self.level);
                while done < slice {
                    done += cpu.step(io) + io.take_waits();
                    steps += 1;
                    if !io.irq() {
                        cpu.set_ipl(0);
                        break;
                    }
                }
            }
            while done < slice {
                done += cpu.step(io) + io.take_waits();
                steps += 1;
            }
            self.cycles += u64::from(done);
            self.instructions += u64::from(steps);
            if done >= self.to_sample {
                io.sample();
                self.to_sample = SAMPLE;
            } else {
                self.to_sample -= done;
            }
            if self.cycles >= self.next_tick {
                io.raise_irq(self.level);
                self.carry += self.rest;
                self.next_tick += self.tick;
                if self.carry >= self.rate {
                    self.carry -= self.rate;
                    self.next_tick += 1;
                }
                if cpu.halted() {
                    return Err(Halt::Crashed);
                }
                if stop() {
                    return Err(Halt::Stopped);
                }
            }
        }
        Ok(())
    }
}

/// The ranks a selection reaches (a low bit selects): `0xff` in each of their bytes.
pub(crate) fn ranks_of(mux: u8) -> u64 {
    let mut mask = 0;
    for rank in 0..8 {
        if mux & (1 << rank) == 0 {
            mask |= 0xff << (8 * rank);
        }
    }
    mask
}

/// LEDs seen at the looks: how often each one was lit.
#[derive(Clone, Debug)]
pub(crate) struct Leds {
    looks: u32,
    lit: [u16; 64],
}

impl Default for Leds {
    fn default() -> Self {
        Leds {
            looks: 0,
            lit: [0; 64],
        }
    }
}

impl Leds {
    /// A look: the LEDs lit now, as a bitboard.
    pub(crate) fn sample(&mut self, lit: u64) {
        self.looks += 1;
        let mut lit = lit;
        while lit != 0 {
            let square = lit.trailing_zeros() as usize & 63;
            self.lit[square] = self.lit[square].saturating_add(1);
            lit &= lit - 1;
        }
    }

    /// The LEDs lit at one look in fifty or more since the last call (a LED lit only while
    /// the program changes from one rank to the next is not).
    pub(crate) fn take(&mut self) -> shakmaty::Bitboard {
        let least = (self.looks / 50).max(1);
        let mut lit = 0u64;
        for (square, &count) in self.lit.iter().enumerate() {
            if u32::from(count) >= least {
                lit |= 1 << square;
            }
        }
        *self = Leds::default();
        shakmaty::Bitboard(lit)
    }
}

/// Reads `size` big-endian bytes at `i` of `mem`, if they are all there.
#[inline]
pub(crate) fn load(mem: &[u8], i: usize, size: Size) -> Option<u32> {
    match size {
        Size::Byte => mem.get(i).map(|&b| u32::from(b)),
        Size::Word => match *mem.get(i..i.wrapping_add(2))? {
            [a, b] => Some(u32::from(u16::from_be_bytes([a, b]))),
            _ => None,
        },
        Size::Long => match *mem.get(i..i.wrapping_add(4))? {
            [a, b, c, d] => Some(u32::from_be_bytes([a, b, c, d])),
            _ => None,
        },
    }
}

/// Writes `size` big-endian bytes at `i` of `mem`, if they are all there.
#[inline]
pub(crate) fn store(mem: &mut [u8], i: usize, size: Size, value: u32) -> bool {
    match size {
        Size::Byte => match mem.get_mut(i) {
            Some(b) => {
                *b = value as u8;
                true
            }
            None => false,
        },
        Size::Word => match mem.get_mut(i..i.wrapping_add(2)) {
            Some(b) => {
                b.copy_from_slice(&(value as u16).to_be_bytes());
                true
            }
            None => false,
        },
        Size::Long => match mem.get_mut(i..i.wrapping_add(4)) {
            Some(b) => {
                b.copy_from_slice(&value.to_be_bytes());
                true
            }
            None => false,
        },
    }
}
