//! Linked native code for zero-wait primary RAM. Every branch lands on a compiler label or returns to the CPU.
//! Data addresses are checked before any guest state is committed.
use super::{Bus68k, Cpu, JitProfile, Rom, eligible};
use crate::rv32::{Bounds, INSTALL, Linked};
use std::sync::Arc;
#[cfg(feature = "m68k-jit-check")]
mod check;
pub(crate) mod classic;
mod display;
mod emit;
#[cfg(feature = "m68k-jit-check")]
pub use check::check_regions;

/// Of the machines with 32 KiB of fast RAM, whose busy ROM pages can be
/// translated too.
pub(super) const TEXT: usize = 0x4000;
const BANK: usize = 2 * TEXT;
/// How many pages of the ROM.
const PAGES: usize = 4;
const PAGE: usize = 4096;

#[derive(Debug)]
pub(super) struct Region {
    base: u32,
    text: Box<[u8]>,
    native: Linked,
    ram_base: u32,
    rom: bool,
    hash: Option<(u32, usize)>,
    profile: &'static JitProfile,
    /// Whether it was compiled for a value of A5, and does not count the
    /// guest's instructions.
    pub(super) cycles_only: bool,
}

/// How far a run of the guest is.
#[derive(Default)]
struct Progress {
    clocks: u32,
    steps: u32,
    /// Instructions in a row that no translation ran.
    misses: u32,
    /// Where the last short runs ended, and how many of them ended at one of
    /// these places again.
    recent: [Option<u32>; 4],
    index: usize,
    repeats: u32,
}

impl Progress {
    fn add(&mut self, (clocks, steps): (u32, u32)) {
        self.clocks += clocks;
        self.steps += steps;
    }

    /// Notes where a run that was entered ended. Whether the guest goes round
    /// a loop that is better left to its own translation.
    fn is_waiting(&mut self, pc: u32, was_short: bool) -> bool {
        if was_short && self.recent.contains(&Some(pc)) {
            self.repeats += 1;
        } else {
            self.repeats = 0;
        }
        self.recent[self.index] = Some(pc);
        self.index = (self.index + 1) % self.recent.len();
        self.repeats >= 8
    }
}

/// What to do after an attempt.
enum Next {
    /// Go on from the translations.
    Again,
    /// Let the interpreter run an instruction.
    Interpret,
    Stop,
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
    /// What the machine says of itself, if a part of its RAM can be
    /// translated.
    pub(super) fn profile(bus: &Bus68k<'_>) -> Option<&'static JitProfile> {
        if bus.ram_wait != 0 || INSTALL.get().is_none() {
            return None;
        }
        bus.ram_base.checked_add(bus.ram.len() as u32)?;
        bus.jit_profile()
            .filter(|profile| profile.ram == bus.ram.len())
    }

    pub(super) fn compile(
        bus: &Bus68k<'_>,
        profile: &'static JitProfile,
        anchor: Option<u32>,
    ) -> Option<Arc<Self>> {
        let base = bus.ram_base + profile.window.start as u32;
        let hash = profile.hash_bank.as_ref().and_then(|bank| {
            // The code checks at each entry that the bank is there.
            let first = *bank.sizes.first()?;
            if anchor.is_some() {
                return Some((bank.base, first));
            }
            let (bytes, wait) = bus.span(bank.base)?;
            let known = wait == 0 && bank.sizes.contains(&bytes.len());
            // Without an anchor, only a larger RAM's search uses the bank.
            (known && profile.window.len() == BANK).then_some((bank.base, bytes.len()))
        });
        let text = &bus.ram[profile.window.clone()];
        Self::publish(text, base, bus, profile, anchor, hash)
    }

    /// A page of the ROM.
    fn compile_page(
        text: &[u8],
        base: u32,
        bus: &Bus68k<'_>,
        profile: &'static JitProfile,
    ) -> Option<Arc<Self>> {
        Self::publish(text, base, bus, profile, None, None)
    }

    fn publish(
        text: &[u8],
        base: u32,
        bus: &Bus68k<'_>,
        profile: &'static JitProfile,
        anchor: Option<u32>,
        hash: Option<(u32, usize)>,
    ) -> Option<Arc<Self>> {
        let rom_bytes = Self::rom_bytes(bus, profile);
        let rom = rom_bytes != 0;
        let window_bytes = hash.map_or(0, |(_, len)| len);
        // The interpreter goes on alone with what cannot be translated.
        let compiled = emit::compile(emit::Source {
            text,
            base,
            ram_base: bus.ram_base,
            ram_size: bus.ram.len() as u32,
            rom,
            anchor,
            hash_bytes: window_bytes,
            profile,
            classic: None,
        })
        .ok()?;
        let native = compiled.image(Bounds {
            text: text.len() as u32,
            bank: bus.ram.len(),
            rom_bytes,
            window_bytes,
            cpu: "68k",
        });
        #[cfg(all(feature = "rv32-bench", target_os = "linux"))]
        let native = native.with_guest(text, base, anchor);
        let native = native.publish()?;
        Some(Arc::new(Self {
            base,
            text: text.into(),
            native,
            hash,
            profile,
            cycles_only: anchor.is_some(),
            ram_base: bus.ram_base,
            rom,
        }))
    }

    /// How much of the ROM the code can read, or 0.
    fn rom_bytes(bus: &Bus68k<'_>, profile: &JitProfile) -> usize {
        let Rom { bytes, wait } = profile.rom;
        if bus.rom_wait == wait && bus.rom.len() >= bytes && bus.rom.as_ptr().addr() & 3 == 0 {
            bytes
        } else {
            0
        }
    }

    pub(super) fn valid(&self, bus: &Bus68k<'_>) -> bool {
        // The RV32 libc byte comparison dominates short slices. Check
        // eight aligned words per iteration, with no hash collisions.
        if self.ram_base != bus.ram_base || self.rom && Self::rom_bytes(bus, self.profile) == 0 {
            return false;
        }
        let offset = self.base.wrapping_sub(bus.ram_base) as usize;
        let Some(current) = bus.ram.get(offset..).and_then(|b| b.get(..self.text.len())) else {
            return false;
        };
        unchanged(&self.text, current)
    }

    /// Runs the guest, from `clocks` on, until `budget` clocks have passed, it
    /// arrives at `trace`, or the translations are of no more use.
    pub(super) fn run(
        &self,
        cpu: &mut Cpu,
        bus: &mut Bus68k<'_>,
        clocks: u32,
        budget: u32,
        trace: Option<u32>,
        rom: &mut Vec<Arc<Self>>,
    ) -> (u32, u32) {
        let mut now = Progress {
            clocks,
            ..Progress::default()
        };
        bus.text_written = false;
        let mut checked = 0;
        let mut probed = false;
        let link_rom = self.profile.rom_pages
            && (cpu.model != m68k::Model::M68040 || self.cycles_only)
            && Self::rom_bytes(bus, self.profile) != 0;
        while now.clocks < budget && now.misses < 1024 && Some(cpu.pc) != trace {
            bus.pins.elapsed = now.clocks;
            cpu.ipl = bus.pins.ipl;
            let mut active = self;
            if link_rom
                && (cpu.pc as usize) < bus.rom.len()
                && let Some(page) = self.rom_page(cpu.pc, bus, &now, trace, rom, &mut checked)
            {
                active = &rom[page];
            }
            match self.attempt(active, cpu, bus, budget, &mut now, &mut probed) {
                Next::Again => continue,
                Next::Stop => break,
                Next::Interpret => {}
            }
            if !self.interpret(cpu, bus, budget, &mut now) {
                break;
            }
        }
        (now.clocks, now.steps)
    }

    /// The translation of the page of the ROM that `pc` is in, made if it is
    /// busy. It has the same guarded data window, with a different code base.
    /// `checked` has a bit for each one whose text was compared in this run.
    fn rom_page(
        &self,
        pc: u32,
        bus: &Bus68k<'_>,
        now: &Progress,
        trace: Option<u32>,
        rom: &mut Vec<Arc<Self>>,
        checked: &mut u32,
    ) -> Option<usize> {
        let page = pc & !(PAGE as u32 - 1);
        let text = bus.rom.get(page as usize..)?.get(..PAGE)?;
        // Long ROM scans on the 040 return to RAM before
        // reaching the 020's fallback threshold.
        let threshold = if self.cycles_only { 128 } else { 1023 };
        if now.misses == threshold
            && page != 0
            && trace.is_none()
            && rom.len() < PAGES
            && !rom.iter().any(|r| r.base == page)
            && let Some(r) = Self::compile_page(text, page, bus, self.profile)
        {
            *checked |= 1 << rom.len();
            rom.push(r);
        }
        let index = rom
            .iter()
            .position(|r| r.base == page && r.ram_base == bus.ram_base)?;
        if *checked & (1 << index) == 0 && *rom[index].text != *text {
            return None;
        }
        *checked |= 1 << index;
        Some(index)
    }

    /// Enters `active`, if the guest is in its text, then the shortcuts for
    /// what it returns at.
    fn attempt(
        &self,
        active: &Self,
        cpu: &mut Cpu,
        bus: &mut Bus68k<'_>,
        budget: u32,
        now: &mut Progress,
        probed: &mut bool,
    ) -> Next {
        let pc = cpu.pc.wrapping_sub(active.base);
        let entered = pc < active.text.len() as u32 && eligible(cpu, bus);
        if entered {
            let left = (budget - now.clocks).min(0x4000_0000);
            let (cost, n) = active.enter(cpu, bus, pc, left);
            #[cfg(feature = "bench-waits")]
            crate::cpu::linked::entry(cost < left);
            now.add((cost, n));
            if now.clocks >= budget {
                return Next::Stop;
            }
            if let Some(next) = self.shortcut(cpu, bus, budget, now) {
                active.redirected();
                return next;
            }
            // Yield repeated short exits to trace discovery, which
            // also handles calls to polling routines outside this bank.
            let was_short = if active.cycles_only {
                cost < 128
            } else {
                n < self.profile.idle_steps
            };
            if now.is_waiting(cpu.pc, was_short) {
                active.redirected();
                return Next::Stop;
            }
            if cost > 0 {
                now.misses = 0;
            }
        }
        bus.pins.elapsed = now.clocks;
        if !*probed
            && now.misses >= 32
            && bus.ram.len() == BANK
            && bus
                .rom
                .get(cpu.pc as usize..)
                .is_some_and(|b| matches!(b, [0x4e, 0x40..=0x4f, ..]))
        {
            *probed = true;
            if let Some(run) = super::idle::fold(cpu, bus, budget - now.clocks) {
                if entered {
                    active.redirected();
                }
                now.add(run);
                return Next::Again;
            }
        }
        Next::Interpret
    }

    // A rejected store may start a display scan or a counted
    // loop targeting a second RAM bank. Both paths validate
    // the instructions and range before the first write.
    fn shortcut(
        &self,
        cpu: &mut Cpu,
        bus: &mut Bus68k<'_>,
        budget: u32,
        now: &mut Progress,
    ) -> Option<Next> {
        let at = cpu.pc.wrapping_sub(self.base) as usize;
        let code = self.text.get(at..)?;
        if let Some(run) = display::flat(code, cpu, bus, now.clocks, budget) {
            cpu.pc += run.advance;
            cpu.set_ccr(run.ccr);
            now.add((run.cost, run.steps));
            return Some(Next::Again);
        }
        let is_scatter = matches!(code, [a, b, ..] if a & 0xf1 == 0x10 && b & 0xf8 == 0x80);
        if self.text.len() <= TEXT || !is_scatter {
            return None;
        }
        let branch = cpu.pc.wrapping_add(16);
        let run = super::counted::run(cpu, bus, branch, budget - now.clocks)?;
        now.add(run);
        Some(if bus.text_written && !self.valid(bus) {
            Next::Stop
        } else {
            Next::Again
        })
    }

    /// Runs one instruction outside of the translations. Whether they are
    /// still good.
    fn interpret(
        &self,
        cpu: &mut Cpu,
        bus: &mut Bus68k<'_>,
        budget: u32,
        now: &mut Progress,
    ) -> bool {
        let branch = cpu.pc;
        now.add((cpu.step(bus) + std::mem::take(&mut bus.pins.waits), 1));
        #[cfg(feature = "bench-waits")]
        crate::cpu::linked::step();
        if bus.text_written {
            return false;
        }
        // The boot ROM clears large memory banks between RAM calls.
        // Revalidate the bank before reentering any linked code after
        // a bulk operation, which bypasses the normal bus write path.
        if now.clocks < budget
            && cpu.pc < bus.ram_base
            && branch.wrapping_sub(cpu.pc) <= 64
            && eligible(cpu, bus)
            && let Some(run) = super::counted::run(cpu, bus, branch, budget - now.clocks)
        {
            now.add(run);
            if bus.text_written {
                if !self.valid(bus) {
                    return false;
                }
                bus.text_written = false;
            }
            now.misses = 0;
        }
        now.misses += 1;
        true
    }

    /// Tells the diagnostic counters that no instruction is interpreted after
    /// the last run.
    fn redirected(&self) {
        #[cfg(feature = "rv32-bench")]
        self.native.redirected();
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
                    unchanged(
                        &shadow,
                        actual.expect("the bank should be mapped, as it was before the block")
                    ),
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
        Region::compile(&bus, &crate::eag68k::EAG_040, Some(anchor)).expect("copy region")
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
            diff |= a[k] ^ b[k];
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
        fn jit_profile(&self) -> Option<&'static JitProfile> {
            Some(&crate::jit68k::FAST_RAM)
        }
        fn read(&mut self, _: &mut Pins, _: u32, _: Size) -> u32 {
            unreachable!()
        }
        fn write(&mut self, _: &mut Pins, _: u32, _: Size, _: u32) {
            unreachable!()
        }
    }

    #[test]
    fn a_profile_is_of_a_bank_without_waits_of_its_size() {
        let mut pins = Pins::default();
        let mut io = Decline;
        let mut ram = vec![0; BANK];
        let mut bus = Bus68k::new(0xff_ffff, &mut pins, &mut io).ram(0x0080_0000, &mut ram, 0);
        bus.ram_wait = 1;
        assert!(Region::profile(&bus).is_none());
        bus.ram_wait = 0;
        let is_known = INSTALL.get().is_some();
        assert_eq!(Region::profile(&bus).is_some(), is_known);
        let half = std::mem::take(&mut bus.ram);
        bus.ram = &mut half[..TEXT];
        assert!(Region::profile(&bus).is_none());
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
            profile: &crate::jit68k::FAST_RAM,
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
        let source = emit::Source {
            text: &copies,
            base: 0x8000_0000,
            ram_base: 0x8000_0000,
            ram_size: BANK as u32,
            rom: false,
            anchor: None,
            hash_bytes: 0,
            profile: &crate::jit68k::FAST_RAM,
            classic: None,
        };
        assert!(emit::compile(source).is_err());
    }
}
