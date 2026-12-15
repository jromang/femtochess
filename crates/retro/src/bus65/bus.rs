//! The bus itself, its loop and its CPU: this file needs only `core` and the 6502 core, so the
//! RISC-V bench builds it as it is.

use crate::cpu::m65::{Bus, Cpu, G65sc02, M6502, Model, R65c02, State, W65c02s};

/// The IRQ line in [`Pins::lines`].
const IRQ: u8 = 1;
/// The NMI line.
const NMI: u8 = 2;

/// The most cycles the loop counts in 32 bits at a time: a slice longer is run in several.
const SPAN: u64 = 1 << 30;

/// What a machine's run loop, its I/O and the bus share on every step.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Pins {
    /// The interrupt lines the machine drives ([`IRQ`], [`NMI`]), as the CPU is to see them
    /// before the next instruction.
    lines: u8,
    /// The IRQ is a request held until the CPU takes it (MAME's `HOLD_LINE`): raised, it is
    /// handed over once, then dropped.
    pub(crate) hold_irq: bool,
    /// The NMI is a pulse: raised, it falls after the instruction that saw it.
    pub(crate) nmi_pulse: bool,
    /// A CPU that waits (WAI) lets the time go by to the end of the slice, rather than a cycle
    /// at a time.
    pub(crate) idle_on_wait: bool,
    /// The end of the slice: the loop stops at the first instruction that starts at or after
    /// it. The I/O brings it forward with [`Pins::set_deadline`] (a timer set).
    pub(crate) deadline: u64,
    /// The cycle count the loop counts from, the cycles from there to the instruction running,
    /// and to the slice's end (at most [`SPAN`]).
    start: u64,
    elapsed: u32,
    budget: u32,
    /// The clock divider: cycles a slow cycle (A13 or A14 high) lasts more, 0 for none; and
    /// the instruction's accesses ([`Map::counted`]), and those slow.
    pub(crate) extra: u32,
    accesses: u32,
    slow: u32,
    /// The instructions run.
    pub(crate) instructions: u64,
}

impl Pins {
    /// The IRQ line's level (or a request not yet handed over).
    #[inline]
    pub(crate) fn irq(&self) -> bool {
        self.lines & IRQ != 0
    }

    #[inline]
    pub(crate) fn set_irq(&mut self, on: bool) {
        self.lines = (self.lines & !IRQ) | if on { IRQ } else { 0 };
    }

    /// The NMI line's level.
    #[inline]
    pub(crate) fn nmi(&self) -> bool {
        self.lines & NMI != 0
    }

    #[inline]
    pub(crate) fn set_nmi(&mut self, on: bool) {
        self.lines = (self.lines & !NMI) | if on { NMI } else { 0 };
    }

    /// The CPU's cycle count at the instruction running (during a run).
    #[inline]
    pub(crate) fn now(&self) -> u64 {
        self.start + u64::from(self.elapsed)
    }

    /// Ends the slice at `at` (the I/O bringing it forward, during a run).
    #[inline]
    pub(crate) fn set_deadline(&mut self, at: u64) {
        self.deadline = at;
        self.budget = at.saturating_sub(self.start).min(SPAN) as u32;
    }

    /// Counts an access for the clock divider.
    #[inline]
    fn count(&mut self, address: u16) {
        self.accesses += 1;
        self.slow += u32::from(address & 0x6000 != 0);
    }
}

// A page's entry in the table: a ROM page is its offset in the ROM; a RAM page its offset with
// RAM set; a page out of line has OUT set, what it is in KIND, and its offset. So a read looks for
// the offset in the ROM, then in the RAM without RAM; a write in the RAM.
const RAM: u32 = 1 << 30;
const OUT: u32 = 1 << 31;
const COUNTED: u32 = 1 << 28;
const KIND: u32 = 0x0f00_0000;
const IO: u32 = 0;
const ROM_OUT: u32 = 0x0100_0000;
const RAM_OUT: u32 = 0x0200_0000;
const ROM2: u32 = 0x0300_0000;
const RAM2: u32 = 0x0400_0000;
/// The pages out of line, by what they are.
const OUT_ROM: u32 = OUT | ROM_OUT;
const OUT_RAM: u32 = OUT | RAM_OUT;
const OUT_ROM2: u32 = OUT | ROM2;
const OUT_RAM2: u32 = OUT | RAM2;
/// The page's offset in its memory.
const OFFSET: u32 = 0x00ff_ffff;

/// The page table: what each page of 256 bytes is.
#[derive(Clone, Debug)]
pub(crate) struct Map([u32; 256]);

impl Map {
    /// Every page to the I/O.
    pub(crate) fn new() -> Map {
        Map([OUT | IO; 256])
    }

    /// Sets the pages from address `first` to address `last`: `kind`, at the offsets `offset`
    /// gives for their first address. A counted page stays counted.
    fn set(&mut self, first: u16, last: u16, kind: u32, offset: impl Fn(u16) -> usize) {
        for page in first >> 8..=last >> 8 {
            let at = offset(page << 8) as u32;
            debug_assert!(at & 0xff == 0 && at <= OFFSET, "a page's offset");
            let entry = &mut self.0[usize::from(page)];
            *entry = if *entry & COUNTED != 0 {
                let kind = match kind {
                    0 => ROM_OUT,
                    RAM => RAM_OUT,
                    _ => kind & KIND,
                };
                OUT | COUNTED | kind | at
            } else {
                kind | at
            };
        }
    }

    /// The pages from `first` to `last` (addresses) read from the ROM, at the offsets `offset`
    /// gives for their first address.
    pub(crate) fn rom(&mut self, first: u16, last: u16, offset: impl Fn(u16) -> usize) {
        self.set(first, last, 0, offset);
    }

    /// The pages read and written in the RAM.
    pub(crate) fn ram(&mut self, first: u16, last: u16, offset: impl Fn(u16) -> usize) {
        self.set(first, last, RAM, offset);
    }

    /// The pages read from the second ROM (out of line).
    pub(crate) fn rom2(&mut self, first: u16, last: u16, offset: impl Fn(u16) -> usize) {
        self.set(first, last, OUT | ROM2, offset);
    }

    /// The pages read and written in the second RAM (out of line).
    pub(crate) fn ram2(&mut self, first: u16, last: u16, offset: impl Fn(u16) -> usize) {
        self.set(first, last, OUT | RAM2, offset);
    }

    /// The pages to the I/O.
    pub(crate) fn io(&mut self, first: u16, last: u16) {
        self.set(first, last, OUT | IO, |_| 0);
    }

    /// Every access counted for the clock divider: every page out of line.
    pub(crate) fn counted(&mut self) {
        for entry in &mut self.0 {
            let kind = if *entry & OUT != 0 {
                *entry & KIND
            } else if *entry & RAM != 0 {
                RAM_OUT
            } else {
                ROM_OUT
            };
            *entry = OUT | COUNTED | kind | (*entry & OFFSET);
        }
    }
}

/// The memories as the bus and the I/O see them, for the time of a run.
pub(crate) struct Mem<'a> {
    pub(crate) map: &'a mut Map,
    pub(crate) rom: &'a [u8],
    pub(crate) ram: &'a mut [u8],
    pub(crate) rom2: &'a [u8],
    pub(crate) ram2: &'a mut [u8],
    pub(crate) pins: &'a mut Pins,
}

/// A machine's I/O: the accesses its page table does not send to a memory.
pub(crate) trait Io65 {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8;
    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8);
}

/// The bus a 6502 machine's CPU drives, for the time of a run: its memories and its I/O.
pub(crate) struct Bus65<'a> {
    pub(crate) mem: Mem<'a>,
    io: &'a mut dyn Io65,
}

impl<'a> Bus65<'a> {
    pub(crate) fn new(mem: Mem<'a>, io: &'a mut dyn Io65) -> Self {
        Bus65 { mem, io }
    }

    /// The entry of the page of `address`, and the index its offset gives.
    #[inline(always)]
    fn page(&self, address: u16) -> (u32, usize) {
        let entry = self.mem.map.0[usize::from(address >> 8)];
        (entry, (entry | u32::from(address & 0xff)) as usize)
    }

    /// A read of a page out of line: counted, then from its memory, else from the I/O.
    #[cold]
    #[inline(never)]
    fn read_more(&mut self, address: u16, entry: u32) -> u8 {
        if entry & COUNTED != 0 {
            self.mem.pins.count(address);
        }
        let i = ((entry & OFFSET) | u32::from(address & 0xff)) as usize;
        let memory: &[u8] = match entry & (OUT | KIND) {
            OUT_ROM => self.mem.rom,
            OUT_RAM => self.mem.ram,
            OUT_ROM2 => self.mem.rom2,
            OUT_RAM2 => self.mem.ram2,
            _ => &[],
        };
        match memory.get(i) {
            Some(&value) => value,
            None => self.io.read(&mut self.mem, address),
        }
    }

    /// A write of a page out of line: counted, then to its RAM, else to the I/O.
    #[cold]
    #[inline(never)]
    fn write_more(&mut self, address: u16, value: u8, entry: u32) {
        if entry & COUNTED != 0 {
            self.mem.pins.count(address);
        }
        let i = ((entry & OFFSET) | u32::from(address & 0xff)) as usize;
        let memory: &mut [u8] = match entry & (OUT | KIND) {
            OUT_RAM => self.mem.ram,
            OUT_RAM2 => self.mem.ram2,
            _ => &mut [],
        };
        match memory.get_mut(i) {
            Some(byte) => *byte = value,
            None => self.io.write(&mut self.mem, address, value),
        }
    }
}

impl Bus for Bus65<'_> {
    /// A data read: the RAM looked at first.
    #[inline(always)]
    fn read(&mut self, address: u16) -> u8 {
        let (entry, i) = self.page(address);
        if let Some(&value) = self.mem.ram.get(i ^ RAM as usize) {
            return value;
        }
        if let Some(&value) = self.mem.rom.get(i) {
            return value;
        }
        self.read_more(address, entry)
    }

    /// An opcode: the ROM looked at first.
    #[inline(always)]
    fn fetch(&mut self, address: u16) -> u8 {
        let (entry, i) = self.page(address);
        if let Some(&value) = self.mem.rom.get(i) {
            return value;
        }
        if let Some(&value) = self.mem.ram.get(i ^ RAM as usize) {
            return value;
        }
        self.read_more(address, entry)
    }

    /// An operand: the ROM looked at first.
    #[inline(always)]
    fn fetch_arg(&mut self, address: u16) -> u8 {
        self.fetch(address)
    }

    #[inline(always)]
    fn write(&mut self, address: u16, value: u8) {
        let (entry, i) = self.page(address);
        if let Some(byte) = self.mem.ram.get_mut(i ^ RAM as usize) {
            *byte = value;
            return;
        }
        self.write_more(address, value, entry);
    }
}

/// Runs `cpu` on `bus` until the slice's end ([`Pins::deadline`]), the lines handed to the CPU
/// before each instruction, the time kept; `false` if the CPU stopped for good (STP, an NMOS
/// KIL). The one place a CPU runs: built once per CPU model.
#[inline(never)]
pub(crate) fn run<M: Model>(cpu: &mut Cpu<M>, bus: &mut Bus65<'_>) -> bool {
    // The lines as last handed over; anything else to start with, so they are.
    let mut handed = !bus.mem.pins.lines;
    let extra = bus.mem.pins.extra;
    let mut count = 0u32;
    let running = 'slice: loop {
        // The slice counted in 32 bits from here (a longer one in several).
        let start = cpu.cycles();
        let pins = &mut *bus.mem.pins;
        if start >= pins.deadline {
            break true;
        }
        pins.start = start;
        pins.elapsed = 0;
        pins.budget = (pins.deadline - start).min(SPAN) as u32;
        let base = start as u32;
        loop {
            let elapsed = (cpu.cycles() as u32).wrapping_sub(base);
            let pins = &mut *bus.mem.pins;
            if elapsed >= pins.budget {
                continue 'slice;
            }
            pins.elapsed = elapsed;
            let lines = pins.lines;
            if lines != handed {
                handed = hand_over(cpu, pins, lines);
            }
            let slow_pc = cpu.pc & 0x6000 != 0;
            let spent = cpu.step(bus);
            count = count.wrapping_add(1);
            if extra != 0 {
                // The divider: each cycle with A13 or A14 high lasts `extra` more: the accesses
                // counted, and the instruction's other cycles if it runs from there.
                let pins = &mut *bus.mem.pins;
                let internal = spent.saturating_sub(pins.accesses);
                let slow = pins.slow + if slow_pc { internal } else { 0 };
                pins.accesses = 0;
                pins.slow = 0;
                cpu.idle(u64::from(slow * extra));
            }
            if cpu.state() != State::Running {
                if matches!(cpu.state(), State::Stopped | State::Jammed) {
                    break 'slice false;
                }
                if bus.mem.pins.idle_on_wait {
                    // Waiting (WAI): nothing changes the lines before the slice's end.
                    let deadline = bus.mem.pins.deadline;
                    cpu.idle(deadline.saturating_sub(cpu.cycles()));
                    continue 'slice;
                }
            }
        }
    };
    bus.mem.pins.instructions += u64::from(count);
    running
}

/// Hands the lines over to the CPU: the IRQ's level, or its request (then dropped); the NMI's
/// level (a pulse then falls). The lines as handed over.
#[inline(never)]
fn hand_over<M: Model>(cpu: &mut Cpu<M>, pins: &mut Pins, lines: u8) -> u8 {
    if pins.hold_irq {
        if lines & IRQ != 0 {
            cpu.hold_irq();
            pins.lines &= !IRQ;
        }
    } else {
        cpu.set_irq(lines & IRQ != 0);
    }
    cpu.set_nmi(lines & NMI != 0);
    if pins.nmi_pulse {
        pins.lines &= !NMI;
    }
    lines
}

/// The 6502s of the machines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chip {
    /// An NMOS 6502.
    M6502,
    /// GTE's G65SC02 (no bit instructions, no WAI).
    G65sc02,
    /// Rockwell's R65C02.
    R65c02,
    /// WDC's W65C02S.
    W65c02s,
}

/// A 6502 of one of the machines' kinds.
#[derive(Clone, Debug)]
pub(crate) enum Cpu65 {
    M6502(Cpu<M6502>),
    G65sc02(Cpu<G65sc02>),
    R65c02(Cpu<R65c02>),
    W65c02s(Cpu<W65c02s>),
}

macro_rules! with_cpu {
    ($cpu:expr, $c:ident => $body:expr) => {
        match $cpu {
            Cpu65::M6502($c) => $body,
            Cpu65::G65sc02($c) => $body,
            Cpu65::R65c02($c) => $body,
            Cpu65::W65c02s($c) => $body,
        }
    };
}

impl Cpu65 {
    /// The CPU at power-on, before its reset.
    pub(crate) fn new(chip: Chip) -> Cpu65 {
        match chip {
            Chip::M6502 => Cpu65::M6502(Cpu::new()),
            Chip::G65sc02 => Cpu65::G65sc02(Cpu::new()),
            Chip::R65c02 => Cpu65::R65c02(Cpu::new()),
            Chip::W65c02s => Cpu65::W65c02s(Cpu::new()),
        }
    }

    /// The reset sequence, on `bus`.
    pub(crate) fn reset(&mut self, bus: &mut Bus65<'_>) {
        with_cpu!(self, c => c.reset(bus));
    }

    /// Runs until the slice's end ([`run`]); `false` if the CPU stopped for good.
    #[inline]
    pub(crate) fn run(&mut self, bus: &mut Bus65<'_>) -> bool {
        with_cpu!(self, c => run(c, bus))
    }

    /// The cycles run since the CPU was made.
    #[inline]
    pub(crate) fn cycles(&self) -> u64 {
        with_cpu!(self, c => c.cycles())
    }

    /// Lets `cycles` go by without running.
    pub(crate) fn idle(&mut self, cycles: u64) {
        with_cpu!(self, c => c.idle(cycles));
    }

    /// What the CPU is doing.
    pub(crate) fn state(&self) -> State {
        with_cpu!(self, c => c.state())
    }

    /// The program counter.
    pub(crate) fn pc(&self) -> u16 {
        with_cpu!(self, c => c.pc)
    }
}
