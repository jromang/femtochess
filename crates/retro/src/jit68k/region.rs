//! Linked native code for zero-wait primary RAM. Every branch lands on a compiler label or returns to the CPU.
//! Data addresses are checked before any guest state is committed.
use super::{Bus68k, Cpu, eligible};
use crate::rv32::{Bounds, INSTALL, Image, Linked};
use std::sync::Arc;
pub(crate) mod classic;
use crate::rv32::compact;
mod display;
mod emit;

pub(super) const TEXT: usize = 0x4000;
const BANK: usize = 2 * TEXT;
pub(super) const GENIUS_RAM: u32 = 0x8000_0000;
const GENIUS_HASH: u32 = 0x4000_0000;
const GENIUS_ROM_WAIT: u32 = 20;

#[derive(Debug)]
pub(super) struct Region {
    base: u32,
    text: Box<[u8]>,
    native: Linked,
    ram_base: u32,
    rom: bool,
    hash: Option<(u32, usize)>,
    pub(super) cycles_only: bool,
}

fn pack(frame: &mut [u32; 23], pc: u32, left: u32, ccr: u16) {
    let sr = u32::from(ccr);
    // Pack N into CV on entry. NZ starts with just the zero test.
    frame[16..22].copy_from_slice(&[pc, left, 0, sr >> 4, (sr & 3) | ((sr & 8) << 28), (!sr) & 4]);
}
fn flags(frame: &[u32; 23]) -> u16 {
    ((frame[19] << 4)
        | (frame[20] & 3)
        | (((frame[21] ^ frame[20]) >> 28) & 8)
        | if frame[21] == 0 { 4 } else { 0 }) as u16
}
impl Region {
    // The V9 copies the same search routines as the V7 to the first
    // 16 KiB of fast RAM. It also calls the same hot ROM pages.
    fn elite_v9(cpu: &Cpu, bus: &Bus68k<'_>) -> bool {
        cpu.model == m68k::Model::M68030
            && bus.ram_base == 0x0080_0000
            && bus.ram.len() == BANK
            && bus.rom.len() == 0x20000
    }

    pub(super) fn window(cpu: &Cpu, bus: &Bus68k<'_>) -> Option<std::ops::Range<usize>> {
        if bus.ram_wait != 0 || INSTALL.get().is_none() {
            return None;
        }
        bus.ram_base.checked_add(bus.ram.len() as u32)?;
        match (cpu.model, bus.ram.len()) {
            (m68k::Model::M68020 | m68k::Model::M68040, BANK) => Some(0..TEXT),
            _ if Self::elite_v9(cpu, bus) => Some(0..TEXT),
            // The 32-bit modules and Berlin Professional copy the search
            // routines to the same offset in their respective 1 MiB banks.
            // Keep the low work area and stack writable.
            (m68k::Model::M68020, 0x100000)
                if matches!(bus.ram_base, 0x0040_0000 | 0x4000_0000) =>
            {
                Some(0xe4000..0xec000)
            }
            (m68k::Model::M68030, 0x40000) if bus.ram_base == 0 => Some(0x4000..0xc000),
            // Genius copies the program into the upper half of the
            // 256 KiB primary bank. Start one page later than on the
            // tournament boards to include London's evaluation routine.
            // The low ROM retains its wait states.
            (m68k::Model::M68030, 0x40000) if bus.ram_base == GENIUS_RAM => Some(0x25000..0x2d000),
            _ => None,
        }
    }

    pub(super) fn compile(
        bus: &Bus68k<'_>,
        window: std::ops::Range<usize>,
        anchor: Option<u32>,
    ) -> Option<Arc<Self>> {
        let base = bus.ram_base + window.start as u32;
        let text = &bus.ram[window];
        Self::publish(text, base, bus, anchor)
    }

    fn publish(text: &[u8], base: u32, bus: &Bus68k<'_>, anchor: Option<u32>) -> Option<Arc<Self>> {
        let rom_bytes = Self::rom_bytes(bus);
        let rom = rom_bytes != 0;
        let hash = if anchor.is_some() {
            Some((emit::HASH_BASE, emit::HASH_BYTES))
        } else if bus.ram_base == GENIUS_RAM && text.len() == BANK {
            bus.span(GENIUS_HASH)
                .filter(|(bank, wait)| bank.len() == 0x80000 && *wait == 0)
                .map(|(bank, _)| (GENIUS_HASH, bank.len()))
        } else if bus.ram_base == 0 && text.len() == BANK {
            bus.span(emit::TM_HASH_BASE)
                .filter(|(bank, _)| matches!(bank.len(), 0x20_0000 | 0x80_0000))
                .map(|(bank, _)| (emit::TM_HASH_BASE, bank.len()))
        } else {
            None
        };
        let window_bytes = hash.map_or(0, |(_, len)| len);
        let (words, seed) =
            emit::compile(text, base, bus.ram_base, rom, anchor, window_bytes, None)?;
        let native = Image(
            words,
            Bounds {
                text: text.len() as u32,
                bank: bus.ram.len(),
                rom_bytes,
                window_bytes,
                cpu: "68k",
            },
            seed,
        );
        #[cfg(all(feature = "rv32-bench", target_os = "linux"))]
        let native = native.with_guest(text, base, anchor);
        let native = native.publish()?;
        Some(Arc::new(Self {
            base,
            text: text.into(),
            native,
            hash,
            cycles_only: anchor.is_some(),
            ram_base: bus.ram_base,
            rom,
        }))
    }

    fn direct_rom(bus: &Bus68k<'_>) -> bool {
        bus.rom_wait == 0 && bus.rom.len() >= 0x20000 && bus.rom.as_ptr().addr() & 3 == 0
    }

    fn rom_bytes(bus: &Bus68k<'_>) -> usize {
        if bus.ram_base == GENIUS_RAM && bus.ram.len() == 0x40000 {
            if bus.rom_wait == GENIUS_ROM_WAIT
                && bus.rom.len() == 0x40000
                && bus.rom.as_ptr().addr() & 3 == 0
            {
                return 0x40000;
            }
        } else if Self::direct_rom(bus) {
            return 0x20000;
        }
        0
    }

    pub(super) fn valid(&self, bus: &Bus68k<'_>) -> bool {
        // The RV32 libc byte comparison dominates short slices. Check
        // eight aligned words per iteration, with no hash collisions.
        if self.ram_base != bus.ram_base || self.rom && Self::rom_bytes(bus) == 0 {
            return false;
        }
        let offset = self.base.wrapping_sub(bus.ram_base) as usize;
        let Some(current) = bus.ram.get(offset..).and_then(|b| b.get(..self.text.len())) else {
            return false;
        };
        unchanged(&self.text, current)
    }

    pub(super) fn run(
        &self,
        cpu: &mut Cpu,
        bus: &mut Bus68k<'_>,
        mut clocks: u32,
        budget: u32,
        trace: Option<u32>,
        rom: &mut Vec<Arc<Self>>,
    ) -> (u32, u32) {
        let mut steps = 0;
        let mut misses = 0;
        let mut recent = [u32::MAX; 4];
        let mut repeat = 0;
        let mut index = 0;
        bus.text_written = false;
        let mut rom_checked = 0u32;
        let mut probed = false;
        let link_rom = bus.ram.len() == BANK
            && (cpu.model == m68k::Model::M68020 || self.cycles_only || Self::elite_v9(cpu, bus))
            && Self::direct_rom(bus);
        while clocks < budget && misses < 1024 && Some(cpu.pc) != trace {
            bus.pins.elapsed = clocks;
            cpu.ipl = bus.pins.ipl;
            let mut active = self;
            if link_rom && (cpu.pc as usize) < bus.rom.len() {
                // Compile busy ROM pages alongside the RAM region. Keep
                // the same guarded data window, with a different code base.
                let page = cpu.pc & !4095;
                let start = page as usize;
                if let Some(text) = bus.rom.get(start..start + 4096) {
                    // Long ROM scans on the 040 return to RAM before
                    // reaching the 020's fallback threshold.
                    let threshold = if self.cycles_only { 128 } else { 1023 };
                    if misses == threshold
                        && page != 0
                        && trace.is_none()
                        && rom.len() < 4
                        && !rom.iter().any(|r| r.base == page)
                        && let Some(r) = Self::publish(text, page, bus, None)
                    {
                        rom_checked |= 1 << rom.len();
                        rom.push(r);
                    }
                    if let Some((i, r)) = rom
                        .iter()
                        .enumerate()
                        .find(|(_, r)| r.base == page && r.ram_base == bus.ram_base)
                        && (rom_checked & (1 << i) != 0 || *r.text == *text)
                    {
                        active = r;
                        rom_checked |= 1 << i;
                    }
                }
            }
            let pc = cpu.pc.wrapping_sub(active.base);
            let entered = pc < active.text.len() as u32 && eligible(cpu, bus);
            if entered {
                let left = (budget - clocks).min(0x4000_0000);
                let (cost, n) = active.enter(cpu, bus, pc, left);
                #[cfg(feature = "bench-waits")]
                crate::follow::linked_entry(cost < left);
                steps += n;
                clocks += cost;
                if clocks >= budget {
                    break;
                }
                // A rejected store may start a display scan or a counted
                // loop targeting a second RAM bank. Both paths validate
                // the instructions and range before the first write.
                let at = cpu.pc.wrapping_sub(self.base) as usize;
                if let Some(code) = self.text.get(at..)
                    && let Some(run) = display::flat(code, cpu, bus, clocks, budget)
                {
                    #[cfg(feature = "rv32-bench")]
                    active.native.redirected();
                    cpu.pc += run.advance;
                    cpu.set_ccr(run.ccr);
                    clocks += run.cost;
                    steps += run.steps;
                    continue;
                }
                if self.text.len() > TEXT
                    && self
                        .text
                        .get(at..at.saturating_add(2))
                        .is_some_and(|b| b[0] & 0xf1 == 0x10 && b[1] & 0xf8 == 0x80)
                    && let Some((cost, n)) =
                        super::counted::run(cpu, bus, cpu.pc.wrapping_add(16), budget - clocks)
                {
                    #[cfg(feature = "rv32-bench")]
                    active.native.redirected();
                    clocks += cost;
                    steps += n;
                    if bus.text_written && !self.valid(bus) {
                        break;
                    }
                    continue;
                }
                // Yield repeated short exits to trace discovery, which
                // also handles calls to polling routines outside this bank.
                if (if active.cycles_only {
                    cost < 128
                } else if self.ram_base == GENIUS_RAM {
                    // The Genius idle loop calls two routines outside
                    // the image and has a longer in-region path.
                    n < 24
                } else {
                    n < 16
                }) && recent.contains(&cpu.pc)
                {
                    repeat += 1;
                    if repeat >= 8 {
                        #[cfg(feature = "rv32-bench")]
                        active.native.redirected();
                        break;
                    }
                } else {
                    repeat = 0;
                }
                recent[index] = cpu.pc;
                index = (index + 1) & 3;
                if cost > 0 {
                    misses = 0
                }
            }
            bus.pins.elapsed = clocks;
            if !probed
                && misses >= 32
                && bus.ram.len() == BANK
                && bus
                    .rom
                    .get(cpu.pc as usize..)
                    .is_some_and(|b| matches!(b, [0x4e, 0x40..=0x4f, ..]))
            {
                probed = true;
                if let Some((cost, n)) = super::idle::fold(cpu, bus, budget - clocks) {
                    #[cfg(feature = "rv32-bench")]
                    if entered {
                        active.native.redirected();
                    }
                    clocks += cost;
                    steps += n;
                    continue;
                }
            }
            let branch = cpu.pc;
            clocks += cpu.step(bus) + std::mem::take(&mut bus.pins.waits);
            #[cfg(feature = "bench-waits")]
            crate::follow::linked_step();
            steps += 1;
            if bus.text_written {
                break;
            }
            // The boot ROM clears large memory banks between RAM calls.
            // Revalidate the bank before reentering any linked code after
            // a bulk operation, which bypasses the normal bus write path.
            if clocks < budget
                && cpu.pc < bus.ram_base
                && branch.wrapping_sub(cpu.pc) <= 64
                && eligible(cpu, bus)
                && let Some((cost, n)) = super::counted::run(cpu, bus, branch, budget - clocks)
            {
                clocks += cost;
                steps += n;
                if bus.text_written {
                    if !self.valid(bus) {
                        break;
                    }
                    bus.text_written = false;
                }
                misses = 0;
            }
            misses += 1;
        }
        (clocks, steps)
    }

    fn enter(&self, cpu: &mut Cpu, bus: &mut Bus68k<'_>, pc: u32, left: u32) -> (u32, u32) {
        let mut frame = [0u32; 23];
        frame[..8].copy_from_slice(&cpu.d);
        frame[8..16].copy_from_slice(&cpu.a);
        pack(&mut frame, pc, left, u16::from(cpu.ccr()));
        #[cfg(feature = "m68k-jit-check")]
        let saved = (cpu.clone(), bus.ram.to_vec());
        // SAFETY: linear, aligned bank, matching immutable text, even
        // PC inside the table and interrupts checked on every entry.
        let rom = bus.rom;
        let (ram, hash) = if let Some((base, len)) = self.hash {
            let (ram, bank) = bus.banks(base, len);
            (ram, bank.filter(|b| b.as_ptr().addr() & 3 == 0))
        } else {
            (&mut *bus.ram, None)
        };
        #[cfg(feature = "m68k-jit-check")]
        let mut shadow = self
            .hash
            .zip(hash.as_deref())
            .map(|((base, _), ram)| (base, ram.to_vec()));
        self.native.enter(&mut frame, ram, rom, hash);
        let n = frame[18];
        let cost = left.wrapping_sub(frame[17]);
        cpu.d.copy_from_slice(&frame[..8]);
        cpu.a.copy_from_slice(&frame[8..16]);
        cpu.pc = self.base.wrapping_add(frame[16]);
        cpu.set_ccr(flags(&frame));
        #[cfg(feature = "m68k-jit-check")]
        {
            let reference = super::check::replay_with_bank(
                saved.0,
                saved.1,
                bus,
                n,
                cost,
                shadow
                    .as_mut()
                    .map(|(base, data)| (*base, data.as_mut_slice())),
            );
            if let Some((base, shadow)) = shadow {
                let (_, actual) = bus.banks(base, shadow.len());
                assert!(
                    unchanged(&shadow, actual.expect("mapped hash bank")),
                    "hash mismatch at {pc:x}"
                );
            }
            super::check::compare(reference, cpu, bus.ram);
        }
        (cost, n)
    }
}

#[cfg(any(feature = "board-bench", feature = "m68k-jit-check"))]
use copy_test::NoIo;
#[cfg(any(feature = "board-bench", feature = "m68k-jit-check"))]
mod copy_test {
    use crate::bus68k::{Io68k, Pins};
    use m68k::Size;
    pub(super) struct NoIo;
    impl Io68k for NoIo {
        fn read(&mut self, _: &mut Pins, _: u32, _: Size) -> u32 {
            unreachable!()
        }
        fn write(&mut self, _: &mut Pins, _: u32, _: Size, _: u32) {
            unreachable!()
        }
    }
}

/// Run a synthetic counted copy through the installed backend. This also
/// exercises the actual Xespv opcodes on a P4 before timing the games.
#[cfg(any(feature = "board-bench", feature = "m68k-jit-check"))]
pub fn check_copy() {
    const BASE: u32 = 0x101_8000;
    let mut bank = crate::eag68k::FastRam::new();
    let ram = bank.bytes();
    ram[..TEXT].fill(0xff);
    ram[..2].copy_from_slice(&[0x74, 3]); // MOVEQ #3,D2
    for op in ram[2..34].as_chunks_mut::<2>().0 {
        op.copy_from_slice(&[0x22, 0xd8]); // MOVE.L (A0)+,(A1)+
    }
    ram[34..38].copy_from_slice(&[0x51, 0xca, 0xff, 0xde]); // DBRA D2
    let anchor = BASE + 0x4ce0;
    let rom = vec![0u32; 0x8000];
    let region = {
        let mut pins = crate::bus68k::Pins::default();
        let mut io = NoIo;
        let bus = Bus68k::new(u32::MAX, &mut pins, &mut io)
            .rom(0, bytemuck::cast_slice(&rom), 0)
            .ram(BASE, ram, 0);
        Region::compile(&bus, 0..TEXT, Some(anchor)).expect("copy region")
    };
    for (src, dst, left) in [
        (0x4400, 0x4600, 796),
        (0x4400, 0x4600, 797),
        (0x4410, 0x4600, 804),
        (0x4500, 0x4400, 804),
        (0x4400, 0x4500, 804),
        (0x4400, 0x4400, 804),
        (0x4400, 0x4410, 804),
        (0x4410, 0x4400, 804),
        (0x4400, 0x4404, 804),
        (0x4404, 0x4400, 804),
        (0x4400, 0x4408, 804),
        (0x4400, 0x7f00, 804),
        (0x4400, 0x7f04, 804),
    ] {
        for (i, b) in ram[TEXT..].iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(73) ^ (i >> 8) as u8;
        }
        if dst == 0x7f00 {
            ram[src + 252..src + 256].fill(0);
        }
        let mut expected = ram.to_vec();
        let mut frame = [0; 23];
        frame[2] = 0xdead_beef;
        frame[8] = BASE + src as u32;
        frame[9] = BASE + dst as u32;
        frame[13] = anchor;
        pack(&mut frame, 0, left, 0x1f);
        let mut registers = frame;
        let mut ccr = 0x1f;
        if left > 796 && dst + 256 <= BANK {
            for i in (0..256).step_by(4) {
                expected.copy_within(src + i..src + i + 4, dst + i);
            }
            registers[2] = 65535;
            registers[8] += 256;
            registers[9] += 256;
            registers[16] = 38;
            registers[17] = left.wrapping_sub(804);
            let last = &expected[dst + 252..dst + 256];
            ccr = 16
                | if last == [0; 4] {
                    4
                } else {
                    u16::from(last[0] >> 7) << 3
                };
        }
        region
            .native
            .enter(&mut frame, ram, bytemuck::cast_slice(&rom), None);
        assert_eq!(frame[..18], registers[..18], "registers {src:x} {dst:x}");
        assert!(ram == expected, "copy {src:x} {dst:x}");
        assert_eq!(flags(&frame), ccr, "flags {src:x} {dst:x}");
    }
}

/// Exercise the installed RV32 backend on every opcode word with a single
/// instruction budget. The normal differential checker also verifies that
/// rejected forms return without changing any state.
#[cfg(feature = "m68k-jit-check")]
pub fn check_regions() -> usize {
    check_copy();
    use crate::bus68k::Pins;
    use m68k::Model;
    const BASE: u32 = 0x80000000;
    let mut ram = vec![0x83u8; BANK];
    let mut pins = Pins::default();
    let mut io = NoIo;
    let mut supported = 0;
    for root in (0..65536).step_by(TEXT / 8) {
        for (i, chunk) in ram[..TEXT].as_chunks_mut::<8>().0.iter_mut().enumerate() {
            let op = (root + i) as u16;
            chunk[..2].copy_from_slice(&op.to_be_bytes());
            chunk[2..].copy_from_slice(&[0x00, 0x04, 0, 0x08, 0x4e, 0x71]);
        }
        let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io).ram(BASE, &mut ram, 0);
        let region = Region::compile(&bus, 0..TEXT, None).expect("executable mapping");
        for i in 0..TEXT / 8 {
            let op = (root + i) as u32;
            let mut cpu = Cpu::new(Model::M68040);
            let pc = (8 * i) as u32;
            cpu.pc = BASE + pc;
            cpu.d = [
                0x0000_0004,
                0xffffffff,
                0x7fff,
                0x8000,
                0x7fffffff,
                0x80000000,
                0x7f,
                0x80,
            ];
            cpu.a = std::array::from_fn(|r| BASE + 0x5000 + 64 * r as u32);
            cpu.set_ccr(op as u16);
            let (_, n) = region.enter(&mut cpu, &mut bus, pc, 1);
            assert!(n <= 1);
            supported += n as usize;
        }
    }
    // Dynamic bit number aliases its destination. Include modulo-32
    // wraparound, bit 31 and the signed overflow case for NEG.L.
    ram.fill(0xff);
    let ops = [0x0100u16, 0x0140, 0x0180, 0x01c0, 0x08c0, 0x4480, 0x4680];
    for (entry, op) in ram.as_chunks_mut::<8>().0.iter_mut().zip(ops) {
        entry[..2].copy_from_slice(&op.to_be_bytes());
        if op == 0x08c0 {
            entry[2..4].copy_from_slice(&63u16.to_be_bytes());
        }
    }
    let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io).ram(BASE, &mut ram, 0);
    let region = Region::compile(&bus, 0..TEXT, None).expect("bit and unary operations");
    for pc in (0..ops.len() as u32 * 8).step_by(8) {
        for input in [0, 1, 31, 32, 0x80000000, 0x8000001f, 0xffffffff] {
            let mut cpu = Cpu::new(Model::M68040);
            cpu.pc = BASE + pc;
            cpu.d[0] = input;
            cpu.set_ccr(0x1f);
            assert_eq!(region.enter(&mut cpu, &mut bus, pc, 1).1, 1);
        }
    }
    // A real ROM mapping also enables straight-line grouping. Exercise
    // both the deadline and a mid-block write rejected by the text guard.
    // MOVEQ #1,D0 / ADDQ.L #1,D0 / MOVE.B D0,(A0) / unsupported
    ram.fill(0xff);
    ram[..6].copy_from_slice(&[0x70, 1, 0x52, 0x80, 0x10, 0x80]);
    let rom = vec![0u32; 0x8000];
    let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io)
        .rom(0, bytemuck::cast_slice(&rom), 0)
        .ram(BASE, &mut ram, 0);
    let region = Region::compile(&bus, 0..TEXT, None).expect("grouped mapping");
    for (left, offset, expected) in [(8, TEXT, (0, 0)), (9, 4, (8, 2)), (9, TEXT, (16, 3))] {
        let mut cpu = Cpu::new(Model::M68040);
        cpu.pc = BASE;
        cpu.a[0] = BASE + offset as u32;
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, left), expected);
    }
    assert_eq!(bus.ram[TEXT], 2);
    // MOVE.L 4(A6),8(A5) / MOVEA.L D0,A5. The latter must leave
    // native code before modifying the guarded data base.
    bus.ram[..8].copy_from_slice(&[0x2b, 0x6e, 0, 4, 0, 8, 0x2a, 0x40]);
    let anchor = BASE + 0x5100;
    let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("guarded frame mapping");
    for (a5, a6, steps) in [
        (anchor, BASE + 0x4000, 1),
        (anchor + 4, BASE + 0x4000, 0),
        (anchor, BASE + 0x2000, 0),
        (anchor, BASE + 0x4002, 0),
        (anchor, BASE + 0x6000, 0),
    ] {
        let mut cpu = Cpu::new(Model::M68040);
        cpu.pc = BASE;
        cpu.a[5] = a5;
        cpu.a[6] = a6;
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, 100).1, steps);
        assert_eq!(cpu.a[5], a5);
    }
    // MOVEQ #-1,D0 / MOVE.B (A1,D2.W),D1 / TST.B (A2,D2.W).
    // Two probes must rejoin their own loads. An unmapped byte refunds
    // the remaining clocks and preserves the previous instruction's flags.
    bus.ram[..10].copy_from_slice(&[0x70, 0xff, 0x12, 0x31, 0x20, 0, 0x4a, 0x32, 0x20, 0]);
    bus.ram[BANK - 1] = 0x80;
    let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("indexed probes");
    let last = BASE + BANK as u32 - 1;
    for (a, b, steps, value, flags) in [
        (last, 0x1ffff, 3, 0x80, 4),
        (0, last, 3, 0, 8),
        (0x1ffff, last + 1, 2, 0, 4),
        (0x20000, last, 1, 0x55, 8),
    ] {
        let mut cpu = Cpu::new(Model::M68040);
        cpu.pc = BASE;
        cpu.a[5] = anchor;
        cpu.a[1] = a + 1;
        cpu.a[2] = b + 1;
        cpu.d[1] = 0x1234_5655;
        cpu.d[2] = 0xffff;
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, 100).1, steps);
        assert_eq!(cpu.d[1], 0x1234_5600 | value);
        assert_eq!(cpu.ccr() & 15, flags);
    }
    // MOVEQ #mask,D1 / AND D0,D1. An independent entry at AND uses
    // the actual D1 instead. Include the two partial-register widths.
    bus.ram[..10].fill(0xff);
    let mut at = 0;
    for mask in [0, 0x10, 0x7f, 0x80, 0x88, 0xff] {
        for src in [0, 0x40, 0x80, 0x11] {
            bus.ram[at..at + 4].copy_from_slice(&[0x72, mask, 0xc2, src]);
            at += 6;
        }
    }
    let masks = at as u32;
    // ADD.W and SUB.B followed by a guarded load or a two-guard
    // memory copy. A failing store can see V after the source load.
    for op in [0xd240u16, 0x9200] {
        for next in [0x1411u16, 0x1491] {
            bus.ram[at..at + 2].copy_from_slice(&op.to_be_bytes());
            bus.ram[at + 2..at + 4].copy_from_slice(&next.to_be_bytes());
            at += 6;
        }
    }
    let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("mask and arithmetic guards");
    for pc in (0..at as u32).step_by(6) {
        for value in [0, 1, 0x7f, 0x80, 0x7fff, 0x8000, 0xffff] {
            for (load, store) in [
                (last, BASE + 0x4400),
                (last + 1, BASE + 0x4400),
                (last, BASE),
            ] {
                let mut cpu = Cpu::new(Model::M68040);
                cpu.pc = BASE + pc;
                cpu.a[5] = anchor;
                cpu.a[1] = load;
                cpu.a[2] = store;
                cpu.d[0] = if pc < masks { 0xabcd0000 | value } else { 1 };
                cpu.d[1] = 0x56780000 | value;
                cpu.set_ccr(0x1f);
                let reads = bus.ram[pc as usize + 3] & 63 == 0x11;
                let writes = bus.ram[pc as usize + 3] == 0x91;
                let miss = (reads && load > last) || (writes && store == BASE);
                let mut direct = cpu.clone();
                assert_eq!(
                    region.enter(&mut cpu, &mut bus, pc, 100).1,
                    if miss { 1 } else { 2 }
                );
                if pc < masks && !reads {
                    direct.pc += 2;
                    assert_eq!(region.enter(&mut direct, &mut bus, pc + 2, 100).1, 1);
                }
            }
        }
    }
    bus.ram[..at].fill(0xff);
    // Test signed immediates on both sides of the RV32 encoding limit.
    // Each entry ends at an unsupported instruction so the checker sees
    // every flag, including the original X on a compare.
    let mut at = 0;
    for op in [0x0400u16, 0x0600, 0x0c00, 0x0440, 0x0640, 0x0c40] {
        for value in [0x7fu16, 0x80, 0xff, 0x7ff, 0x800, 0xf800, 0xf801, 0xffff] {
            bus.ram[at..at + 2].copy_from_slice(&op.to_be_bytes());
            bus.ram[at + 2..at + 4].copy_from_slice(&value.to_be_bytes());
            bus.ram[at + 4..at + 6].fill(0xff);
            at += 6;
        }
    }
    let long_start = at;
    for op in [0x0480u16, 0x0680, 0x0c80] {
        for value in [-2049i32, -2048, -2047, -1, 0, 1, 2047, 2048, i32::MIN] {
            bus.ram[at..at + 2].copy_from_slice(&op.to_be_bytes());
            bus.ram[at + 2..at + 6].copy_from_slice(&value.to_be_bytes());
            bus.ram[at + 6..at + 8].fill(0xff);
            at += 8;
        }
    }
    let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("signed literals");
    for pc in (long_start as u32..at as u32).step_by(8) {
        for input in [0, 1, 0xffffffff, 0x7fffffff, 0x80000000] {
            let mut cpu = Cpu::new(Model::M68040);
            cpu.pc = BASE + pc;
            cpu.a[5] = anchor;
            cpu.d[0] = input;
            cpu.set_ccr(0x1f);
            assert_eq!(region.enter(&mut cpu, &mut bus, pc, 100), (12, 1));
        }
    }
    for pc in (0..long_start as u32).step_by(6) {
        for input in [0, 1, 0x7f, 0x80, 0xff, 0x7fff, 0x8000, 0xffff] {
            let mut cpu = Cpu::new(Model::M68040);
            cpu.pc = BASE + pc;
            cpu.a[5] = anchor;
            cpu.d[0] = 0xabcd0000 | input;
            cpu.set_ccr((input & 31) as u16);
            assert_eq!(region.enter(&mut cpu, &mut bus, pc, 100), (8, 1));
        }
    }
    bus.ram[..at].fill(0xff);
    // MOVE.W / MOVE.L (A0)+,(A1)+. A rejected destination must leave
    // both address registers and the original condition codes untouched.
    for op in [0x32u8, 0x22] {
        bus.ram[..2].copy_from_slice(&[op, 0xd8]);
        let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("byte order");
        for value in [0u32, 0x80000001, 0x7fffffff, 0x00008000] {
            for dest in [4, 0x4400, 0x4404] {
                bus.ram[0x4400..0x4404].copy_from_slice(&value.to_be_bytes());
                let mut cpu = Cpu::new(Model::M68040);
                cpu.pc = BASE;
                cpu.a[5] = anchor;
                cpu.a[0] = BASE + 0x4400;
                cpu.a[1] = BASE + dest;
                cpu.set_ccr(0x1f);
                let expected = if dest == 4 { (0, 0) } else { (12, 1) };
                assert_eq!(region.enter(&mut cpu, &mut bus, 0, 100), expected);
            }
        }
    }
    // MOVE.W, ADD.W, SUB.W from both ends of the A5 data page.
    // Check carry, borrow, high-half preservation and independent entries.
    bus.ram[..14].copy_from_slice(&[
        0x34, 0x2d, 0xff, 0, 0xd4, 0x6d, 0, 2, 0x94, 0x6d, 0x0e, 0xfe, 0xff, 0xff,
    ]);
    let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("word sum");
    for (a, b, c) in [(0xffffu16, 1u16, 1u16), (0x7fff, 1, 0x8001), (0, 0, 0)] {
        for (off, value) in [(0x5000, a), (0x5102, b), (0x5ffe, c)] {
            bus.ram[off..off + 2].copy_from_slice(&value.to_be_bytes());
        }
        for (pc, left, steps) in [(0, 35, 0), (0, 36, 3), (4, 24, 2), (8, 12, 1)] {
            let mut cpu = Cpu::new(Model::M68040);
            cpu.pc = BASE + pc;
            cpu.a[5] = anchor;
            cpu.d[2] = 0xdead_beef;
            cpu.set_ccr(0x1f);
            assert_eq!(
                region.enter(&mut cpu, &mut bus, pc, left),
                (12 * steps, steps)
            );
            assert_eq!(cpu.d[2] >> 16, 0xdead);
        }
    }
    bus.ram[..14].fill(0xff);
    // MOVEQ #1,D2 / two MOVE.L (A0)+,(A1)+ / DBRA D2,back.
    // Two laps cost 68 clocks. The last DBRA must start before the
    // deadline. Include forward overlap, a text write and both bank ends.
    bus.ram[..12].copy_from_slice(&[
        0x74, 1, 0x22, 0xd8, 0x22, 0xd8, 0x51, 0xca, 0xff, 0xfa, 0xff, 0xff,
    ]);
    let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("copy loop");
    for (src, dst, left, expected) in [
        (0x4400, 0x4404, 60, (0, 0)),
        (0x4400, 0x4404, 61, (68, 7)),
        (0x4404, 0x4400, 68, (68, 7)),
        (0x4400, 0x7ff0, 100, (68, 7)),
        (0x4400, 0x7ff4, 100, (0, 0)),
        (0x7ff4, 0x4400, 100, (0, 0)),
        (0x4402, 0x4400, 100, (0, 0)),
        (0x4400, 0x3ffc, 100, (0, 0)),
    ] {
        for (i, b) in bus.ram[0x4400..0x4420].iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(73);
        }
        let mut cpu = Cpu::new(Model::M68040);
        cpu.pc = BASE;
        cpu.a[5] = anchor;
        cpu.a[0] = BASE + src;
        cpu.a[1] = BASE + dst;
        cpu.d[2] = 0xdead_beef;
        cpu.set_ccr(0x1f);
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, left), expected);
    }
    // CMP, CMPA, CMPI and TST followed by every conditional branch.
    // Both paths stop at an unsupported instruction so replay compares
    // the PC and every flag. Also enter Bcc without its producer.
    let mut at = 0;
    for op in [
        0xb001u16, 0xb041, 0xb081, 0xb03c, 0xb0c1, 0x0c00, 0x0c40, 0x4a00, 0xb05e,
    ] {
        for cc in 2..16 {
            let slot = &mut bus.ram[at..at + 12];
            slot.fill(0xff);
            slot[..2].copy_from_slice(&op.to_be_bytes());
            let pos = if matches!(op, 0xb03c | 0x0c00 | 0x0c40) {
                slot[2..4].copy_from_slice(&[0, 0x80]);
                4
            } else {
                2
            };
            slot[pos..pos + 2].copy_from_slice(&[0x60 | cc, 2]);
            at += 12;
        }
    }
    let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("compare and branch");
    for start in (0..at).step_by(12) {
        let bcc = if bus.ram[start + 2] == 0 { 4 } else { 2 };
        for (lhs, rhs) in [
            (0, 0),
            (0x80, 0x7f),
            (0x7fff, 0x8000),
            (0x80000000, 1),
            (0x7fffffff, u32::MAX),
            (u32::MAX, 0),
        ] {
            for offset in [0, bcc] {
                let pc = (start + offset) as u32;
                let mut cpu = Cpu::new(Model::M68040);
                cpu.pc = BASE + pc;
                cpu.a[5] = anchor;
                cpu.a[6] = BASE + 0x4000;
                cpu.a[0] = lhs;
                cpu.d[0] = lhs;
                cpu.d[1] = rhs;
                cpu.set_ccr(0x1f);
                let steps = region.enter(&mut cpu, &mut bus, pc, 100).1;
                assert_eq!(steps, if offset == 0 { 2 } else { 1 }, "pc={pc:x}");
            }
        }
    }
    bus.ram[..at].fill(0xff);
    // Cross multiple batches of cold exits. TST.B (A1) / BEQ.S back
    // falls through on a nonzero byte. Every 32nd slot jumps over data.
    // Replay a deadline at each slot, including both sides of each jump.
    for (i, slot) in bus.ram[..1024]
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        *slot = if i % 32 == 31 {
            [0x60, 2, 0xff, 0xff]
        } else {
            [0x4a, 0x11, 0x67, 0xfc]
        };
    }
    bus.ram[TEXT] = 1;
    let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("linked guard batches");
    for count in 0..=256 {
        let mut cpu = Cpu::new(Model::M68040);
        cpu.pc = BASE;
        cpu.a[1] = BASE + TEXT as u32;
        cpu.a[5] = anchor;
        let clocks = 12 * count - 8 * (count / 32);
        let steps = 2 * count - count / 32;
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, clocks), (clocks, steps));
        assert_eq!(cpu.pc, BASE + 4 * count);
    }
    bus.ram[..1024].fill(0xff);
    // ADD.W/SUB.W D0,D1 followed by DBRA D2. Replay both sides of
    // a lap boundary, preserving the high words and the final X flag.
    // The last two variants alias the counter or the source.
    for op in [0xd240_u16, 0x9240, 0xd242, 0xd241] {
        bus.ram[..2].copy_from_slice(&op.to_be_bytes());
        bus.ram[2..8].copy_from_slice(&[0x51, 0xca, 0xff, 0xfc, 0xff, 0xff]);
        let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("DBRA mapping");
        for count in [0, 1, 7, 0xffff] {
            for left in [3, 4, 5, 12, 15, 16, 17, 100, 1024] {
                let mut cpu = Cpu::new(Model::M68040);
                cpu.pc = BASE;
                cpu.a[5] = anchor;
                cpu.d[..3].copy_from_slice(&[0xffff_8001, 0x1234_7ffe, 0xabcd_0000 | count]);
                let (_, steps) = region.enter(&mut cpu, &mut bus, 0, left);
                if left >= 12 {
                    assert!(steps >= 2);
                }
            }
        }
    }
    // MOVEQ #-1,D0 / MOVE.W D0,(A0) / MOVE.W (A0),D1.
    // The failed store must recover MOVEQ flags and refund its clocks.
    // The final aligned word fits, the next address is outside the bank.
    bus.ram[..8].copy_from_slice(&[0x70, 0xff, 0x30, 0x80, 0x32, 0x10, 0xff, 0xff]);
    let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("secondary bank");
    let mut cpu = Cpu::new(Model::M68040);
    cpu.pc = BASE;
    cpu.a[5] = anchor;
    cpu.a[0] = emit::HASH_BASE;
    assert_eq!(region.enter(&mut cpu, &mut bus, 0, 100), (4, 1));
    assert_eq!(cpu.ccr() & 15, 8);
    let mut extra = vec![0u32; emit::HASH_BYTES / 4];
    let mut bus = bus.ram(emit::HASH_BASE, bytemuck::cast_slice_mut(&mut extra), 0);
    for (offset, budget, expected) in [
        (0, 19, (0, 0)),
        (0, 20, (20, 3)),
        (emit::HASH_BYTES - 2, 100, (20, 3)),
        (1, 100, (4, 1)),
        (emit::HASH_BYTES, 100, (4, 1)),
    ] {
        cpu.pc = BASE;
        cpu.a[0] = emit::HASH_BASE + offset as u32;
        cpu.set_ccr(0x17);
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, budget), expected);
        assert_eq!(cpu.ccr(), if expected.1 == 0 { 0x17 } else { 0x18 });
    }
    // MOVEA.L D0,A6 / MOVE.B 4(A6),D1 must revalidate the new frame.
    bus.ram[..8].copy_from_slice(&[0x2c, 0x40, 0x12, 0x2e, 0, 4, 0xff, 0xff]);
    let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("frame reload");
    for (old, new, n) in [(0x4100, 0x100, 1), (0x100, 0x4100, 2)] {
        cpu.pc = BASE;
        cpu.a[6] = BASE + old;
        cpu.d[0] = BASE + new;
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, 100).1, n);
    }
    // BTST #31,D0 / BTST D2,D1 / BMI.S +2. The two tests replace
    // Z independently of N. Keep carry and overflow through both.
    bus.ram[..12].copy_from_slice(&[
        0x08, 0x00, 0, 31, 0x05, 0x01, 0x6b, 0x02, 0xff, 0xff, 0xff, 0xff,
    ]);
    let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("bit test flags");
    for flags in 0..32 {
        cpu.pc = BASE;
        cpu.d[0] = 0x8000_0000;
        cpu.d[1] = u32::from(flags & 1);
        cpu.d[2] = 0;
        cpu.set_ccr(flags);
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, 100).1, 3);
        assert_eq!(cpu.pc, BASE + if flags & 8 == 0 { 8 } else { 10 });
        assert_eq!(u16::from(cpu.ccr()), (flags & !4) | ((!flags & 1) << 2));
    }
    // At a profiled entry, exercise both directions of prediction,
    // a rejected memory read and every partial budget. The interpreter
    // replay also checks deferred flags on each side exit.
    {
        let base = 0x101_8000;
        let anchor = base + 0x4ce0;
        let start = 0x18cc;
        let mut ram = vec![0xff; BANK];
        ram[start..start + 14].copy_from_slice(&[
            0x4a, 0, 0x66, 12, // TST.B D0 / BNE.S out
            0x4a, 1, 0x67, 4, // TST.B D1 / BEQ.S load
            0x74, 7, 0xff, 0xff, // MOVEQ #7,D2 / unsupported
            0x14, 0x11, // load: MOVE.B (A1),D2
        ]);
        let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io)
            .rom(0, bytemuck::cast_slice(&rom), 0)
            .ram(base, &mut ram, 0);
        let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("trace mapping");
        #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
        let in_place = {
            use super::TraceMode;
            matches!(
                TraceMode::current(),
                TraceMode::Strict | TraceMode::Linear | TraceMode::InPlace
            )
        };
        #[cfg(not(any(feature = "board-bench", feature = "rv32-bench")))]
        let in_place = false;
        for (d0, d1, addr, cost, n) in [
            (0, 0, base + 0x4000, 24, 5),
            (0, 0, base + 0x8000, 16, 4),
            (1, 0, 0, 8, 2),
            (0, 1, 0, 20, 5),
        ] {
            for left in 0..=32 {
                let mut cpu = Cpu::new(Model::M68040);
                cpu.pc = base + start as u32;
                cpu.a[1] = addr;
                cpu.a[5] = anchor;
                cpu.d[0] = d0;
                cpu.d[1] = d1;
                cpu.set_ccr(0x1f);
                let got = region.enter(&mut cpu, &mut bus, start as u32, left);
                let expected = if left >= cost {
                    (cost, n)
                } else if in_place && (12..16).contains(&left) {
                    // The second TST is now an interior PC. The fallback
                    // reaches its standalone entry, so four more clocks
                    // execute TST alone and leave BEQ pending.
                    assert_eq!(cpu.pc, base + start as u32 + 6);
                    (12, 3)
                } else {
                    (left / 8 * 8, left / 8 * 2)
                };
                assert_eq!(got, expected, "trace {d0} {d1} {addr:x} {left}");
            }
        }
        #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
        if matches!(
            super::TraceMode::current().placement(),
            super::TraceMode::Budget
                | super::TraceMode::Reuse
                | super::TraceMode::WideBudget
                | super::TraceMode::Pairs
                | super::TraceMode::Mono
                | super::TraceMode::Multi
                | super::TraceMode::Split
                | super::TraceMode::Islands
                | super::TraceMode::Cluster
                | super::TraceMode::Fanout
                | super::TraceMode::Delayed
                | super::TraceMode::Fused
        ) {
            // Exercise the indexed scans at ordered block heads. Use
            // different masks, displacements and exits from the profile.
            // enter() replays every prefix, checking X, CCR and high bytes.
            let scan = 0x34f8;
            let probe = scan + 22;
            let words: [u16; 19] = [
                0x1818, 0x672c, 0xd604, 0x7a88, 0xca43, 0x66f4, 0x7ac0, 0xca35, 0x3000, 0x6602,
                0x524a, 0x1834, 0x30fc, 0x6704, 0xffff, 0xffff, 0x1834, 0x3004, 0x6704,
            ];
            for (dst, op) in bus.ram[scan..].as_chunks_mut::<2>().0.iter_mut().zip(words) {
                dst.copy_from_slice(&op.to_be_bytes());
            }
            let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("indexed scans");
            for (index, delta, mask, first, second, cost, count) in [
                (0, 0, 0, 0, 0, 12, 2),           // end marker
                (0x77, 1, 0, 0, 0, 40, 8),        // invalid, then end marker
                (0x8000, 1, 0, 0, 0, 40, 8),      // nonzero upper byte of D3.W
                (0xff, 1, 0, 0x80, 0, 68, 12),    // carry and first probe hit
                (0x76, 1, 0x80, 0, 0x80, 80, 13), // largest index
                (0, 1, 0, 0, 0, 84, 14),          // both probes miss
            ] {
                bus.ram[0x4100] = delta;
                bus.ram[0x4101] = 0;
                let square = (index + u32::from(delta)) & 0x77;
                bus.ram[0x4ce0 + square as usize] = mask;
                bus.ram[0x5000 + square as usize] = first;
                bus.ram[0x5008 + square as usize] = second;
                for left in 0..=88 {
                    let mut cpu = Cpu::new(Model::M68040);
                    cpu.pc = base + scan as u32;
                    cpu.a[0] = base + 0x4100;
                    cpu.a[2] = 0xffff;
                    cpu.a[4] = base + 0x5004;
                    cpu.a[5] = anchor;
                    cpu.d[3] = 0xbabe_0000 | index;
                    cpu.d[4] = 0xabcd_1234;
                    cpu.set_ccr(0x1f);
                    let got = region.enter(&mut cpu, &mut bus, scan as u32, left);
                    assert!(got.0 <= left);
                    if left == 88 {
                        assert_eq!(got, (cost, count));
                    }
                }
            }
            // The second address is outside RAM. Probe retries the first
            // operation on its own and takes the nonzero exit. The older
            // paired check hands both instructions to the interpreter.
            bus.ram[0x7fff] = 0x81;
            let mut cpu = Cpu::new(Model::M68040);
            cpu.pc = base + probe as u32;
            cpu.a[4] = base + 0x8003;
            cpu.a[5] = anchor;
            let got = region.enter(&mut cpu, &mut bus, probe as u32, 32);
            use super::TraceMode;
            match TraceMode::current() {
                TraceMode::Walk | TraceMode::Probe => assert_eq!(got, (16, 2)),
                mode if mode.forward() => assert_eq!(got, (16, 2)),
                TraceMode::Sink | TraceMode::Scan => assert_eq!(got, (0, 0)),
                _ => assert!(matches!(got, (0, 0) | (16, 2))),
            }

            // A predicted fallthrough reaches DBRA. The taken BEQ
            // must refund all eight clocks. Direct arrivals can start
            // a single DBRA even with only one clock left.
            let start = 0x2e9c;
            bus.ram[start..start + 6].copy_from_slice(&[
                0x67, 6, 0x51, 0xce, 0xff, 0xfc, // BEQ out / DBRA D6,start
            ]);
            let solo = 0x1a9e;
            bus.ram[solo..solo + 4].copy_from_slice(&[0x51, 0xce, 0, 4]);
            // Five consecutive profiled blocks, 37 four-clock instructions.
            // Each branch can leave before the remaining debits apply.
            for word in bus.ram[0xa52..0xa9c].as_chunks_mut::<2>().0 {
                word.copy_from_slice(&[0x4a, 0]); // TST.B D0
            }
            for end in [0xa6e, 0xa86, 0xa90, 0xa96, 0xa9c] {
                bus.ram[end - 2..end].copy_from_slice(&[0x66, (0xaaa - end) as u8]);
            }
            let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("counted branches");
            for pc in [start, start + 2, solo] {
                for count in [0, 0x8000_0000, 0xffff_0001, 0x0123_ffff] {
                    for zero in [false, true] {
                        for left in 0..=32 {
                            let mut cpu = Cpu::new(Model::M68040);
                            cpu.pc = base + pc as u32;
                            cpu.a[5] = anchor;
                            cpu.d[6] = count;
                            cpu.set_ccr(if zero { 0x1f } else { 0x1b });
                            let got = region.enter(&mut cpu, &mut bus, pc as u32, left);
                            assert_eq!(cpu.d[6] >> 16, count >> 16);
                            if pc == start && zero && left >= 4 {
                                assert_eq!(got, (4, 1));
                            } else if (pc == solo && left != 0)
                                || (pc == start + 2 && (1..=8).contains(&left))
                            {
                                assert_eq!(got, (8, 1));
                            }
                        }
                    }
                }
            }
            for left in 0..=152 {
                for first in [0, 1] {
                    let mut cpu = Cpu::new(Model::M68040);
                    cpu.pc = base + 0xa52;
                    cpu.a[5] = anchor;
                    cpu.d[0] = first;
                    let got = region.enter(&mut cpu, &mut bus, 0xa52, left);
                    assert!(got.0 <= left);
                    if left >= 148 {
                        assert_eq!(got, if first == 0 { (148, 37) } else { (56, 14) });
                    }
                }
            }

            // The first two reads share an address. The postincrement
            // must invalidate that proof before the third read.
            let start = 0x3ba;
            bus.ram[start..start + 12].copy_from_slice(&[
                0x4a, 0x11, 0x66, 16, // TST.B (A1) / BNE.S out
                0x4a, 0x19, 0x66, 12, // TST.B (A1)+ / BNE.S out
                0x4a, 0x11, 0x66, 8, // TST.B (A1) / BNE.S out
            ]);
            let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("shared budget");
            for entry in 0..3 {
                let pc = start as u32 + 4 * entry;
                for (offset, value) in [(0x4000, 0), (0x4000, 1), (0x7fff, 0)] {
                    bus.ram[0x4001] = 0;
                    bus.ram[offset] = value;
                    let available = if value != 0 {
                        1
                    } else if offset == 0x7fff && entry < 2 {
                        2 - entry
                    } else {
                        3 - entry
                    };
                    for left in 0..=40 {
                        let mut cpu = Cpu::new(Model::M68040);
                        cpu.pc = base + pc;
                        cpu.a[1] = base + offset as u32;
                        cpu.a[5] = anchor;
                        cpu.set_ccr(0x1f);
                        let n = available.min(left / 12);
                        let got = region.enter(&mut cpu, &mut bus, pc, left);
                        assert_eq!(got, (12 * n, 2 * n), "{entry} {offset:x} {value} {left}");
                        let dest = if value != 0 && n > 0 {
                            start as u32 + 20
                        } else {
                            pc + 4 * n
                        };
                        assert_eq!(cpu.pc, base + dest);
                    }
                }
            }
        }
        #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
        if matches!(
            super::TraceMode::current().placement(),
            super::TraceMode::Pairs
                | super::TraceMode::Mono
                | super::TraceMode::Multi
                | super::TraceMode::Split
                | super::TraceMode::Islands
                | super::TraceMode::Cluster
                | super::TraceMode::Fanout
                | super::TraceMode::Delayed
                | super::TraceMode::Fused
        ) {
            // Both branches can observe the low byte of D3. The second
            // read must never happen on the first taken branch.
            let at = 0xcb0;
            bus.ram[at..at + 12].copy_from_slice(&[
                0x16, 0x31, 0x10, 0, 0x66, 10, // MOVE.B (A1,D1.W),D3 / BNE.S out
                0x16, 0x31, 0x10, 8, 0x66, 4, // MOVE.B 8(A1,D1.W),D3 / BNE.S out
            ]);
            let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("indexed bytes");
            let paired = super::TraceMode::current() != super::TraceMode::Delayed;
            for (offset, value) in [(0x4100, 0x83), (0x7ff7, 0), (0x7ff8, 0)] {
                bus.ram[offset] = value;
                if offset + 8 < BANK {
                    bus.ram[offset + 8] = 0x72;
                }
                for left in 0..=36 {
                    let mut cpu = Cpu::new(Model::M68040);
                    cpu.pc = base + at as u32;
                    cpu.a[1] = base + offset as u32 + 3;
                    cpu.a[5] = anchor;
                    cpu.d[1] = 0x1234_fffd;
                    cpu.d[3] = 0xdead_beef;
                    cpu.set_ccr(0x1f);
                    let got = region.enter(&mut cpu, &mut bus, at as u32, left);
                    let (steps, byte) = if left < 16 || paired && left >= 32 && offset == 0x7ff8 {
                        (0, 0xef)
                    } else if left < 32 || value != 0 || offset == 0x7ff8 {
                        (2, u32::from(value))
                    } else {
                        (4, 0x72)
                    };
                    assert_eq!(got, (8 * steps, steps), "at {offset:x}, left {left}");
                    assert_eq!(cpu.d[3], 0xdead_be00 | byte);
                }
            }
        }
        #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
        if matches!(
            super::TraceMode::current().placement(),
            super::TraceMode::Mono
                | super::TraceMode::Multi
                | super::TraceMode::Split
                | super::TraceMode::Islands
                | super::TraceMode::Cluster
                | super::TraceMode::Fanout
        ) {
            // End every destination with an unsupported opcode. Exercise
            // each predicted edge, an ordinary miss and rejected targets.
            bus.ram[..TEXT].fill(0xff);
            for entry in [0x0692, 0x108c] {
                bus.ram[entry..entry + 2].copy_from_slice(&[0x4e, 0x75]); // RTS
            }
            bus.ram[0x0f14..0x0f16].copy_from_slice(&[0x4e, 0xd1]); // JMP (A1)
            bus.ram[0x174c..0x174e].copy_from_slice(&[0x4e, 0xd1]); // JMP (A1)
            bus.ram[0x0d6a..0x0d6e].copy_from_slice(&[0x70, 1, 0x4e, 0x75]); // MOVEQ / RTS
            let region = Region::compile(&bus, 0..TEXT, Some(anchor)).expect("indirect links");
            for (pc, targets) in [
                (0x0692, &[0x02c6][..]),
                (0x108c, &[0x0e90, 0x0ea0, 0x100e]),
                (0x174c, &[0x0292]),
                (0x0f14, &[0x1500, 0x15a8, 0x1294, 0x12c0, 0x1324, 0x130e]),
            ] {
                let pop = matches!(pc, 0x0692 | 0x108c);
                let cost = if pop { 8 } else { 4 };
                for &dest in targets
                    .iter()
                    .chain(&[0x1200, targets[0] + 1, targets[0] + 0x10000])
                {
                    let target = base + dest;
                    for sp in [0x4000, 0x4002, 0x7ffc, 0x8000] {
                        if sp < BANK {
                            bus.ram[sp..sp + 4].copy_from_slice(&target.to_be_bytes());
                        }
                        for left in [cost - 1, cost, 100] {
                            let mut cpu = Cpu::new(Model::M68040);
                            cpu.pc = base + pc;
                            cpu.a[1] = target;
                            cpu.a[5] = anchor;
                            cpu.a[7] = base + sp as u32;
                            cpu.set_ccr(0x1f);
                            let valid = dest < TEXT as u32
                                && dest & 1 == 0
                                && (!pop || sp < BANK && sp & 3 == 0);
                            let n = u32::from(valid && left >= cost);
                            let got = region.enter(&mut cpu, &mut bus, pc, left);
                            assert_eq!(got, (cost * n, n), "{pc:x} {target:x} {sp:x} {left}");
                            assert_eq!(cpu.pc, if n == 1 { target } else { base + pc });
                            assert_eq!(cpu.a[7], base + sp as u32 + 4 * n * u32::from(pop));
                            assert_eq!(u16::from(cpu.ccr()), 0x1f);
                        }
                    }
                }
            }
            // A cold retry at the RTS must preserve the preceding MOVEQ
            // and refund only the return if its validation fails.
            for dest in [0x02ca, 0x1200, 0x1201] {
                let target = base + dest;
                bus.ram[0x4000..0x4004].copy_from_slice(&target.to_be_bytes());
                let mut cpu = Cpu::new(Model::M68040);
                cpu.pc = base + 0x0d6a;
                cpu.a[5] = anchor;
                cpu.a[7] = base + 0x4000;
                cpu.set_ccr(0x1f);
                let got = region.enter(&mut cpu, &mut bus, 0x0d6a, 12);
                let valid = dest & 1 == 0;
                assert_eq!(got, if valid { (12, 2) } else { (4, 1) });
                assert_eq!(cpu.d[0], 1);
                assert_eq!(u16::from(cpu.ccr()), 0x10);
                assert_eq!(cpu.pc, if valid { target } else { base + 0x0d6c });
                assert_eq!(cpu.a[7], base + 0x4000 + 4 * u32::from(valid));
            }
        }
    }
    // The modules use the full 32-bit bus. Check both ends of each bank
    // and both sides of the protected search code, including a low alias.
    for (model, base, size, start) in [
        (Model::M68020, 0x4000_0000, 0x100000, 0xe4000),
        (Model::M68030, GENIUS_RAM, 0x40000, 0x25000),
    ] {
        let mut ram = vec![0xff; size];
        // MOVE.L D0,(A2) / MOVE.L (A2),D1 / unsupported
        ram[start..start + 4].copy_from_slice(&[0x24, 0x80, 0x22, 0x12]);
        // EOR.L D5,2(A4) / unsupported
        ram[start + 8..start + 12].copy_from_slice(&[0xbb, 0xac, 0, 2]);
        // MOVEQ #1,D0 / MOVE.L (A2),D1 / unsupported
        ram[start + 16..start + 20].copy_from_slice(&[0x70, 0x01, 0x22, 0x12]);
        // RTS / data word / MOVEQ #7,D2. A linear decoder sees the
        // data and MOVEQ together as ORI.W #$7407,D0.
        ram[start + 24..start + 30].copy_from_slice(&[0x4e, 0x75, 0x00, 0x40, 0x74, 0x07]);
        // MOVE.B (A6),D1 / MOVE.W (A6)+,D0 / unsupported
        ram[start + 32..start + 36].copy_from_slice(&[0x12, 0x16, 0x30, 0x1e]);
        // MOVEA.L (A5)+,A0 / MOVE.L -4(A3),D0 / MOVE.L D0,(A1)
        ram[start + 40..start + 48]
            .copy_from_slice(&[0x20, 0x5d, 0x20, 0x2b, 0xff, 0xfc, 0x22, 0x80]);
        ram[0x7efc..0x7f00].copy_from_slice(&0x7654_3210u32.to_be_bytes());
        let book = vec![0x1234_5678u32.to_be(); 0x40000 / 4];
        let mut hash = vec![0u32; 0x80000 / 4];
        let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io).ram(base, &mut ram, 0);
        if model == Model::M68030 {
            bus = bus
                .ram(GENIUS_HASH, bytemuck::cast_slice_mut(&mut hash), 0)
                .rom(0, bytemuck::cast_slice(&book), GENIUS_ROM_WAIT);
        }
        let mut cpu = Cpu::new(model);
        let window = Region::window(&cpu, &bus).expect("module");
        let region = Region::compile(&bus, window, None).expect("module mapping");
        let text = base + start as u32;
        let end = base + size as u32;
        for (addr, writable) in [
            (0, false),
            (base, true),
            (text - 4, true),
            (text, false),
            (text + 0x7ffc, false),
            (text + 0x8000, true),
            (end - 4, true),
            (end, false),
        ]
        .into_iter()
        .chain(
            [
                (GENIUS_HASH, true),
                (GENIUS_HASH + 0x7fffc, true),
                (GENIUS_HASH + 0x7fffe, false),
                (GENIUS_HASH + 0x80000, false),
            ]
            .into_iter()
            .filter(|_| model == Model::M68030),
        ) {
            cpu.pc = text;
            cpu.a[2] = addr;
            cpu.d[0] = 0x1234_abcd;
            cpu.d[1] = 0;
            let (_, steps) = region.enter(&mut cpu, &mut bus, 0, 100);
            assert_eq!(steps, if writable { 2 } else { 0 }, "{addr:x}");
            assert_eq!(cpu.d[1], if writable { cpu.d[0] } else { 0 });
            assert!(region.valid(&bus));
        }
        if model == Model::M68030 {
            // A failed guard in the middle of a block must leave only
            // the preceding MOVEQ committed, including clocks and flags.
            for (addr, n) in [(end - 4, 2), (end - 3, 1), (end - 2, 1), (end, 1)] {
                cpu.pc = text + 16;
                cpu.a[2] = addr;
                cpu.d[0] = 0;
                cpu.d[1] = 0;
                cpu.set_ccr(0x1f);
                let (cost, steps) = region.enter(&mut cpu, &mut bus, 16, 100);
                assert_eq!(steps, n);
                if n == 1 {
                    assert_eq!(cost, 4);
                }
                assert_eq!(cpu.ccr(), 0x10);
                assert_eq!(cpu.d[0], 1);
                assert_eq!(cpu.d[1], if n == 2 { 0x1234_abcd } else { 0 });
            }
            // Only the first instruction fits. The entire group must
            // yield to the interpreter before modifying any register.
            cpu.pc = text + 16;
            cpu.a[2] = end - 4;
            cpu.d[0] = 0;
            assert_eq!(region.enter(&mut cpu, &mut bus, 16, 4), (0, 0));
            assert_eq!(cpu.d[0], 0);
            cpu.pc = text + 28;
            assert_eq!(region.enter(&mut cpu, &mut bus, 28, 100), (4, 1));
            assert_eq!(cpu.d[2], 7);
            assert_eq!(cpu.d[0], 0);
            // Both book reads wait 20 cycles. Direct entry on the
            // second MOVE must still check alignment and bounds.
            for (pc, address, steps) in [
                (32, 0x3fffe, 2),
                (32, 0x3ffff, 1),
                (32, 0x40000, 0),
                (32, base, 0),
                (34, 0, 1),
                (34, 1, 0),
                (34, 0x40000, 0),
            ] {
                cpu.pc = text + pc;
                cpu.a[6] = address;
                assert_eq!(
                    region.enter(&mut cpu, &mut bus, pc, 100),
                    (28 * steps, steps)
                );
            }
            bus.rom_wait = 0;
            assert!(!region.valid(&bus));
            bus.rom_wait = GENIUS_ROM_WAIT;
            let frame = base + 0x7f00;
            for (vector, a3, dest, n) in [
                (end - 2, frame, base, 0),
                (end - 6, frame, base, 0),
                (end - 4, frame - 4, base, 1),
                (end - 4, frame, base + 0x20000, 2),
                (end - 4, frame, base + 0x1fffc, 3),
            ] {
                cpu.pc = text + 40;
                cpu.a[5] = vector;
                cpu.a[3] = a3;
                cpu.a[1] = dest;
                assert_eq!(region.enter(&mut cpu, &mut bus, 40, 100).1, n);
                assert_eq!(cpu.a[5], vector + if n == 0 { 0 } else { 4 });
                if n >= 2 {
                    assert_eq!(cpu.d[0], 0x7654_3210);
                }
            }
            for (addr, n) in [
                (base - 2, 0),
                (base, 1),
                (base + 2, 1),
                (text - 4, 1),
                (text - 2, 0),
                (text, 0),
            ] {
                cpu.pc = text + 8;
                cpu.a[4] = addr - 2;
                cpu.d[5] = 0x1122_3344;
                assert_eq!(region.enter(&mut cpu, &mut bus, 8, 100).1, n);
                assert!(region.valid(&bus));
            }
        }
    }
    // Tournament map. JSR (A5) / trap / TAS (A4) / RTS. Test the
    // return link, both guards on JSR and the text write barrier.
    let mut ram = vec![0xff; 0x40000];
    ram[0x4000..0x4010].copy_from_slice(&[
        0x4e, 0x95, 0xff, 0xff, 0x4a, 0xd4, 0x4e, 0x75,
        // MOVE.L D0,(A2) / MOVE.L (A2,D4.L),D6 / unsupported
        0x24, 0x80, 0x2c, 0x32, 0x48, 0x00, 0xff, 0xff,
    ]);
    // EOR.L D5,2(A4) / unsupported. Exercise the split store at both
    // ends of the writable region and reject crossings into code or I/O.
    ram[0x4010..0x4014].copy_from_slice(&[0xbb, 0xac, 0, 2]);
    let mut extra = vec![0u32; 0x20_0000 / 4];
    let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io)
        .ram(0, &mut ram, 0)
        .ram(emit::TM_HASH_BASE, bytemuck::cast_slice_mut(&mut extra), 0);
    let region = Region::compile(&bus, 0x4000..0xc000, None).expect("tournament mapping");
    for (addr, n) in [
        (0xbffe, 0),
        (0xc000, 1),
        (0xc002, 1),
        (0x3fffc, 1),
        (0x3fffe, 0),
    ] {
        let mut cpu = Cpu::new(Model::M68030);
        cpu.pc = 0x4010;
        cpu.a[4] = addr - 2;
        cpu.d[5] = 0x1234_abcd;
        assert_eq!(region.enter(&mut cpu, &mut bus, 16, 100).1, n);
    }
    for (target, sp, data, n) in [
        (0x4004, 0x28000, 0x20000, 3),
        (0x4005, 0x28000, 0x20000, 0),
        (0xc000, 0x28000, 0x20000, 0),
        (0x4004, 0x5000, 0x20000, 0),
        (0x4004, 0x28000, 0x4000, 1),
    ] {
        let mut cpu = Cpu::new(Model::M68030);
        cpu.pc = 0x4000;
        cpu.a[4] = data;
        cpu.a[5] = target;
        cpu.a[7] = sp;
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, 100).1, n);
    }
    for (addr, index, n) in [
        (0x20000, 0, 2),
        (0x8000_0000, 0, 2),
        (0x801f_fffc, 0, 2),
        (0x801f_fffc, 4, 1),
        (0x801f_fffe, 0, 0),
        (0x8020_0000, 0, 0),
    ] {
        let mut cpu = Cpu::new(Model::M68030);
        cpu.pc = 0x4008;
        cpu.a[2] = addr;
        cpu.d[0] = 0x1234_abcd;
        cpu.d[4] = index;
        assert_eq!(region.enter(&mut cpu, &mut bus, 8, 100).1, n);
    }
    supported
}

pub(super) fn unchanged(original: &[u8], current: &[u8]) -> bool {
    if original.len() != current.len() {
        return false;
    }
    let (Ok(saved), Ok(current)) = (
        bytemuck::try_cast_slice::<_, [u32; 8]>(original),
        bytemuck::try_cast_slice::<_, [u32; 8]>(current),
    ) else {
        return *original == *current;
    };
    saved.iter().zip(current).all(|(a, b)| {
        let mut diff = 0;
        for k in 0..8 {
            diff |= a[k] ^ b[k]
        }
        diff == 0
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus68k::{Io68k, Pins};
    use m68k::{Model, Size};

    #[derive(Debug)]
    struct Decline;
    impl crate::rv32::Native for Decline {
        fn enter(&self, _: crate::rv32::Call<'_>) {}
    }
    impl Io68k for Decline {
        fn read(&mut self, _: &mut Pins, _: u32, _: Size) -> u32 {
            unreachable!()
        }
        fn write(&mut self, _: &mut Pins, _: u32, _: Size, _: u32) {
            unreachable!()
        }
    }

    #[test]
    fn elite_v9_recognizes_only_the_matching_68030_bank() {
        let cpu = Cpu::new(Model::M68030);
        let mut pins = Pins::default();
        let mut io = Decline;
        let mut ram = vec![0; BANK];
        let rom = vec![0; 0x20000];
        let mut bus = Bus68k::new(0xff_ffff, &mut pins, &mut io)
            .rom(0, &rom, 0)
            .ram(0x0080_0000, &mut ram, 0);
        assert!(Region::elite_v9(&cpu, &bus));
        assert!(!Region::elite_v9(&Cpu::new(Model::M68040), &bus));
        bus.ram_base = GENIUS_RAM;
        assert!(!Region::elite_v9(&cpu, &bus));
        bus.ram_base = 0x0080_0000;
        bus.rom = &rom[..0x10000];
        assert!(!Region::elite_v9(&cpu, &bus));
    }

    #[test]
    fn interpreted_write_to_text_stops_before_next_dispatch() {
        let base = 0x8000_0000;
        let mut ram = vec![0; BANK];
        ram[..4].copy_from_slice(&[0x10, 0x80, 0x4e, 0x71]); // MOVE.B D0,(A0) then NOP
        let mut pins = Pins::default();
        let mut io = Decline;
        let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io).ram(base, &mut ram, 0);
        let region = Region {
            base,
            text: bus.ram[..TEXT].into(),
            native: Linked::stub(
                Arc::new(Decline),
                Bounds {
                    text: TEXT as u32,
                    bank: BANK,
                    window_bytes: 0,
                    rom_bytes: 0,
                    cpu: "68k",
                },
            ),
            ram_base: base,
            rom: false,
            cycles_only: false,
            hash: None,
        };
        bus.ram[TEXT] = 1;
        assert!(region.valid(&bus));
        let mut cpu = Cpu::new(Model::M68040);
        cpu.pc = base;
        cpu.a[0] = base + 2;
        cpu.d[0] = 0x70;
        assert_eq!(
            region.run(&mut cpu, &mut bus, 7, 23, None, &mut Vec::new()),
            (15, 1)
        );
        assert_eq!(bus.pins.elapsed, 7);
        assert_eq!(cpu.pc, base + 2);
        assert_eq!(bus.ram[2], 0x70);
        assert!(!region.valid(&bus));
    }

    #[test]
    fn oversized_unrolled_image_falls_back() {
        let copies = 0x22d8u16.to_be_bytes().repeat(TEXT / 2);
        assert!(emit::compile(&copies, 0x8000_0000, 0x8000_0000, false, None, 0, None).is_none());
    }
}
