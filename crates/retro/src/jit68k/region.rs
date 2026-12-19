//! Linked native code for zero-wait primary RAM. Every branch lands on a compiler label or returns to the CPU.
//! Data addresses are checked before any guest state is committed.
use super::{Bus68k, Cpu, eligible};
use std::sync::{Arc, OnceLock};
mod emit;

pub(super) const TEXT: usize = 0x4000;
const BANK: usize = 2 * TEXT;

/// Immutable executable mapping owned by the platform. Snapshots share it.
pub trait Native: Send + Sync + std::fmt::Debug {
    /// Execute against the checked register frame and primary bank.
    fn enter(&self, frame: &mut [u32; 23], ram: &mut [u8], rom: &[u8]);
}

/// Only the region compiler can construct an executable image.
#[derive(Debug)]
pub struct Image(Vec<u32>, Bounds);

/// Memory extents baked into this image. The call gate must check both
/// before dispatching to a label and before using direct RAM accesses.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    text: u32,
    bank: usize,
    rom: bool,
}

impl Bounds {
    pub fn check(self, pc: u32, ram: &[u8], rom: &[u8]) {
        assert!(pc & 1 == 0 && pc < self.text);
        assert_eq!(ram.len(), self.bank);
        if self.rom {
            assert!(rom.len() >= 0x20000 && rom.as_ptr().addr() & 3 == 0);
        }
        assert_eq!(ram.as_ptr().addr() & 3, 0);
    }
}

impl Image {
    pub fn bounds(&self) -> Bounds {
        self.1
    }
    pub fn words(&self) -> &[u32] {
        &self.0
    }
}

type Install = fn(&Image) -> Option<Arc<dyn Native>>;
static INSTALL: OnceLock<Install> = OnceLock::new();

/// Register a platform capable of publishing a whole linked region.
pub fn install_regions(install: Install) {
    let _ = INSTALL.set(install);
}

#[derive(Debug)]
pub(super) struct Region {
    base: u32,
    text: Box<[u8]>,
    native: Arc<dyn Native>,
    ram_base: u32,
    rom: bool,
}

impl Region {
    pub(super) fn window(cpu: &Cpu, bus: &Bus68k<'_>) -> Option<std::ops::Range<usize>> {
        if bus.ram_wait != 0 || INSTALL.get().is_none() {
            return None;
        }
        bus.ram_base.checked_add(bus.ram.len() as u32)?;
        match (cpu.model, bus.ram.len()) {
            (m68k::Model::M68020 | m68k::Model::M68040, BANK) => Some(0..TEXT),
            (m68k::Model::M68030, 0x40000) if bus.ram_base == 0 => Some(0x4000..0xc000),
            _ => None,
        }
    }

    pub(super) fn compile(bus: &Bus68k<'_>, window: std::ops::Range<usize>) -> Option<Arc<Self>> {
        let base = bus.ram_base + window.start as u32;
        let text = &bus.ram[window];
        Self::publish(text, base, bus)
    }

    fn publish(text: &[u8], base: u32, bus: &Bus68k<'_>) -> Option<Arc<Self>> {
        let rom = Self::direct_rom(bus);
        let words = emit::compile(text, base, bus.ram_base, rom)?;
        let native = INSTALL.get()?(&Image(
            words,
            Bounds {
                text: text.len() as u32,
                bank: bus.ram.len(),
                rom,
            },
        ))?;
        Some(Arc::new(Self {
            base,
            text: text.into(),
            native,
            ram_base: bus.ram_base,
            rom,
        }))
    }

    fn direct_rom(bus: &Bus68k<'_>) -> bool {
        bus.rom_wait == 0 && bus.rom.len() >= 0x20000 && bus.rom.as_ptr().addr() & 3 == 0
    }

    pub(super) fn valid(&self, bus: &Bus68k<'_>) -> bool {
        // The RV32 libc byte comparison dominates short slices. Check
        // eight aligned words per iteration, with no hash collisions.
        if self.ram_base != bus.ram_base || self.rom && !Self::direct_rom(bus) {
            return false;
        }
        let offset = self.base.wrapping_sub(bus.ram_base) as usize;
        let Some(current) = bus.ram.get(offset..).and_then(|b| b.get(..self.text.len())) else {
            return false;
        };
        let (Ok(saved), Ok(current)) = (
            bytemuck::try_cast_slice::<_, [u32; 8]>(&self.text),
            bytemuck::try_cast_slice::<_, [u32; 8]>(current),
        ) else {
            return *self.text == *current;
        };
        saved.iter().zip(current).all(|(a, b)| {
            let mut diff = 0;
            for k in 0..8 {
                diff |= a[k] ^ b[k]
            }
            diff == 0
        })
    }

    pub(super) fn run(
        &self,
        cpu: &mut Cpu,
        bus: &mut Bus68k<'_>,
        budget: u32,
        trace: Option<u32>,
        rom: &mut Vec<Arc<Self>>,
    ) -> (u32, u32) {
        let mut clocks = 0;
        let mut steps = 0;
        let mut misses = 0;
        let mut recent = [u32::MAX; 4];
        let mut repeat = 0;
        let mut index = 0;
        bus.text_written = false;
        let mut rom_checked = 0u32;
        while clocks < budget && misses < 1024 && Some(cpu.pc) != trace {
            bus.pins.elapsed = clocks;
            cpu.ipl = bus.pins.ipl;
            let mut active = self;
            if cpu.model == m68k::Model::M68020
                && (cpu.pc as usize) < bus.rom.len()
                && Self::direct_rom(bus)
            {
                // Compile busy ROM pages alongside the RAM region. Keep
                // the same guarded data window, with a different code base.
                let page = cpu.pc & !4095;
                let start = page as usize;
                if let Some(text) = bus.rom.get(start..start + 4096) {
                    if misses == 1023
                        && page != 0
                        && trace.is_none()
                        && rom.len() < 4
                        && !rom.iter().any(|r| r.base == page)
                        && let Some(r) = Self::publish(text, page, bus)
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
            if pc < active.text.len() as u32 && eligible(cpu, bus) {
                let left = (budget - clocks).min(0x4000_0000);
                let (cost, n) = active.enter(cpu, bus, pc, left);
                steps += n;
                clocks += cost;
                if clocks >= budget {
                    break;
                }
                // A failed access can be the start of a counted loop
                // targeting a second RAM bank. The bulk path checks all
                // instructions and bounds before committing any write.
                let at = cpu.pc.wrapping_sub(self.base) as usize;
                if self.text.len() > TEXT
                    && self
                        .text
                        .get(at..at.saturating_add(2))
                        .is_some_and(|b| b[0] & 0xf1 == 0x10 && b[1] & 0xf8 == 0x80)
                    && let Some((cost, n)) =
                        super::counted::run(cpu, bus, cpu.pc.wrapping_add(16), budget - clocks)
                {
                    clocks += cost;
                    steps += n;
                    if bus.text_written && !self.valid(bus) {
                        break;
                    }
                    continue;
                }
                // Yield repeated short exits to trace discovery, which
                // also handles calls to polling routines outside this bank.
                if n < 16 && recent.contains(&cpu.pc) {
                    repeat += 1;
                    if repeat >= 8 {
                        break;
                    }
                } else {
                    repeat = 0;
                }
                recent[index] = cpu.pc;
                index = (index + 1) & 3;
                if n > 0 {
                    misses = 0
                }
            }
            bus.pins.elapsed = clocks;
            let branch = cpu.pc;
            clocks += cpu.step(bus) + std::mem::take(&mut bus.pins.waits);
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
        let sr = u32::from(cpu.ccr());
        frame[16..].copy_from_slice(&[pc, left, 0, sr >> 4, sr & 3, sr << 28, (!sr) & 4]);
        #[cfg(feature = "m68k-jit-check")]
        let saved = (cpu.clone(), bus.ram.to_vec());
        // SAFETY: linear, aligned bank, matching immutable text, even
        // PC inside the table and interrupts checked on every entry.
        self.native.enter(&mut frame, bus.ram, bus.rom);
        let n = frame[18];
        let cost = left.wrapping_sub(frame[17]);
        cpu.d.copy_from_slice(&frame[..8]);
        cpu.a.copy_from_slice(&frame[8..16]);
        cpu.pc = self.base.wrapping_add(frame[16]);
        cpu.set_ccr(
            ((frame[19] << 4)
                | frame[20]
                | ((frame[21] >> 28) & 8)
                | if frame[22] == 0 { 4 } else { 0 }) as u16,
        );
        #[cfg(feature = "m68k-jit-check")]
        super::check::compare(
            super::check::replay(saved.0, saved.1, bus, n, cost),
            cpu,
            bus.ram,
        );
        (cost, n)
    }
}

/// Exercise the installed RV32 backend on every opcode word with a single
/// instruction budget. The normal differential checker also verifies that
/// rejected forms return without changing any state.
#[cfg(feature = "m68k-jit-check")]
pub fn check_regions() -> usize {
    use crate::bus68k::{Io68k, Pins};
    use m68k::{Model, Size};
    struct NoIo;
    impl Io68k for NoIo {
        fn read(&mut self, _: &mut Pins, _: u32, _: Size) -> u32 {
            unreachable!()
        }
        fn write(&mut self, _: &mut Pins, _: u32, _: Size, _: u32) {
            unreachable!()
        }
    }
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
        let region = Region::compile(&bus, 0..TEXT).expect("executable mapping");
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
    // A real ROM mapping also enables straight-line grouping. Exercise
    // both the deadline and a mid-block write rejected by the text guard.
    // MOVEQ #1,D0 / ADDQ.L #1,D0 / MOVE.B D0,(A0) / unsupported
    ram.fill(0xff);
    ram[..6].copy_from_slice(&[0x70, 1, 0x52, 0x80, 0x10, 0x80]);
    let rom = vec![0u32; 0x8000];
    let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io)
        .rom(0, bytemuck::cast_slice(&rom), 0)
        .ram(BASE, &mut ram, 0);
    let region = Region::compile(&bus, 0..TEXT).expect("grouped mapping");
    for (left, offset, expected) in [(8, TEXT, (0, 0)), (9, 4, (8, 2)), (9, TEXT, (16, 3))] {
        let mut cpu = Cpu::new(Model::M68040);
        cpu.pc = BASE;
        cpu.a[0] = BASE + offset as u32;
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, left), expected);
    }
    assert_eq!(bus.ram[TEXT], 2);
    supported
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus68k::{Io68k, Pins};
    use m68k::{Model, Size};

    #[derive(Debug)]
    struct Decline;
    impl Native for Decline {
        fn enter(&self, _: &mut [u32; 23], _: &mut [u8], _: &[u8]) {}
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
            native: Arc::new(Decline),
            ram_base: base,
            rom: false,
        };
        bus.ram[TEXT] = 1;
        assert!(region.valid(&bus));
        let mut cpu = Cpu::new(Model::M68040);
        cpu.pc = base;
        cpu.a[0] = base + 2;
        cpu.d[0] = 0x70;
        assert_eq!(
            region.run(&mut cpu, &mut bus, 16, None, &mut Vec::new()).1,
            1
        );
        assert_eq!(cpu.pc, base + 2);
        assert_eq!(bus.ram[2], 0x70);
        assert!(!region.valid(&bus));
    }

    #[test]
    fn oversized_unrolled_image_falls_back() {
        let copies = 0x22d8u16.to_be_bytes().repeat(TEXT / 2);
        assert!(emit::compile(&copies, 0x8000_0000, 0x8000_0000, false).is_none());
    }
}
