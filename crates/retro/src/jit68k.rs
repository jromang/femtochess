//! Loop translation for the 68020/030/040 flat-clock family engine.
//! Every board uses the same translator. Its ordinary bus supplies the
//! direct memory windows, wait states, interrupt level and slice deadline.

pub(super) mod counted;
mod idle;
mod region;
pub use crate::rv32::{Bounds, Image, Native, install_regions};
#[cfg(any(feature = "board-bench", feature = "m68k-jit-check"))]
pub use region::check_copy;
#[cfg(feature = "m68k-jit-check")]
pub use region::check_regions;
#[cfg(feature = "m68k-jit-check")]
pub use region::classic::check_classic;
pub(crate) use region::classic::{Classic, Frame};
mod rv32;
mod translate;

use crate::bus68k::{self, Bus68k};
use femtochess_rv32::Binary;
use m68k::{Cpu, Processor};
use std::sync::{Arc, OnceLock};

/// Primary working memory. Its length and base depend on the board.
pub type Ram = [u8];

/// Code layout for the Fidelity 68040 search region. Only tests and
/// benchmarks can override the default for a new translation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TraceMode {
    Baseline,
    Layout,
    Inline,
    Grouped,
    InPlace,
    Linear,
    Strict,
    Chains,
    Dense,
    Combined,
    Budget,
    Reuse,
    WideBudget,
    Pairs,
    Delayed,
    Fused,
    Mono,
    Multi,
    Fanout,
    Split,
    Islands,
    Cluster,
    Sink,
    Narrow,
    Live,
    Scan,
    Probe,
    Walk,
    Extend,
    Copies,
    Flow,
    Counted,
    LongBudget,
    LongCounted,
    Packed,
    Paired,
    Vector,
    Stream,
    Burst,
    CompactBurst,
    Latency,
    Stagger,
    Ahead,
    LateByte,
    ByteTest,
    LateTest,
    RelBoard,
    RelStack,
    RelSet,
}

#[cfg(any(test, feature = "board-bench", feature = "rv32-bench"))]
thread_local! {
    static TRACE_MODE: std::cell::Cell<TraceMode> = const { std::cell::Cell::new(TraceMode::DEFAULT) };
}

const P4_XESPV: bool = cfg!(all(
    feature = "m68k-p4",
    target_os = "espidf",
    target_arch = "riscv32"
));

impl TraceMode {
    pub const DEFAULT: Self = if P4_XESPV {
        Self::Latency
    } else {
        Self::LongCounted
    };

    fn scheduled(self) -> bool {
        matches!(
            self,
            Self::Latency
                | Self::Stagger
                | Self::Ahead
                | Self::LateByte
                | Self::ByteTest
                | Self::LateTest
                | Self::RelBoard
                | Self::RelStack
                | Self::RelSet
        )
    }

    fn vector_loop(self) -> bool {
        self.scheduled() || matches!(self, Self::Stream | Self::Burst | Self::CompactBurst)
    }

    fn long_counted(self) -> bool {
        matches!(
            self,
            Self::LongCounted | Self::Packed | Self::Paired | Self::Vector
        ) || self.vector_loop()
    }

    fn forward(self) -> bool {
        matches!(
            self,
            Self::Extend | Self::Copies | Self::Flow | Self::Counted | Self::LongBudget
        ) || self.long_counted()
    }

    fn placement(self) -> Self {
        match self {
            m if m.forward() => Self::Cluster,
            Self::Sink | Self::Narrow | Self::Live | Self::Scan | Self::Probe | Self::Walk => {
                Self::Cluster
            }
            other => other,
        }
    }

    #[cfg(not(any(test, feature = "board-bench", feature = "rv32-bench")))]
    const fn current() -> Self {
        Self::DEFAULT
    }

    #[cfg(any(test, feature = "board-bench", feature = "rv32-bench"))]
    fn current() -> Self {
        TRACE_MODE.get()
    }

    /// Only affects new regions built on the calling benchmark thread.
    #[cfg(any(test, feature = "board-bench", feature = "rv32-bench"))]
    pub fn select(self) {
        TRACE_MODE.set(self);
    }
}

#[derive(Clone, Copy)]
struct Map<'a> {
    base: u32,
    ram: &'a Ram,
    rom: &'a [u8],
    ram_wait: u32,
    rom_wait: u32,
}

impl<'a> Map<'a> {
    fn layout(&self) -> (u32, usize, usize, u32, u32) {
        (
            self.base,
            self.ram.len(),
            self.rom.len(),
            self.ram_wait,
            self.rom_wait,
        )
    }

    fn new(bus: &'a Bus68k<'_>) -> Self {
        Self {
            base: bus.ram_base,
            ram: bus.ram,
            rom: bus.rom,
            ram_wait: bus.ram_wait,
            rom_wait: bus.rom_wait,
        }
    }

    #[inline]
    fn read(&self, addr: u32) -> Option<(&'a [u8], u32)> {
        if (addr as usize) < self.rom.len() {
            return Some((&self.rom[addr as usize..], self.rom_wait));
        }
        let offset = addr.wrapping_sub(self.base) as usize;
        if offset < self.ram.len() {
            Some((&self.ram[offset..], self.ram_wait))
        } else {
            None
        }
    }
}

/// One KiB of native code, at most.
pub const MAX_WORDS: usize = 256;

/// Only the emitter can construct a program. The platform supplies the
/// executable storage and calls it with the RV32 C ABI documented below.
#[derive(Debug)]
pub struct Program(Binary);

impl Program {
    /// Little-endian RV32 with Zbb. Arguments: D0..D7 as eight native u32s,
    /// the work RAM (word aligned), and a positive iteration count. Returns
    /// the X flag in bit 4 if updated. Only the two supplied arrays may change.
    pub fn words(&self) -> &[u32] {
        self.0.words()
    }
}

type Execute = fn(&Arc<Program>, &mut [u32; 8], &mut Ram, u32) -> Option<u32>;
static EXECUTE: OnceLock<Execute> = OnceLock::new();

/// Install the board's native call gate before creating any machines.
/// Return None without changing state if executable storage is unavailable.
pub fn install(execute: Execute) {
    let _ = EXECUTE.set(execute);
}

#[derive(Clone, Debug)]
struct Trace {
    pc: u32,
    layout: (u32, usize, usize, u32, u32),
    a: [u32; 8],
    guards: Vec<(u32, Vec<u8>)>,
    steps: u32,
    clocks: u32,
    flags: u16,
    writes_x: bool,
    code: Arc<Program>,
}

impl Trace {
    fn valid(&self, cpu: &Cpu, map: &Map<'_>) -> bool {
        self.layout == map.layout()
            && self.a == cpu.a
            && self.guards.iter().all(|(addr, data)| {
                map.read(*addr)
                    .is_some_and(|(bytes, _)| bytes.starts_with(data))
            })
    }

    fn execute(&self, cpu: &mut Cpu, bus: &mut Bus68k<'_>, n: u32, execute: Execute) -> Option<()> {
        #[cfg(feature = "m68k-jit-check")]
        let reference = check::interpret(cpu, bus, self.steps * n, self.clocks * n);
        let x = execute(&self.code, &mut cpu.d, bus.ram, n)?;
        let extend = if self.writes_x { x as u16 } else { cpu.sr() };
        cpu.set_ccr(self.flags | (extend & 16));
        #[cfg(feature = "m68k-jit-check")]
        check::compare(reference, cpu, bus.ram);
        Some(())
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Cache {
    execute: Execute,
    trace: Option<Trace>,
    cooldown: u8,
    counted: (u32, u32),
    ram_hot: bool,
    region: Option<Arc<region::Region>>,
    region_failed: bool,
    rom_page: Vec<Arc<region::Region>>,
}

impl Cache {
    pub(crate) fn new() -> Option<Box<Self>> {
        Some(Box::new(Self {
            execute: *EXECUTE.get()?,
            trace: None,
            cooldown: 0,
            counted: bus68k::NO_LOOP,
            ram_hot: false,
            region: None,
            region_failed: false,
            rom_page: Vec::new(),
        }))
    }

    pub(crate) fn run(
        &mut self,
        processor: &mut Processor,
        bus: &mut Bus68k<'_>,
        cycles: u32,
        count_steps: bool,
    ) -> (u32, u32) {
        let Processor::M68k(cpu) = processor else {
            unreachable!()
        };
        let checked = bus.text_checked && !bus.text_written;
        bus.text_checked = checked;
        bus.text_written = false;
        if (bus.ram_base as usize) < bus.rom.len()
            || bus.ram.is_empty()
            || cpu.timing
            || !bus.linear(cpu.address_mask)
            || !cpu.model.at_least_020()
        {
            return bus68k::interpret(processor, bus, cycles, 0, bus68k::NO_LOOP);
        }
        let mut used = 0;
        let mut steps = 0;
        let offset = cpu.pc.wrapping_sub(bus.ram_base) as usize;
        if !self.region_failed
            && cycles >= 32
            && let Some(window) = region::Region::window(cpu, bus)
            // Polling extends into the second page, especially on the
            // 32 Bit modules. Let traces handle those loops on entry.
            // Search routines share the page, so resume an existing
            // region there when no polling trace is active.
            && (window.start == 0
                || offset >= window.start + match bus.ram_base {
                    region::GENIUS_RAM => 0x1000,
                    0x4000_0000 => 0x2000,
                    _ => 0x1400,
                }
                || (bus.ram_base == region::GENIUS_RAM || offset >= window.start + 0x1000)
                    && self.region.is_some() && self.trace.is_none())
            && (window.contains(&offset)
                || bus.ram_base != 0 && self.region.is_some() && self.trace.is_none())
        {
            if !checked && self.region.as_ref().is_some_and(|r| !r.valid(bus)) {
                self.region = None;
            }
            if self.region.is_none() && window.contains(&offset) {
                let anchor = (!count_steps
                    && cpu.model == m68k::Model::M68040
                    && (0x4000..0x8000).contains(&cpu.a[5].wrapping_sub(bus.ram_base)))
                .then_some(cpu.a[5]);
                self.region = region::Region::compile(bus, window, anchor);
                // Don't keep recompiling an oversized image or retrying a
                // failed PSRAM allocation on every slice of this machine.
                self.region_failed = self.region.is_none();
            }
            if let Some(region) = &self.region
                && (!count_steps || !region.cycles_only)
            {
                (used, steps) = region.run(
                    cpu,
                    bus,
                    0,
                    cycles,
                    self.trace.as_ref().map(|t| t.pc),
                    &mut self.rom_page,
                );
                bus.text_checked = !bus.text_written;
                if used >= cycles {
                    return (used, steps);
                }
            }
        }
        // A short fallback through the normal bus keeps the text write
        // barrier. Direct RAM execution would force a full comparison
        // of the compiled region on the next slice.
        if (self.ram_hot || self.cooldown > 0)
            && bus.ram_wait == 0
            && self.trace.is_none()
            && !(bus.text_checked && cycles - used < 256)
        {
            let mut misses = 0;
            let mut covered = 0;
            while used < cycles && misses < 4 {
                bus.pins.elapsed = used;
                cpu.ipl = bus.pins.ipl;
                if !eligible(cpu, bus)
                    || cpu.pc.wrapping_sub(bus.ram_base) as usize >= bus.ram.len()
                {
                    break;
                }
                #[cfg(feature = "m68k-jit-check")]
                let saved = (cpu.clone(), bus.ram.to_vec());
                let (cost, n) =
                    cpu.run_ram(bus.ram, bus.ram_base, bus.rom, bus.rom_wait, cycles - used);
                #[cfg(feature = "m68k-jit-check")]
                if n > 0 {
                    check::compare(check::replay(*saved.0, saved.1, bus, n, cost), cpu, bus.ram);
                }
                // run_ram stores directly, outside the bus write barrier.
                bus.text_checked &= n == 0;
                if n < 8 {
                    misses += 1;
                } else {
                    misses = 0;
                }
                covered += n;
                steps += n;
                used += cost;
                if used < cycles {
                    bus.pins.elapsed = used;
                    used += cpu.step(bus) + std::mem::take(&mut bus.pins.waits);
                    steps += 1;
                }
            }
            self.ram_hot = covered >= 48;
        }
        if self.cooldown > 0 {
            self.cooldown -= 1;
            let (end, more) = bus68k::interpret(processor, bus, cycles, used, self.counted);
            return (end, steps + more);
        }
        let mut candidate = None;
        let mut hits = 0;
        // A bounded probe avoids taxing every instruction in untranslatable
        // code. An interrupt handler can run first, so keep a warm trace
        // through a slice that starts with a pending interrupt.
        let interrupted = bus.pins.ipl != 0;
        let probe = if cycles > 8192 { 640 } else { 160 };
        let mut scanned = 0;
        while used < cycles && scanned < probe {
            bus.pins.elapsed = used;
            cpu.ipl = bus.pins.ipl;
            let pc = cpu.pc;
            if let Some(t) = &self.trace
                && pc == t.pc
            {
                let n = (cycles - used) / t.clocks;
                if n == 0 || !eligible(cpu, bus) {
                    break;
                }

                if t.valid(cpu, &Map::new(bus)) && t.execute(cpu, bus, n, self.execute).is_some() {
                    bus.text_checked = false;
                    used += n * t.clocks;
                    steps += n * t.steps;
                    break;
                }
                self.trace = None;
            }
            used += cpu.step(bus) + std::mem::take(&mut bus.pins.waits);
            steps += 1;
            scanned += 1;
            // A backward BSR in a polling loop alternates with the loop's
            // own back edge. Start the trace at the caller so the compiler
            // can match its RTS and validate the saved return address.
            if self.trace.is_none()
                && cpu.pc <= pc
                && pc - cpu.pc <= 128
                && bus.rom.get(pc as usize) != Some(&0x61)
            {
                if candidate != Some(cpu.pc) {
                    candidate = Some(cpu.pc);
                    hits = 0;
                }
                hits += 1;
                if hits == 3 && eligible(cpu, bus) {
                    let entry = cpu.pc;
                    if let Some((cost, count)) =
                        counted::run(cpu, bus, pc, cycles.saturating_sub(used))
                    {
                        self.counted = (entry, pc);
                        used += cost;
                        steps += count;
                        hits = 0;
                        if count >= 16 {
                            scanned = 0;
                        }
                    } else {
                        self.trace = translate::compile(cpu, &Map::new(bus));
                        if self.trace.is_none() && scanned > probe / 2 {
                            break;
                        }
                    }
                }
            }
        }
        if scanned == probe && !interrupted && used < cycles {
            self.trace = None;
        }
        if self.trace.is_none() && !interrupted && cycles >= 1024 && steps == scanned {
            self.cooldown = 7;
        }
        // A ROM excursion can exhaust the region miss limit. If the
        // bounded probe brought us back to unchanged RAM, resume once
        // with the original device clock and deadline.
        if cycles.saturating_sub(used) >= 1024
            && bus.text_checked
            && !bus.text_written
            && self.trace.is_none()
            && !count_steps
            && let Some(region) = &self.region
            && region.cycles_only
            && cpu.pc.wrapping_sub(bus.ram_base) < region::TEXT as u32
            && eligible(cpu, bus)
        {
            let (end, more) = region.run(cpu, bus, used, cycles, None, &mut self.rom_page);
            used = end;
            steps += more;
            bus.text_checked = !bus.text_written;
        }
        if used < cycles {
            let (end, more) = bus68k::interpret(processor, bus, cycles, used, self.counted);
            used = end;
            steps += more;
        }
        (used, steps)
    }
}

pub(super) fn eligible(cpu: &Cpu, bus: &Bus68k<'_>) -> bool {
    cpu.can_batch(bus.pins.ipl)
        && bus.pins.waits == 0
        && !cpu.halted
        && !cpu.stopped
        && cpu.sr() & 0xc000 == 0
        && cpu.pc & 1 == 0
        && bus.ram.as_ptr().addr() & 3 == 0
}

#[cfg(feature = "m68k-jit-check")]
mod check {
    use super::*;
    use crate::bus68k::{Io68k, Pins};
    use m68k::Size;

    struct NoIo;
    impl Io68k for NoIo {
        fn read(&mut self, _: &mut Pins, _: u32, _: Size) -> u32 {
            panic!("unexpected I/O read")
        }
        fn write(&mut self, _: &mut Pins, _: u32, _: Size, _: u32) {
            panic!("unexpected I/O write")
        }
    }

    pub(super) fn interpret(c: &Cpu, source: &Bus68k<'_>, steps: u32, cost: u32) -> (Cpu, Vec<u8>) {
        replay(c.clone(), source.ram.to_vec(), source, steps, cost)
    }

    pub(super) fn replay(
        reference: Cpu,
        copy: Vec<u8>,
        source: &Bus68k<'_>,
        steps: u32,
        cost: u32,
    ) -> (Cpu, Vec<u8>) {
        replay_with_bank(reference, copy, source, steps, cost, None)
    }

    pub(super) fn replay_with_bank(
        mut reference: Cpu,
        mut copy: Vec<u8>,
        source: &Bus68k<'_>,
        steps: u32,
        cost: u32,
        secondary: Option<(u32, &mut [u8])>,
    ) -> (Cpu, Vec<u8>) {
        let mut pins = Pins::default();
        let mut io = NoIo;
        let mut bus = Bus68k::new(source.mask, &mut pins, &mut io)
            .rom(0, source.rom, source.rom_wait)
            .ram(source.ram_base, &mut copy, source.ram_wait);
        if let Some((base, data)) = secondary {
            bus = bus.ram(base, data, 0);
        }
        let mut clocks = 0;
        for _ in 0..steps {
            clocks += reference.step(&mut bus) + std::mem::take(&mut bus.pins.waits);
        }
        assert_eq!(clocks, cost);
        (reference, copy)
    }

    pub(super) fn compare((r, copy): (Cpu, Vec<u8>), c: &Cpu, ram: &Ram) {
        assert_eq!(c.pc, r.pc);
        assert_eq!(c.a, r.a);
        assert_eq!(c.d, r.d);
        assert_eq!(c.sr(), r.sr());
        assert!(copy == ram, "RAM mismatch at {:#x}", c.pc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus68k::{Io68k, Pins};
    use m68k::{Model, Size};

    const BASE: u32 = 0x8000_0000;

    fn map(ram: &Ram) -> Map<'_> {
        Map {
            ram,
            base: BASE,
            rom: &[],
            rom_wait: 0,
            ram_wait: 0,
        }
    }

    fn fixture(words: &[u16]) -> (Cpu, Box<Ram>) {
        let mut c = Cpu::new(Model::M68030);
        c.pc = BASE;
        c.a[0] = BASE + 256;
        c.a[7] = BASE + 4096;
        let mut ram = crate::bus68k::zeroed::<4096>();
        for (pair, op) in ram.as_chunks_mut::<2>().0.iter_mut().zip(words) {
            pair.copy_from_slice(&op.to_be_bytes());
        }
        (c, ram)
    }

    #[test]
    fn code_data_and_address_registers_are_guarded() {
        // TST.B 1(A0), BPL back
        let (mut c, mut ram) = fixture(&[0x4a28, 1, 0x6afa]);
        let t = translate::compile(&c, &map(&ram)).expect("stable RAM loop");
        assert_eq!((t.steps, t.clocks), (2, 16));
        assert!(t.valid(&c, &map(&ram)));
        assert!(!t.valid(&c, &map(&ram[..512])));
        ram[257] = 128;
        assert!(!t.valid(&c, &map(&ram)));
        ram[257] = 0;
        ram[3] = 3;
        assert!(!t.valid(&c, &map(&ram)));
        ram[3] = 1;
        c.a[0] += 2;
        assert!(!t.valid(&c, &map(&ram)));
        c.a[0] = 0xe000_0000;
        assert!(translate::compile(&c, &map(&ram)).is_none());
    }

    #[test]
    fn refuses_aliasing_stack_and_unmodelled_flags() {
        for words in [
            // MOVE.W D0,0(A0) overwrites the byte tested by TST.B.
            &[0x3140, 0, 0x4a28, 1, 0x6af6][..],
            // MOVE.W D0,-256(A0) overwrites the first instruction.
            &[0x3140, 0xff00, 0x7000, 0x60f8],
            // BSR with a write into the live return address.
            &[0x6104, 0x7000, 0x60fa, 0x3f40, 0, 0x4e75],
            // SUB.W D0,D1 followed by a conditional branch on a dynamic flag.
            &[0x9240, 0x66fc],
            &[0x4e75],
            &[0x4e40],
        ] {
            let (c, ram) = fixture(words);
            assert!(translate::compile(&c, &map(&ram)).is_none(), "{words:x?}");
        }
    }

    struct NoIo;
    impl Io68k for NoIo {
        fn read(&mut self, _: &mut Pins, _: u32, _: Size) -> u32 {
            unreachable!()
        }
        fn write(&mut self, _: &mut Pins, _: u32, _: Size, _: u32) {
            unreachable!()
        }
    }

    #[test]
    fn ram_dispatch_matches_step_for_every_opcode() {
        for model in [Model::M68020, Model::M68030, Model::M68040] {
            let mut initial = Cpu::new(model);
            initial.pc = BASE;
            initial.a = std::array::from_fn(|i| BASE + 32 + 8 * i as u32 + (i % 2) as u32);
            initial.d = [
                0, 1, 0x80000002, 0xffff0004, 0x8000, 0x7fff, 0xffffffff, 0x81,
            ];
            let mut io = NoIo;
            let mut pins = Pins::default();
            for op in 0..=u16::MAX {
                let mut ram = [0x83; 128];
                ram[..2].copy_from_slice(&op.to_be_bytes());
                ram[2..4].copy_from_slice(&0x2000u16.to_be_bytes());
                let mut copy = ram;
                let mut c = initial.clone();
                c.set_ccr(op & 31);
                let mut reference = c.clone();
                let (cost, n) = c.run_ram(&mut ram, BASE, &[], 0, 12);
                let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io).ram(BASE, &mut copy, 0);
                let clocks = if n == 0 { 0 } else { reference.step(&mut bus) };
                assert_eq!(
                    (cost, c.pc, c.d, c.a, c.sr()),
                    (
                        clocks,
                        reference.pc,
                        reference.d,
                        reference.a,
                        reference.sr()
                    ),
                    "opcode {op:04x}"
                );
                assert!(ram == copy, "opcode {op:04x}");
            }
        }
    }

    #[test]
    fn ram_sequences_match_step_across_slice_boundaries() {
        for words in [
            &[0x321f, 0x2241, 0x329f, 0x51cc, 0xfff8][..],
            &[0xbe86, 0x6702, 0x7800, 0x6002],
            &[0xbe85, 0x66fc],
            &[0x2032, 0x2000, 0xb187, 0x60f8],
            &[0x1216, 0x301e, 0x6ffa],
        ] {
            let (mut start, mut ram) = fixture(words);
            start.a[2] = BASE + 256;
            start.a[6] = 1;
            start.a[7] = BASE + 1024;
            start.d[1] = BASE;
            start.d[4] = 8;
            start.d[5] = 77;
            start.set_ccr(31);
            ram[256..400].fill(0x82);
            ram[1024..1104].as_chunks_mut::<4>().0.fill([2, 4, 0x80, 1]);
            let rom = [0x88; 256];
            for budget in 0..340 {
                let mut c = start.clone();
                let mut reference = start.clone();
                let mut copy = ram.clone();
                let mut actual = ram.clone();
                let (cost, n) = c.run_ram(&mut actual, BASE, &rom, 20, budget);
                let mut pins = Pins::default();
                let mut io = NoIo;
                let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io)
                    .rom(0, &rom, 20)
                    .ram(BASE, &mut copy, 0);
                let mut clocks = 0;
                for _ in 0..n {
                    clocks += reference.step(&mut bus) + std::mem::take(&mut bus.pins.waits);
                }
                assert!(cost <= budget);
                assert_eq!(
                    (cost, c.pc, c.d, c.a, c.sr()),
                    (
                        clocks,
                        reference.pc,
                        reference.d,
                        reference.a,
                        reference.sr()
                    ),
                    "{words:x?} {budget}"
                );
                assert!(actual == copy, "{words:x?} {budget}");
            }
        }
    }

    #[test]
    fn bulk_loops_match_individual_steps() {
        for model in [Model::M68020, Model::M68030, Model::M68040] {
            for (words, branch) in [
                (&[0x51cc, 0xfffe][..], 0),
                (&[0x4a98, 0x4a98, 0x51cc, 0xfffa], 4),
                (&[0x4258, 0x51cc, 0xfffc], 2),
                (&[0x20c3, 0x20c3, 0x51cc, 0xfffa], 4),
                (&[0x22d8, 0x51cc, 0xfffc], 2),
                (&[0x321f, 0x2241, 0x329f, 0x51cc, 0xfff8], 6),
                (&[0x1081, 0x5448, 0x1081, 0x5448, 0x51cc, 0xfff6], 8),
                (&[0x5344, 0x66fc], 2),
                (&[0x5584, 0x64fc], 2),
                (&[0x5344, 0x6afc], 2),
            ] {
                for budget in [64, 97, 4000] {
                    let (mut c, mut ram) = fixture(words);
                    c.model = model;
                    c.a[0] += 2;
                    c.a[1] = BASE + 512;
                    c.a[7] = BASE + 1024;
                    c.d[1] = BASE + 0x81;
                    c.d[3] = 0x80000007;
                    c.d[4] = 8;
                    c.set_ccr(31);
                    ram[256..400].fill(0x82);
                    ram[1024..1104].as_chunks_mut::<4>().0.fill([2, 4, 0x80, 1]);
                    let mut reference = c.clone();
                    let mut copy = ram.clone();
                    let mut pins = Pins::default();
                    let mut io = NoIo;
                    let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io).ram(BASE, &mut ram, 2);
                    let (cost, steps) =
                        counted::run(&mut c, &mut bus, BASE + branch, budget).expect("bulk loop");
                    assert!(cost <= budget);
                    if words[0] == 0x321f {
                        assert!(bus.text_written, "scatter must invalidate cached text");
                    }
                    let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io).ram(BASE, &mut copy, 2);
                    let mut clocks = 0;
                    for _ in 0..steps {
                        clocks += reference.step(&mut bus) + std::mem::take(&mut bus.pins.waits);
                    }
                    assert_eq!(
                        (cost, c.pc, c.d, c.a, c.sr()),
                        (
                            clocks,
                            reference.pc,
                            reference.d,
                            reference.a,
                            reference.sr()
                        ),
                        "{words:x?} {budget}"
                    );
                    assert!(ram == copy, "{words:x?} {budget}");
                }
            }
        }
    }

    #[test]
    fn bulk_writes_stay_in_one_bank_and_preserve_code() {
        let (mut cpu, mut ram) = fixture(&[0x4258, 0x51cc, 0xfffc]);
        let mut pins = Pins::default();
        let mut io = NoIo;
        let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io).ram(BASE, &mut ram, 0);
        cpu.d[4] = 5;
        for addr in [BASE, BASE + 2, BASE + 4096, BASE + 257] {
            cpu.a[0] = addr;
            assert_eq!(counted::run(&mut cpu, &mut bus, BASE + 2, 500), None);
        }
        cpu.a[0] = BASE + 4094;
        assert_eq!(
            counted::run(&mut cpu, &mut bus, BASE + 2, 500),
            Some((16, 2))
        );
        assert_eq!(cpu.d[4], 4);
        assert_eq!(cpu.a[0], BASE + 4096);
    }

    #[test]
    fn polling_loop_with_backward_subroutine_discovers_caller() {
        // MOVEQ #0,D0 / RTS followed by BSR back to MOVEQ / BEQ back to BSR.
        let rom = [0x70, 0, 0x4e, 0x75, 0x61, 0xfa, 0x67, 0xfc];
        let (mut cpu, mut ram) = fixture(&[]);
        cpu.pc = 4;
        let mut processor = Processor::M68k(Box::new(cpu));
        let mut pins = Pins::default();
        let mut io = NoIo;
        let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io)
            .rom(0, &rom, 0)
            .ram(BASE, &mut ram, 0);
        let mut cache = Cache {
            trace: None,
            cooldown: 0,
            counted: bus68k::NO_LOOP,
            ram_hot: false,
            region: None,
            region_failed: false,
            rom_page: Vec::new(),
            execute: |_, _, _, _| unreachable!(),
        };
        assert_eq!(cache.run(&mut processor, &mut bus, 72, true), (72, 12));
        let trace = cache.trace.expect("polling trace");
        assert_eq!((trace.pc, trace.steps, trace.clocks), (4, 4, 24));
    }

    #[test]
    fn whole_iterations_only_and_preserve_extend() {
        // MOVEQ #-1,D0, BRA back. Stub the platform call on the host.
        let (mut cpu, mut ram) = fixture(&[0x70ff, 0x60fc]);
        cpu.set_ccr(16);
        let mut processor = Processor::M68k(Box::new(cpu));
        let mut pins = Pins::default();
        let mut io = NoIo;
        let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io).ram(BASE, &mut ram, 0);
        let mut cache = Cache {
            trace: None,
            cooldown: 0,
            counted: bus68k::NO_LOOP,
            ram_hot: false,
            region: None,
            region_failed: false,
            rom_page: Vec::new(),
            execute: |_, d, _, n| {
                assert!(matches!(n, 7 | 9));
                d[0] = u32::MAX;
                Some(0)
            },
        };
        assert_eq!(cache.run(&mut processor, &mut bus, 81, true), (84, 21));
        assert!(cache.trace.is_some());
        assert_eq!(processor.pc(), BASE + 2);
        assert_eq!(processor.sr() & 31, 24);
        bus.pins.ipl = 3;
        assert_eq!(cache.run(&mut processor, &mut bus, 80, true), (80, 20));
        bus.pins.ipl = 0;
        bus.ram[1] = 0;
        assert_eq!(cache.run(&mut processor, &mut bus, 16, true), (16, 4));
        assert_eq!(processor.registers().0[0], 0);
    }
}
