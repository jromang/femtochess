//! The bus itself, its loop and its CPU: this file needs only `core` and the 6502 core, so the
//! RISC-V bench builds it as it is.

use crate::m65::{Bus, Cpu, G65sc02, M6502, Model, R65c02, State, W65c02s};

/// The IRQ line in [`Pins::lines`].
const IRQ: u8 = 1;
/// The NMI line.
const NMI: u8 = 2;

/// The most cycles the loop counts in 32 bits at a time: a slice longer is run in several.
const SPAN: u64 = 1 << 30;

/// What a machine's run loop, its I/O and the bus share on every step.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pins {
    /// The interrupt lines the machine drives ([`IRQ`], [`NMI`]), as the CPU is to see them
    /// before the next instruction.
    lines: u8,
    /// The IRQ is a request held until the CPU takes it (MAME's `HOLD_LINE`): raised, it is
    /// handed over once, then dropped.
    pub hold_irq: bool,
    /// The NMI is a pulse: raised, it falls after the instruction that saw it.
    pub nmi_pulse: bool,
    /// A CPU that waits (WAI) lets the time go by to the end of the slice, rather than a cycle
    /// at a time.
    pub idle_on_wait: bool,
    /// The end of the slice: the loop stops at the first instruction that starts at or after
    /// it. The I/O brings it forward with [`Pins::set_deadline`] (a timer set).
    pub deadline: u64,
    /// The cycle count the loop counts from, the cycles from there to the instruction running,
    /// and to the slice's end (at most [`SPAN`]).
    start: u64,
    elapsed: u32,
    budget: u32,
    /// The clock divider: cycles a slow cycle (A13 or A14 high) lasts more, 0 for none; and
    /// the instruction's accesses ([`Map::counted`]), and those slow.
    pub extra: u32,
    accesses: u32,
    slow: u32,
    /// The instructions run.
    pub instructions: u64,
}

impl Pins {
    /// Sets the IRQ line's level (or raises a request, when it is held).
    #[inline]
    pub fn set_irq(&mut self, on: bool) {
        self.lines = (self.lines & !IRQ) | if on { IRQ } else { 0 };
    }

    /// Sets the NMI line's level (or a pulse's).
    #[inline]
    pub fn set_nmi(&mut self, on: bool) {
        self.lines = (self.lines & !NMI) | if on { NMI } else { 0 };
    }

    /// The CPU's cycle count at the instruction running (during a run).
    #[inline]
    pub fn now(&self) -> u64 {
        self.start + u64::from(self.elapsed)
    }

    /// Ends the slice at `at` (the I/O bringing it forward, during a run).
    #[inline]
    pub fn set_deadline(&mut self, at: u64) {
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
const RAM2: u32 = 0x0400_0000;
/// The pages out of line, by what they are.
const OUT_ROM: u32 = OUT | ROM_OUT;
const OUT_RAM: u32 = OUT | RAM_OUT;
const OUT_RAM2: u32 = OUT | RAM2;
/// The page's offset in its memory.
const OFFSET: u32 = 0x00ff_ffff;

/// The page table: what each page of 256 bytes is.
#[derive(Clone, Debug)]
pub struct Map([u32; 256]);

// Store each entry minus its CPU page base. One addition of the whole
// address recovers the flags and offset, including the low byte.
fn base(page: usize) -> u32 {
    (page as u32) << 8
}

impl Default for Map {
    fn default() -> Self {
        Self::new()
    }
}

impl Map {
    /// Every page to the I/O.
    pub fn new() -> Map {
        Map(core::array::from_fn(|page| {
            (OUT | IO).wrapping_sub(base(page))
        }))
    }

    /// Sets the pages from address `first` to address `last`: `kind`, at the offsets `offset`
    /// gives for their first address. A counted page stays counted.
    fn set(&mut self, first: u16, last: u16, kind: u32, offset: impl Fn(u16) -> usize) {
        for page in first >> 8..=last >> 8 {
            let at = offset(page << 8) as u32;
            debug_assert!(at & 0xff == 0 && at <= OFFSET, "a page's offset");
            let entry = &mut self.0[usize::from(page)];
            let addr = u32::from(page) << 8;
            let value = if entry.wrapping_add(addr) & COUNTED != 0 {
                let kind = match kind {
                    0 => ROM_OUT,
                    RAM => RAM_OUT,
                    _ => kind & KIND,
                };
                OUT | COUNTED | kind | at
            } else {
                kind | at
            };
            *entry = value.wrapping_sub(addr);
        }
    }

    /// The pages from `first` to `last` (addresses) read from the ROM, at the offsets `offset`
    /// gives for their first address.
    pub fn rom(&mut self, first: u16, last: u16, offset: impl Fn(u16) -> usize) {
        self.set(first, last, 0, offset);
    }

    /// Switch the upper 32 KiB of a board without a clock divider.
    /// The page table holds a displacement, identical across this bank.
    pub fn upper_rom(&mut self, bank: u8) {
        let delta = (u32::from(bank) << 15).wrapping_sub(0x8000);
        let pages = &mut self.0[0x80..];
        if pages[0] != delta {
            pages.fill(delta);
        }
    }

    /// The pages read and written in the RAM.
    pub fn ram(&mut self, first: u16, last: u16, offset: impl Fn(u16) -> usize) {
        self.set(first, last, RAM, offset);
    }

    /// The pages read and written in the second RAM (out of line).
    pub fn ram2(&mut self, first: u16, last: u16, offset: impl Fn(u16) -> usize) {
        self.set(first, last, OUT | RAM2, offset);
    }

    /// The pages to the I/O.
    pub fn io(&mut self, first: u16, last: u16) {
        self.set(first, last, OUT | IO, |_| 0);
    }

    /// Every access counted for the clock divider: every page out of line.
    pub fn counted(&mut self) {
        for (page, entry) in self.0.iter_mut().enumerate() {
            *entry = entry.wrapping_add(base(page));
            let kind = if *entry & OUT != 0 {
                *entry & KIND
            } else if *entry & RAM != 0 {
                RAM_OUT
            } else {
                ROM_OUT
            };
            *entry = (OUT | COUNTED | kind | (*entry & OFFSET)).wrapping_sub(base(page));
        }
    }
}

/// The memories as the bus and the I/O see them, for the time of a run.
pub struct Mem<'a> {
    pub map: &'a mut Map,
    pub rom: &'a [u8],
    pub ram: &'a mut [u8],
    pub ram2: &'a mut [u8],
    pub pins: &'a mut Pins,
}

debug_of! { [impl std::fmt::Debug for Mem<'_>] "Mem", pins }

/// A machine's I/O: the accesses its page table does not send to a memory.
pub trait Io65 {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8;
    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8);
}

/// The bus a 6502 machine's CPU drives, for the time of a run: its memories and its I/O.
pub struct Bus65<'a> {
    pub mem: Mem<'a>,
    io: &'a mut dyn Io65,
}

debug_of! { [impl std::fmt::Debug for Bus65<'_>] "Bus65", mem }

impl<'a> Bus65<'a> {
    pub fn new(mem: Mem<'a>, io: &'a mut dyn Io65) -> Self {
        Bus65 { mem, io }
    }

    /// The entry of the page of `address`, and the index its offset gives.
    #[inline(always)]
    fn page(&self, address: u16) -> (u32, usize) {
        let entry = self.mem.map.0[usize::from(address >> 8)];
        let index = entry.wrapping_add(u32::from(address));
        (index, index as usize)
    }

    /// A read of a page out of line: counted, then from its memory, else from the I/O.
    #[cold]
    #[inline(never)]
    fn read_more(&mut self, address: u16, entry: u32) -> u8 {
        if entry & COUNTED != 0 {
            self.mem.pins.count(address);
        }
        let i = (entry & OFFSET) as usize;
        let memory: &[u8] = match entry & (OUT | KIND) {
            OUT_ROM => self.mem.rom,
            OUT_RAM => self.mem.ram,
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
        let i = (entry & OFFSET) as usize;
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

/// A 6502 with its paged loop. A generic function is compiled in the crate that calls it: the
/// loops have a function of their own for each model, which is compiled here for all the machines.
pub trait Paged: Model {
    /// [`run`].
    fn run(cpu: &mut Cpu<Self>, bus: &mut Bus65<'_>) -> bool;
}

/// A 6502 of the boards whose memories do not move, with its [`run_flat`].
pub trait Flat: Paged {
    fn run_flat(cpu: &mut Cpu<Self>, bus: &mut Bus65<'_>, rom: RomFrom) -> bool;
}

/// Where the ROM of a flat board starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RomFrom {
    A2000,
    A4000,
}

macro_rules! paged {
    ($($Model:ty),+) => {
        $(impl Paged for $Model {
            #[inline(never)]
            fn run(cpu: &mut Cpu<Self>, bus: &mut Bus65<'_>) -> bool {
                run_paged(cpu, bus)
            }
        })+
    };
}

macro_rules! flat {
    ($($Model:ty),+) => {
        $(impl Flat for $Model {
            #[inline(never)]
            fn run_flat(cpu: &mut Cpu<Self>, bus: &mut Bus65<'_>, rom: RomFrom) -> bool {
                match rom {
                    RomFrom::A2000 => run_direct::<_, 0x2000, false, 65536>(cpu, bus),
                    RomFrom::A4000 => run_direct::<_, 0x4000, false, 65536>(cpu, bus),
                }
            }
        })+
    };
}

paged!(M6502, G65sc02, R65c02, W65c02s);
flat!(R65c02, W65c02s);

/// Runs `cpu` on `bus` until the slice's end ([`Pins::deadline`]), the lines handed to the CPU
/// before each instruction, the time kept; `false` if the CPU stopped for good (STP, an NMOS
/// KIL).
#[inline]
pub fn run<M: Paged>(cpu: &mut Cpu<M>, bus: &mut Bus65<'_>) -> bool {
    M::run(cpu, bus)
}

fn run_paged<M: Model>(cpu: &mut Cpu<M>, bus: &mut Bus65<'_>) -> bool {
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
        let mut elapsed = 0u32;
        loop {
            let pins = &mut *bus.mem.pins;
            if elapsed >= pins.budget {
                cpu.idle(u64::from(elapsed));
                continue 'slice;
            }
            pins.elapsed = elapsed;
            let lines = pins.lines;
            if lines != handed {
                handed = hand_over(cpu, pins, lines);
            }
            let slow_pc = cpu.pc & 0x6000 != 0;
            let spent = cpu.step_uncounted(bus);
            elapsed += spent;
            count = count.wrapping_add(1);
            if extra != 0 {
                // The divider: each cycle with A13 or A14 high lasts `extra` more: the accesses
                // counted, and the instruction's other cycles if it runs from there.
                let pins = &mut *bus.mem.pins;
                let internal = spent.saturating_sub(pins.accesses);
                let slow = pins.slow + if slow_pc { internal } else { 0 };
                pins.accesses = 0;
                pins.slow = 0;
                elapsed += slow * extra;
            }
            if cpu.state() != State::Running {
                if matches!(cpu.state(), State::Stopped | State::Jammed) {
                    cpu.idle(u64::from(elapsed));
                    break 'slice false;
                }
                if bus.mem.pins.idle_on_wait {
                    // Waiting (WAI): nothing changes the lines before the slice's end.
                    cpu.idle(u64::from(elapsed));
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
pub enum Chip {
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
pub enum Cpu65 {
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
    pub fn new(chip: Chip) -> Cpu65 {
        match chip {
            Chip::M6502 => Cpu65::M6502(Cpu::new()),
            Chip::G65sc02 => Cpu65::G65sc02(Cpu::new()),
            Chip::R65c02 => Cpu65::R65c02(Cpu::new()),
            Chip::W65c02s => Cpu65::W65c02s(Cpu::new()),
        }
    }

    /// The reset sequence, on `bus`.
    pub fn reset(&mut self, bus: &mut Bus65<'_>) {
        with_cpu!(self, c => c.reset(bus));
    }

    /// Runs until the slice's end ([`run`]); `false` if the CPU stopped for good.
    #[inline]
    pub fn run(&mut self, bus: &mut Bus65<'_>) -> bool {
        with_cpu!(self, c => run(c, bus))
    }

    /// The cycles run since the CPU was made.
    #[inline]
    pub fn cycles(&self) -> u64 {
        with_cpu!(self, c => c.cycles())
    }
}

// RAM starts at zero and the rest of the address space below ROM
// is I/O. Fixed images need no page lookup. The banked variant uses
// the current ROM page offset, including after a latch write.
struct Fixed<'a, 'b, const ROM: u16, const SIZE: usize> {
    bus: &'a mut Bus65<'b>,
    image: &'b [u8; SIZE],
}

impl<const ROM: u16, const SIZE: usize> Fixed<'_, '_, ROM, SIZE> {
    // On the Milano board the loop checks that all three possible instruction
    // bytes are in ROM once, before dispatch. Data still uses the normal map.
    const ROM_CODE: bool = ROM == 0x2000 && SIZE == 65536;

    #[inline(always)]
    fn index(&self, a: u16) -> usize {
        if SIZE == 65536 {
            a as usize
        } else {
            self.bus.page(a).1 & (SIZE - 1)
        }
    }
}

impl<const ROM: u16, const SIZE: usize> Bus for Fixed<'_, '_, ROM, SIZE> {
    #[inline(always)]
    fn fetch(&mut self, a: u16) -> u8 {
        if Self::ROM_CODE || a >= ROM {
            self.image[self.index(a)]
        } else {
            self.read(a)
        }
    }
    #[inline(always)]
    fn fetch_arg(&mut self, a: u16) -> u8 {
        self.fetch(a)
    }
    #[inline(always)]
    fn fetch_pair(&mut self, a: u16, next: u16) -> u16 {
        if Self::ROM_CODE || (a >= ROM && next != 0 && (SIZE == 65536 || next & 255 != 0)) {
            let i = self.index(a);
            u16::from_le_bytes([
                self.image[i],
                self.image[if SIZE == 65536 {
                    next as usize
                } else {
                    (i + 1) & (SIZE - 1)
                }],
            ])
        } else {
            self.bus.fetch_pair(a, next)
        }
    }
    #[inline(always)]
    fn read(&mut self, a: u16) -> u8 {
        if let Some(&v) = self.bus.mem.ram.get(a as usize) {
            v
        } else if a >= ROM {
            self.image[self.index(a)]
        } else {
            self.bus.io.read(&mut self.bus.mem, a)
        }
    }
    #[inline(always)]
    fn write(&mut self, a: u16, v: u8) {
        if let Some(b) = self.bus.mem.ram.get_mut(a as usize) {
            *b = v;
        } else {
            self.bus.io.write(&mut self.bus.mem, a, v);
        }
    }
}

/// A flat board with no clock divider or idle shortcut. The timer or
/// board sampling deadlines keep slices below SPAN.
#[inline]
pub fn run_flat<M: Flat>(cpu: &mut Cpu<M>, bus: &mut Bus65<'_>, rom: RomFrom) -> bool {
    M::run_flat(cpu, bus, rom)
}

/// The same with the ROM from $A000 on and a timer: the interrupt line and the deadline can move
/// within a slice.
pub fn run_timed(cpu: &mut Cpu<W65c02s>, bus: &mut Bus65<'_>) -> bool {
    run_direct::<_, 0xa000, true, 65536>(cpu, bus)
}

/// Banked 128 KiB ROM above $4000, held IRQ at the slice boundary.
/// Latch accesses need the elapsed time but cannot move the deadline.
pub fn run_banked(cpu: &mut Cpu<G65sc02>, bus: &mut Bus65<'_>) -> bool {
    run_direct::<_, 0x4000, false, 131072>(cpu, bus)
}

#[inline(never)]
fn run_direct<M: Paged, const ROM: u16, const TIMED: bool, const SIZE: usize>(
    cpu: &mut Cpu<M>,
    bus: &mut Bus65<'_>,
) -> bool {
    let start = cpu.cycles();
    let pins = &mut *bus.mem.pins;
    if start >= pins.deadline {
        return true;
    }
    let span = pins.deadline - start;
    // Start on the paged bus before handing over a pending NMI pulse.
    if span > SPAN || (Fixed::<ROM, SIZE>::ROM_CODE && !(ROM..=0xfffd).contains(&cpu.pc)) {
        return run(cpu, bus);
    }
    pins.start = start;
    pins.budget = span as u32;
    let mut handed = !pins.lines;
    let mut elapsed = 0;
    let mut steps = 0u32;
    let Ok(image) = bus.mem.rom.try_into() else {
        return run(cpu, bus);
    };
    // Only the ARB V2 has a VIA which can change the interrupt line or
    // reschedule the deadline mid-slice. Other boards signal once per slice.
    if !TIMED {
        debug_assert!(if SIZE == 65536 {
            pins.nmi_pulse && !pins.hold_irq
        } else {
            pins.hold_irq && !pins.nmi_pulse
        });
        hand_over(cpu, pins, pins.lines);
    }
    let mut limit = pins.budget;
    let mut flat = Fixed::<ROM, SIZE> { bus, image };
    while elapsed < limit {
        if TIMED || SIZE != 65536 {
            let pins = &mut *flat.bus.mem.pins;
            pins.elapsed = elapsed;
            if TIMED && pins.lines != handed {
                handed = hand_over(cpu, pins, pins.lines);
            }
        }
        // A timed flat bus holds the lines stable until an I/O access
        // or the next timer deadline. The scan touches only ROM and RAM.
        if TIMED
            && SIZE == 65536
            && cpu.pc >= ROM
            && image[usize::from(cpu.pc)] == 0xbd
            && let Some((cost, count)) = cpu.compare_ram(
                &image[usize::from(cpu.pc)..],
                flat.bus.mem.ram,
                limit - elapsed,
            )
        {
            elapsed += cost;
            steps += count;
            continue;
        }
        if Fixed::<ROM, SIZE>::ROM_CODE {
            if !(ROM..=0xfffd).contains(&cpu.pc) {
                // RAM code, I/O or an operand wrapping to page zero.
                if matches!(cpu.state(), State::Stopped | State::Jammed) {
                    break;
                }
                cpu.idle(u64::from(elapsed));
                flat.bus.mem.pins.instructions += u64::from(steps);
                return run(cpu, flat.bus);
            }
            // Capture only the remaining budget by value. Borrowing the
            // loop counters here spills them on every instruction on RV32.
            let left = limit - elapsed;
            let Some(cost) = cpu.step_with_scan(&mut flat, move |cpu, flat| {
                let pc = cpu.pc.wrapping_sub(1);
                let (cost, count) =
                    cpu.scan_ram(&flat.image[usize::from(pc)..], flat.bus.mem.ram, left)?;
                cpu.pc = pc;
                flat.bus.mem.pins.instructions += u64::from(count - 1);
                Some(cost)
            }) else {
                break;
            };
            elapsed += cost;
            steps += 1;
            continue;
        }
        elapsed += cpu.step_uncounted(&mut flat);
        if TIMED {
            limit = flat.bus.mem.pins.budget;
        }
        steps += 1;
        if matches!(cpu.state(), State::Stopped | State::Jammed) {
            break;
        }
    }
    cpu.idle(u64::from(elapsed));
    // A one-instruction slice ends before the pulse has been lowered.
    if !TIMED && SIZE == 65536 && steps > 1 {
        cpu.set_nmi(false);
    }
    flat.bus.mem.pins.instructions += u64::from(steps);
    !matches!(cpu.state(), State::Stopped | State::Jammed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus65::Memory;

    #[derive(Default)]
    struct Io(Vec<(u64, u16, u8)>);

    impl Io65 for Io {
        fn read(&mut self, mem: &mut Mem<'_>, addr: u16) -> u8 {
            self.0.push((mem.pins.now(), addr, 0));
            0x5a
        }
        fn write(&mut self, mem: &mut Mem<'_>, addr: u16, v: u8) {
            let at = mem.pins.now();
            self.0.push((at, addr, v));
            mem.pins.set_deadline(at + 1);
            mem.pins.set_irq(true);
        }
    }

    #[test]
    fn flat_and_paged_match_across_io_and_timer_deadlines() {
        let mut image = vec![0; 65536];
        // LDA $8000, STA $01, STA $8001, INC $01, JMP $A000.
        image[0xa000..0xa00d].copy_from_slice(&[
            0xad, 0, 0x80, 0x85, 1, 0x8d, 1, 0x80, 0xe6, 1, 0x4c, 0, 0xa0,
        ]);
        image[0xfffd] = 0xa0;
        let mut mem = Memory::new(image.into(), 0x8000);
        mem.map.ram(0, 0x7fff, usize::from);
        mem.map.rom(0xa000, 0xffff, usize::from);
        let mut io = Io::default();
        let mut cpu = Cpu::<W65c02s>::new();
        cpu.reset(&mut mem.bus(&mut io));
        cpu.idle(u64::from(u32::MAX) - 12);
        let (mut reference, mut other, mut devices) = (cpu.clone(), mem.clone(), Io::default());
        for _ in 0..5 {
            let end = cpu.cycles() + 100;
            mem.pins.deadline = end;
            other.pins.deadline = end;
            assert!(run_timed(&mut cpu, &mut mem.bus(&mut io)));
            assert!(run(&mut reference, &mut other.bus(&mut devices)));
            assert_eq!(cpu, reference);
            assert_eq!(mem.ram, other.ram);
            assert_eq!(io.0, devices.0);
            assert_eq!(mem.pins.instructions, other.pins.instructions);
        }
        assert_eq!(io.0.len(), 10);
    }

    #[test]
    fn milano_matches_paged_at_every_deadline() {
        for (pc, code) in [
            (0x20f8, &[0xa5, 1, 0x30, 0, 0xa5, 2, 0x30, 0xf8][..]),
            (0x2200, &[0xc8, 0xb1, 0xff, 0x30, 2, 0xc5, 3, 0x30, 0xf7]),
            (0x22f7, &[0xc8, 0xb1, 0xff, 0x30, 2, 0xc5, 3, 0x30, 0xf7]),
            (0xfffe, &[0xad, 1]),    // LDA abs with high operand at $0000
            (0x2000, &[0x4c, 0, 4]), // JMP to RAM
        ] {
            let mut image = vec![0; 65536];
            image[pc..pc + code.len()].copy_from_slice(code);
            image[0xfffa..0xfffc].copy_from_slice(&[0, 0x40]);
            image[0x4000] = 0x40; // RTI
            let mut template = Memory::new(image.into(), 0x1fc0);
            template.map.ram(0, 0x1eff, usize::from);
            template.map.rom(0x2000, 0xffff, usize::from);
            template.pins.nmi_pulse = true;
            template.ram[0x400..0x404].copy_from_slice(&[0xe6, 1, 0x80, 0xfc]);
            template.ram[0xff] = 0xfd;
            template.ram[0] = 5; // a zero-page pointer wrapping at $ff
            template.ram[2] = 0x80;
            template.ram[3] = 6;
            template.ram[0x602] = 7; // exit after crossing a page
            for budget in 1..100 {
                let mut mem = template.clone();
                let mut other = template.clone();
                let mut cpu = Cpu::<R65c02>::new();
                cpu.pc = pc as u16;
                let mut reference = cpu.clone();
                let (mut io, mut devices) = (Io::default(), Io::default());
                for nmi in [false, true, false] {
                    for m in [&mut mem, &mut other] {
                        m.pins.deadline = cpu.cycles() + budget;
                        m.pins.set_nmi(nmi);
                    }
                    let running = run_flat(&mut cpu, &mut mem.bus(&mut io), RomFrom::A2000);
                    assert_eq!(running, run(&mut reference, &mut other.bus(&mut devices)));
                    assert_eq!(cpu, reference, "pc {pc:x}, budget {budget}");
                    assert_eq!(mem.pins.instructions, other.pins.instructions);
                    assert_eq!(mem.ram, other.ram);
                    assert_eq!(io.0, devices.0);
                }
            }
        }
    }

    #[test]
    fn timed_scan_matches_paged_at_every_deadline() {
        let mut image = vec![0; 65536];
        // Compare $0400,X and $0500,X downwards, then spin.
        image[0xa000..0xa00e].copy_from_slice(&[
            0xbd, 0, 4, 0x5d, 0, 5, 0xd0, 3, 0xca, 0x10, 0xf5, 0x4c, 11, 0xa0,
        ]);
        image[0xfffd] = 0xa0;
        let mut mem = Memory::new(image.into(), 0x8000);
        mem.map.ram(0, 0x7fff, usize::from);
        mem.map.rom(0xa000, 0xffff, usize::from);
        let mut io = Io::default();
        let mut cpu = Cpu::<W65c02s>::new();
        cpu.reset(&mut mem.bus(&mut io));
        cpu.x = 6;
        cpu.a = 0xff;
        mem.ram[0x406] = 0xa5;
        mem.ram[0x506] = 0xa5;
        let code = &mem.rom[0xa000..];
        assert_eq!(cpu.clone().compare_ram(code, &mem.ram, 100), Some((90, 30)));
        assert_eq!(
            cpu.clone().compare_ram(code, &mem.ram, 105),
            Some((104, 35))
        );
        assert_eq!(cpu.clone().compare_ram(code, &mem.ram[..0x506], 100), None);
        let mut crossing = cpu.clone();
        crossing.pc = 0xa0f5;
        assert_eq!(crossing.compare_ram(code, &mem.ram, 100), None);
        for offset in [1, 4] {
            let mut indexed = code[..11].to_vec();
            indexed[offset] = 250;
            assert_eq!(cpu.clone().compare_ram(&indexed, &mem.ram, 100), None);
        }
        for marker in [0, 1, 0x80] {
            mem.ram[0x403] = marker;
            for left in 1..=120 {
                let (mut fast, mut reference) = (cpu.clone(), cpu.clone());
                mem.pins.deadline = cpu.cycles() + left;
                let mut other = mem.clone();
                assert!(run_timed(&mut fast, &mut mem.bus(&mut io)));
                assert!(run(&mut reference, &mut other.bus(&mut io)));
                assert_eq!(fast, reference, "marker {marker}, deadline {left}");
                assert_eq!(mem.pins.instructions, other.pins.instructions);
            }
        }
        assert!(io.0.is_empty());
    }

    #[test]
    fn timed_flat_samples_an_irq_before_a_scan() {
        #[derive(Default)]
        struct Timer(Vec<(u64, u16)>);
        impl Io65 for Timer {
            fn read(&mut self, mem: &mut Mem<'_>, addr: u16) -> u8 {
                self.0.push((mem.pins.now(), addr));
                mem.pins.set_irq(addr == 0x8000);
                0x2a
            }
            fn write(&mut self, mem: &mut Mem<'_>, addr: u16, v: u8) {
                assert_eq!((addr, v), (0x8001, 0x2b));
                self.0.push((mem.pins.now(), addr));
                mem.pins.set_deadline(mem.pins.now() + 1);
            }
        }
        let mut image = vec![0; 65536];
        // CLI, LDA $8000 (raise IRQ), scan. ISR: INC $8001 (clear IRQ, end slice).
        image[0xa000..0xa00f].copy_from_slice(&[
            0x58, 0xad, 0, 0x80, 0xbd, 0, 4, 0x5d, 0, 5, 0xd0, 3, 0xca, 0x10, 0xf5,
        ]);
        image[0xa100..0xa103].copy_from_slice(&[0xee, 1, 0x80]);
        image[0xfffc..].copy_from_slice(&[0, 0xa0, 0, 0xa1]);
        let mut mem = Memory::new(image.into(), 0x8000);
        mem.map.ram(0, 0x7fff, usize::from);
        mem.map.rom(0xa000, 0xffff, usize::from);
        let mut io = Timer::default();
        let mut cpu = Cpu::<W65c02s>::new();
        cpu.reset(&mut mem.bus(&mut io));
        cpu.x = 16;
        mem.pins.deadline = cpu.cycles() + 100;
        let (mut reference, mut other, mut timer) = (cpu.clone(), mem.clone(), Timer::default());
        assert!(run_timed(&mut cpu, &mut mem.bus(&mut io)));
        assert!(run(&mut reference, &mut other.bus(&mut timer)));
        assert_eq!(cpu.pc, 0xa103);
        assert_eq!(cpu, reference);
        assert_eq!(mem.ram, other.ram);
        assert_eq!(io.0, timer.0);
        assert_eq!(mem.pins.instructions, other.pins.instructions);
        assert_eq!(mem.pins.deadline, other.pins.deadline);
    }

    #[test]
    fn banked_matches_paged_across_latch_writes_and_held_irqs() {
        #[derive(Default)]
        struct Latch(Vec<(u64, u8)>, bool);
        impl Io65 for Latch {
            fn read(&mut self, mem: &mut Mem<'_>, _: u16) -> u8 {
                mem.pins.now() as u8
            }
            fn write(&mut self, mem: &mut Mem<'_>, _: u16, v: u8) {
                self.0.push((mem.pins.now(), v));
                if self.1 {
                    mem.map.upper_rom(1 + 2 * (v & 1));
                } else {
                    let bank = usize::from(v & 1) * 0x10000;
                    mem.map.rom(0x8000, 0xffff, |a| bank + a as usize);
                }
            }
        }
        let mut image = vec![0; 131072];
        // CLI, INC $00, LDA $00, STA $3800, JMP $7FFE.
        image[0x4000..0x400b]
            .copy_from_slice(&[0x58, 0xe6, 0, 0xa5, 0, 0x8d, 0, 0x38, 0x4c, 0xfe, 0x7f]);
        // LDA absolute with the high operand byte in the selected bank.
        image[0x7ffe..0x8000].copy_from_slice(&[0xad, 0]);
        image[0x4100] = 0x40; // RTI
        for base in [0, 0x10000] {
            image[base + 0x8000..base + 0x8006].copy_from_slice(&[
                if base == 0 { 0x3c } else { 0 },
                0x85,
                1,
                0x4c,
                0,
                0x40,
            ]);
            image[base + 0xfffc..base + 0x10000].copy_from_slice(&[0, 0x40, 0, 0x41]);
        }
        let mut mem = Memory::new(image.into(), 8192);
        mem.map.ram(0, 0x1fff, usize::from);
        mem.map.rom(0x4000, 0xffff, usize::from);
        mem.pins.hold_irq = true;
        let mut io = Latch(Vec::new(), true);
        let mut cpu = Cpu::<G65sc02>::new();
        cpu.reset(&mut mem.bus(&mut io));
        let (mut reference, mut other, mut devices) = (cpu.clone(), mem.clone(), Latch::default());
        for span in [7, 53, 128, 4096] {
            for m in [&mut mem, &mut other] {
                m.pins.set_irq(true);
                m.pins.deadline = cpu.cycles() + span;
            }
            assert!(run_banked(&mut cpu, &mut mem.bus(&mut io)));
            assert!(run(&mut reference, &mut other.bus(&mut devices)));
            assert_eq!(cpu, reference);
            assert_eq!(mem.ram, other.ram);
            assert_eq!(io.0, devices.0);
            assert_eq!(mem.pins.instructions, other.pins.instructions);
        }
        assert!(io.0.len() > 100);
    }

    #[test]
    fn low_ram_stops_at_io_and_snapshots_have_independent_bytes() {
        for last in [0x03ff, 0x07ff, 0x0fff, 0x1fff] {
            let mut mem = Memory::low_ram(vec![0xff; 65536].into(), last);
            mem.cartridge(0x8000, &[0x35; 256]);
            let mut io = Io::default();
            mem.bus(&mut io).write(last, 0x42);
            let mut copy = mem.clone();
            copy.bus(&mut io).write(last, 0x17);
            let mut bus = mem.bus(&mut io);
            assert_eq!(bus.read(last), 0x42);
            assert_eq!(bus.read(0), 0);
            assert_eq!(bus.read(last + 1), 0x5a);
            assert_eq!(bus.fetch(0x80ff), 0x35);
            assert_eq!(copy.bus(&mut io).read(last), 0x17);
        }
    }

    #[test]
    fn excellence_decodes_the_same_chip_across_the_whole_window() {
        for mask in [0x07ff, 0x1fff] {
            let mut mem = Memory::mirrored_ram(Vec::new().into(), mask, 0x3fff);
            let mut io = Io::default();
            let mut bus = mem.bus(&mut io);
            bus.write(0x3fff, 0x12);
            bus.write(mask + 1, 0x34);
            assert_eq!(bus.read(mask), 0x12);
            assert_eq!(bus.read(0), 0x34);
            assert_eq!(bus.read(0x4000), 0x5a);
        }
    }

    #[test]
    fn mapped_offsets_survive_counting_and_bank_changes() {
        let mut mem = Memory::new(vec![0x11; 512].into(), 256);
        mem.map.rom(0xfe00, 0xffff, |a| usize::from(a - 0xfe00));
        mem.map.ram(0x8000, 0x80ff, |_| 0);
        mem.map.counted();
        mem.map.rom(0xff00, 0xffff, |_| 0);
        let mut io = Io::default();
        let mut bus = mem.bus(&mut io);
        bus.write(0x80ff, 0x42);
        assert_eq!(bus.read(0x80ff), 0x42);
        assert_eq!(bus.fetch_pair(0xffff, 0), 0x5a11);
        assert_eq!(bus.mem.pins.accesses, 4);
    }
}
