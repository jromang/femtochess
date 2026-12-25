//! Linked native code for zero-wait primary RAM. Every branch lands on a compiler label or returns to the CPU.
//! Data addresses are checked before any guest state is committed.
use super::{Bus68k, Cpu, eligible};
use crate::rv32::{Bounds, INSTALL, Image, Linked};
use std::sync::Arc;
pub(crate) mod classic;
use crate::rv32::compact;
#[cfg(feature = "m68k-jit-check")]
mod check;
mod display;
mod emit;
#[cfg(feature = "m68k-jit-check")]
pub use check::check_regions;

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
