//! MC68000 ROM execution. The original bus takes two transfers per long,
//! has a two-word prefetch queue and charges internal clocks separately.
use super::{Bounds, Linked, display, emit};
use crate::bus68k::Bus68k;
use m68k::m68000::{Cpu, RunState};
use std::sync::Arc;

const TEXT: usize = 0x8000;

#[derive(Clone, Copy)]
pub(super) struct Map {
    pub(super) ram: u32,
    pub(super) rom: u32,
    pub(super) count_steps: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Classic {
    rom: Arc<[u8]>,
    base: u32,
    ram_base: u32,
    // The mapped ROM can be a prefix of the backing allocation.
    // All supported maps have whole KiB banks. Keep the cached sizes
    // compact since every 68k machine carries this optional state.
    rom_kib: u8,
    ram_kib: u16,
    count_steps: bool,
    text_len: u16,
    code: Option<Arc<Linked>>,
}

impl Classic {
    pub(crate) fn attach<const N: usize>(bus: &mut Bus68k<'_>, rom: &Arc<[u8; N]>, base: u32) {
        Self::attach_rom(bus, &rom[..], base, false, || rom.clone());
    }

    /// The Berlin has one linear 512 KiB RAM bank. Its timebase also
    /// reports instruction counts, so x9 must remain the step counter.
    pub(crate) fn attach_berlin(bus: &mut Bus68k<'_>, rom: &Arc<[u8]>) {
        if bus.ram_base == 0x80_0000 && bus.ram.len() == 0x8_0000 && bus.rom.len() == 0x2_0000 {
            Self::attach_rom(bus, rom, 0, true, || rom.clone());
        }
    }

    pub(crate) fn counts_steps(&self) -> bool {
        self.count_steps
    }

    fn attach_rom(
        bus: &mut Bus68k<'_>,
        rom: &[u8],
        base: u32,
        count_steps: bool,
        retain: impl FnOnce() -> Arc<[u8]>,
    ) {
        // Include both the low interrupt and polling code and the high
        // search routines on a 128 KiB ROM starting at the reset vectors.
        // The extra step increments in the Berlin programs would put
        // the full 44 KiB beyond the signed RV32 jump range.
        let len = if count_steps {
            0xac00
        } else if base == 0 && bus.rom.len() == 0x20000 {
            0xb000
        } else {
            TEXT
        };
        if super::INSTALL.get().is_none()
            || bus.rom_wait != 0
            || bus.ram_wait != 0
            || bus.mask != 0xffffff
            || (!count_steps && !matches!(bus.ram.len(), 0x4000 | 0x8000))
            || bus.ram_base < bus.rom.len() as u32
            || bus.ram_base + bus.ram.len() as u32 > 0x1000000
            || !matches!(bus.rom.len(), 0x10000 | 0x20000)
            || bus.rom.as_ptr() != rom.as_ptr()
            || base as usize + len + 4 > bus.rom.len()
        {
            return;
        }
        let cache = &mut bus.pins.classic;
        if !cache.as_ref().is_some_and(|c| {
            c.rom.as_ptr() == bus.rom.as_ptr()
                && c.base == base
                && c.ram_base == bus.ram_base
                && usize::from(c.rom_kib) * 1024 == bus.rom.len()
                && usize::from(c.ram_kib) * 1024 == bus.ram.len()
                && c.count_steps == count_steps
        }) {
            let map = Map {
                ram: bus.ram.len() as u32,
                rom: bus.rom.len() as u32,
                count_steps,
            };
            let code = emit::compile(emit::Source {
                text: &bus.rom[base as usize..base as usize + len],
                base,
                ram_base: bus.ram_base,
                ram_size: map.ram,
                rom: true,
                anchor: None,
                hash_bytes: 0,
                profile: &crate::jit68k::FAST_RAM,
                classic: Some(map),
            })
            // The interpreter goes on alone with what cannot be translated.
            .ok()
            .and_then(|compiled| {
                let bounds = Bounds {
                    text: len as u32,
                    bank: bus.ram.len(),
                    rom_bytes: bus.rom.len(),
                    window_bytes: 0,
                    cpu: "68000",
                };
                compiled.image(bounds).publish()
            });
            *cache = Some(Self {
                rom: retain(),
                base,
                ram_base: bus.ram_base,
                rom_kib: (map.rom / 1024) as u8,
                ram_kib: (map.ram / 1024) as u16,
                count_steps,
                text_len: len as u16,
                code: code.map(Arc::new),
            });
        }
        bus.classic = true;
    }

    // Keep registers in the native frame across adjacent V5 rendezvous.
    // Interrupts, I/O, resets and leaving the run materialize the CPU.
    #[cfg_attr(not(feature = "m68k-jit-check"), inline(always))]
    pub(crate) fn run(
        &self,
        cpu: &mut Cpu,
        bus: &mut Bus68k<'_>,
        cycles: u32,
        frame: &mut Frame,
    ) -> (u32, u32) {
        // A live frame has already passed the prefetch and trace checks.
        // Keep the common case of one complete native slice out of the
        // interpreter loop, including its initial register saves. Linked
        // checks the PC and bank bounds immediately before dispatch.
        if cycles != 0
            && frame.live
            && masked(cpu, bus.pins.ipl)
            && let Some(code) = &self.code
        {
            cpu.set_ipl(bus.pins.ipl);
            let (clocks, steps) = self.enter(code, cpu, bus, cycles.min(0x40000000), frame, None);
            if clocks >= cycles {
                return (clocks, steps);
            }
            let (total, extra) = self.after_native(cpu, bus, frame, clocks, cycles);
            return (total, steps + extra);
        }
        self.resume(cpu, bus, frame, cycles, 0, 0)
    }

    #[inline(never)]
    pub(crate) fn after_native(
        &self,
        cpu: &mut Cpu,
        bus: &mut Bus68k<'_>,
        frame: &mut Frame,
        clocks: u32,
        cycles: u32,
    ) -> (u32, u32) {
        let (cost, steps) = if let Some(run) = self.scan(bus, frame, clocks, cycles) {
            (run.cost, run.steps)
        } else {
            (self.step(cpu, bus, frame, clocks), 1)
        };
        self.resume(cpu, bus, frame, cycles, clocks + cost, steps)
    }

    #[inline(always)]
    fn step(&self, cpu: &mut Cpu, bus: &mut Bus68k<'_>, frame: &mut Frame, clocks: u32) -> u32 {
        self.flush(cpu, frame);
        bus.pins.elapsed = clocks;
        #[cfg(feature = "bench-waits")]
        let start = crate::follow::stamp();
        let cost = cpu.step(bus) + std::mem::take(&mut bus.pins.waits);
        #[cfg(feature = "bench-waits")]
        crate::follow::record_cycles(3, start, 0);
        cost
    }

    #[inline(never)]
    fn resume(
        &self,
        cpu: &mut Cpu,
        bus: &mut Bus68k<'_>,
        frame: &mut Frame,
        cycles: u32,
        mut clocks: u32,
        mut steps: u32,
    ) -> (u32, u32) {
        while clocks < cycles {
            cpu.set_ipl(bus.pins.ipl);
            let pc = if frame.live {
                frame.regs[16]
            } else {
                cpu.pc.wrapping_sub(self.base)
            };
            if pc < u32::from(self.text_len)
                && pc & 1 == 0
                && masked(cpu, bus.pins.ipl)
                && (frame.live
                    || (!matches!(cpu.prefetch()[0],0x4e40..=0x4e4f|0x4e60..=0x4e6f|0x4e73)
                        && cycles - clocks > 8
                        && cpu.sr() & 0x8000 == 0
                        && cpu.run_state() == RunState::Running
                        && cpu.prefetch() == queue(bus.rom, cpu.pc)))
                && let Some(code) = &self.code
            {
                let left = (cycles - clocks).min(0x40000000);
                let (cost, n) = self.enter(code, cpu, bus, left, frame, None);
                clocks += cost;
                steps += n;
                if clocks >= cycles {
                    break;
                }
                if let Some(run) = self.scan(bus, frame, clocks, cycles) {
                    clocks += run.cost;
                    steps += run.steps;
                    continue;
                }
            }
            clocks += self.step(cpu, bus, frame, clocks);
            steps += 1;
        }
        (clocks, steps)
    }

    // A failed memory access can start a scan. Keep the register frame
    // live, but leave the ROM slicing and scan setup off the fast path.
    #[inline(never)]
    fn scan(
        &self,
        bus: &mut Bus68k<'_>,
        frame: &mut Frame,
        clocks: u32,
        cycles: u32,
    ) -> Option<display::Run> {
        let pc = frame.regs[16];
        let base = self.base as usize;
        let seq = self.rom[base..base + usize::from(self.text_len)].get(pc as usize..)?;
        let run = if seq.first().is_some_and(|hi| hi & 0xf1 == 0xc1) {
            mask_entry(seq, &mut frame.regs, bus, cycles.checked_sub(clocks)?)?
        } else {
            let extend = frame.regs[19] as u16;
            let (d, a) = frame.regs.split_at_mut(8);
            display::shift(
                seq,
                d,
                &mut a[..7],
                bus,
                clocks,
                cycles,
                display::Timing::Classic { extend },
            )?
        };
        super::pack(&mut frame.regs, pc + run.advance, 0, run.ccr);
        frame.live = true;
        #[cfg(feature = "rv32-bench")]
        self.code.as_ref().expect("native return").redirected();
        Some(run)
    }

    #[inline]
    pub(crate) fn run_private(
        &self,
        cpu: &mut Cpu,
        bus: &mut Bus68k<'_>,
        left: u32,
        frame: &mut Frame,
        flow: &crate::eag68k::Handoff<'_>,
    ) -> Option<u32> {
        if frame.live
            && bus.pins.ipl == 0
            && let Some(code) = &self.code
        {
            cpu.set_ipl(0);
            return Some(self.enter(code, cpu, bus, left, frame, Some(flow)).0);
        }
        None
    }

    #[cfg_attr(not(feature = "m68k-jit-check"), inline(always))]
    fn enter(
        &self,
        code: &Linked,
        cpu: &mut Cpu,
        bus: &mut Bus68k<'_>,
        left: u32,
        state: &mut Frame,
        flow: Option<&crate::eag68k::Handoff<'_>>,
    ) -> (u32, u32) {
        #[cfg(feature = "m68k-jit-check")]
        let saved = {
            let mut reference = cpu.clone();
            if state.live {
                self.restore(&mut reference, &state.regs);
            }
            (reference, bus.ram.to_vec())
        };
        let frame = &mut state.regs;
        if state.live {
            frame[17] = left;
            frame[18] = 0;
        } else {
            frame[..8].copy_from_slice(&cpu.d);
            frame[8..15].copy_from_slice(&cpu.a);
            frame[15] = cpu.a7();
            super::pack(frame, cpu.pc.wrapping_sub(self.base), left, cpu.sr() & 31);
        }
        // The two V5 CPUs observe different ports. Only the matching
        // address may use the snapshot, which expires on every return.
        frame[22] = bus.link_status().0;
        #[cfg(feature = "bench-waits")]
        let start = crate::follow::stamp();
        let left = if let Some(flow) = flow {
            code.enter_v5(frame, bus.ram, bus.rom, flow);
            left + flow.extension()
        } else {
            code.enter(frame, bus.ram, bus.rom, None);
            left
        };
        #[cfg(feature = "bench-waits")]
        crate::follow::record_cycles(0, start, flow.map_or(0, |f| f.timing[0].get()));
        let cost = left.wrapping_sub(frame[17]);
        state.live |= cost != 0;
        #[cfg(feature = "m68k-jit-check")]
        {
            let mut actual = cpu.clone();
            if state.live {
                self.restore(&mut actual, frame)
            }
            check(saved, bus, &actual, cost, frame[18], left);
        }
        (cost, frame[18])
    }
    pub(crate) fn live_pc_a5(&self, state: &Frame) -> Option<(u32, u32)> {
        state
            .live
            .then(|| (self.base + state.regs[16], state.regs[13]))
    }

    pub(crate) fn flush(&self, cpu: &mut Cpu, state: &mut Frame) {
        if state.live {
            self.restore(cpu, &state.regs);
            state.live = false;
        }
    }
    fn restore(&self, cpu: &mut Cpu, frame: &[u32; 23]) {
        cpu.d.copy_from_slice(&frame[..8]);
        cpu.a.copy_from_slice(&frame[8..15]);
        if cpu.sr() & 0x2000 != 0 {
            cpu.ssp = frame[15]
        } else {
            cpu.usp = frame[15]
        }
        cpu.set_sr((cpu.sr() & !31) | super::flags(frame));
        cpu.pc = self.base + frame[16];
        cpu.set_prefetch(queue(&self.rom, cpu.pc));
        cpu.clear_nmi_latch();
    }
}

// Native blocks cannot change the interrupt mask. A held request below
// or at that mask can stay pending until the next interpreter boundary.
// Always let the CPU handle the level-seven edge detector.
#[inline]
fn masked(cpu: &Cpu, level: u8) -> bool {
    level < 7 && level <= ((cpu.sr() >> 8) & 7) as u8
}

#[derive(Default)]
pub(crate) struct Frame {
    regs: [u32; 23],
    live: bool,
}

fn queue(rom: &[u8], pc: u32) -> [u16; 2] {
    let b = &rom[pc as usize..];
    [
        u16::from_be_bytes([b[0], b[1]]),
        u16::from_be_bytes([b[2], b[3]]),
    ]
}

#[cfg(feature = "m68k-jit-check")]
fn check(
    (mut c, mut ram): (Cpu, Vec<u8>),
    bus: &Bus68k<'_>,
    cpu: &Cpu,
    cost: u32,
    n: u32,
    left: u32,
) {
    use crate::bus68k::{Io68k, Pins};
    struct NoIo(u32);
    impl Io68k for NoIo {
        fn read(&mut self, _: &mut Pins, a: u32, size: m68k::Size) -> u32 {
            assert_ne!(self.0, u32::MAX);
            let (port, status) = (self.0 >> 8, self.0 as u8);
            assert_eq!((a, size), (port, m68k::Size::Byte));
            status.into()
        }
        fn write(&mut self, _: &mut Pins, a: u32, _: m68k::Size, _: u32) {
            panic!("write {a:x}")
        }
    }
    let mut pins = Pins::default();
    let mut io = NoIo(bus.link_status().0);
    let mut b = Bus68k::new(bus.mask, &mut pins, &mut io)
        .rom(0, bus.rom, 0)
        .ram(bus.ram_base, &mut ram, 0);
    let pc = c.pc;
    let mut used = 0;
    for _ in 0..n {
        assert!(used < left, "deadline {pc:x}");
        used += c.step(&mut b)
    }
    assert_eq!(
        used,
        cost,
        "at {pc:x} {:04x} to {:x} n={n}",
        queue(bus.rom, pc)[0],
        cpu.pc
    );
    assert_eq!(
        (
            c.pc,
            c.d,
            c.a,
            c.ssp,
            c.usp,
            c.sr(),
            c.prefetch(),
            c.run_state()
        ),
        (
            cpu.pc,
            cpu.d,
            cpu.a,
            cpu.ssp,
            cpu.usp,
            cpu.sr(),
            cpu.prefetch(),
            cpu.run_state()
        ),
        "at {pc:x} {:04x} n={n}",
        queue(bus.rom, pc)[0]
    );
    assert!(ram == bus.ram, "RAM at {pc:x}");
}

// Additional internal clocks on top of word fetches and data transfers.
// Reject forms with different semantics or data-dependent timing unless
// the emitter accounts for those paths separately.
pub(super) fn internal(op: u32) -> Option<u32> {
    let ea = op & 63;
    let size = op >> 6 & 3;
    let reg = ea < 16 || ea == 60;
    let g = op >> 12;
    Some(match op {
        0x44fc => 8, // MOVE #imm,CCR idles and refills the prefetch queue.
        0x4e75 | 0x4e90..=0x4e97 | 0x4ed0..=0x4ed7 => 4,
        0x4efb => 4,
        0x4ac0..=0x4aff | 0x5ac0..=0x5ac7 | 0x57c8..=0x57cf => return None,
        0x50c0..=0x50ff => {
            if ea < 8 {
                2
            } else {
                4
            }
        }
        0x51c8..=0x51cf => 2,
        0x4a00..=0x4abf if (8..16).contains(&ea) || ea >= 58 => return None,
        0x4200..=0x42bf if ea >= 16 => {
            if size == 2 {
                8
            } else {
                4
            }
        }
        0x4200..=0x42bf if size == 2 => 2,
        _ if op & 0xf1c0 == 0x41c0 && matches!(ea, 48..=55 | 59) => 2,
        _ if matches!(op & 0xf1f8, 0xc140 | 0xc148 | 0xc188) => 2,
        // The emitter adds two further clocks for changes in the high word.
        _ if g == 0 && (op & 256 != 0 || op >> 8 == 8) && ea < 8 => {
            if size == 2 {
                4
            } else {
                2
            }
        }
        _ if g == 0 && size == 2 && ea < 8 => {
            if op >> 8 == 12 {
                2
            } else {
                4
            }
        }
        _ if g == 5 && ea < 16 && (ea >= 8 || size == 2) => 4,
        _ if g == 11 && (size == 3 || size == 2 && op & 256 == 0) => 2,
        _ if matches!(g, 9 | 13) && size == 3 => {
            if reg || op & 256 == 0 {
                4
            } else {
                2
            }
        }
        _ if matches!(g, 8 | 9 | 11 | 12 | 13) && size == 2 && (op & 256 == 0 || ea < 8) => {
            if reg {
                4
            } else {
                2
            }
        }
        _ if g == 14 && op & 32 == 0 => {
            2 + 2 * u32::from(size == 2) + 2 * (((op >> 9).wrapping_sub(1) & 7) + 1)
        }
        _ => 0,
    })
}

#[cfg(feature = "m68k-jit-check")]
pub fn check_classic() -> usize {
    use crate::bus68k::{Io68k, Pins};
    struct NoIo;
    impl Io68k for NoIo {
        fn read(&mut self, _: &mut Pins, _: u32, _: m68k::Size) -> u32 {
            unreachable!()
        }
        fn write(&mut self, _: &mut Pins, _: u32, _: m68k::Size, _: u32) {
            unreachable!()
        }
    }
    {
        // MOVE.L D0,(A0) / MOVE.L (A0),D1 / NOP at the end of Berlin RAM.
        // Check the native entry directly so interpreter fallback cannot mask a miss.
        let mut rom = vec![0xff; 0x20000];
        rom[0x100..0x106].copy_from_slice(&[0x20, 0x80, 0x22, 0x10, 0x4e, 0x71]);
        let rom: Arc<[u8]> = rom.into();
        let mut ram = vec![0; 0x80000];
        let mut pins = Pins::default();
        let mut io = NoIo;
        let mut bus = Bus68k::new(0xffffff, &mut pins, &mut io)
            .rom(0, &rom, 0)
            .ram(0x800000, &mut ram, 0);
        Classic::attach_berlin(&mut bus, &rom);
        let jit = bus.pins.classic.take().expect("Berlin test ROM");
        assert!(jit.counts_steps());
        let mut c = Cpu::new();
        c.pc = 0x100;
        c.set_prefetch(queue(&rom, c.pc));
        c.a[0] = 0x87fffc;
        c.d[0] = 0x12345678;
        let mut frame = Frame::default();
        let result = jit.enter(
            jit.code.as_ref().expect("Berlin test block"),
            &mut c,
            &mut bus,
            28,
            &mut frame,
            None,
        );
        jit.flush(&mut c, &mut frame);
        assert_eq!(result, (28, 3));
        assert_eq!(c.d[1], c.d[0]);
        assert_eq!(&bus.ram[0x7fffc..], &c.d[0].to_be_bytes());
    }
    let mut ram = vec![0x83; 0x4000];
    let mut supported = 0;
    {
        let mut rom = vec![0xff; 0x20000];
        for pair in rom[0x4100..0x4130].as_chunks_mut::<2>().0 {
            pair.copy_from_slice(&[0x4e, 0x71]);
        }
        rom[0x411e..0x4122].copy_from_slice(&[0x30, 0x3c, 0x12, 0x34]);
        let rom: Arc<[u8; 131072]> = Arc::<[u8]>::from(rom).try_into().expect("128 KiB test ROM");
        let mut pins = Pins::default();
        let mut io = NoIo;
        let mut bus = Bus68k::new(0xffffff, &mut pins, &mut io)
            .rom(0, &rom[..], 0)
            .ram(0x104000, &mut ram, 0);
        Classic::attach(&mut bus, &rom, 0);
        let jit = bus.pins.classic.take().expect("primary test ROM");
        crate::eag68k::Handoff::check_primary(|flow, pc| {
            let mut c = Cpu::new();
            c.pc = pc;
            c.set_prefetch(queue(&rom[..], c.pc));
            jit.enter(
                jit.code.as_ref().expect("primary test block"),
                &mut c,
                &mut bus,
                crate::eag68k::LINK_SLICE,
                &mut Frame::default(),
                Some(flow),
            )
            .0
        });
    }
    for root in (0..65536).step_by(1024) {
        let mut rom = vec![0xff; 0x10000];
        for i in 0..1024 {
            rom[i * 12..i * 12 + 2].copy_from_slice(&((root + i) as u16).to_be_bytes());
            rom[i * 12 + 2..i * 12 + 6].copy_from_slice(&[0, 4, 0, 8]);
        }
        // All 16 registers including the addressing register and A7.
        // Exercise a negative displacement and word-aligned longwords.
        if root == 0x4800 {
            rom[0x4000..0x4006].copy_from_slice(&[0x48, 0xe8, 0xff, 0xff, 0xff, 0xfe]);
            rom[0x4010..0x4016].copy_from_slice(&[0x4c, 0xe8, 0xff, 0xff, 0xff, 0xfe]);
            // A word-aligned stack with all registers except A7.
            rom[0x4020..0x4024].copy_from_slice(&[0x48, 0xe7, 0xff, 0xfe]);
            rom[0x4030..0x4034].copy_from_slice(&[0x4c, 0xdf, 0x7f, 0xff]);
            for ccr in 0..32 {
                let at = 0x4200 + 4 * ccr;
                rom[at..at + 4].copy_from_slice(&[0x44, 0xfc, 0xff, 0xe0 | ccr as u8]);
            }
            // 24 NOPs take 96 clocks. The unsupported word after them
            // ends a resumed slice before it could wait for another peer.
            for pair in rom[0x4100..0x4130].as_chunks_mut::<2>().0 {
                pair.copy_from_slice(&[0x4e, 0x71]);
            }
        }
        let rom: Arc<[u8; 65536]> = Arc::<[u8]>::from(rom).try_into().expect("64 KiB test ROM");
        let mut pins = Pins::default();
        let mut io = NoIo;
        let mut bus = Bus68k::new(0xffffff, &mut pins, &mut io)
            .rom(0, &rom[..], 0)
            .ram(0x44000, &mut ram, 0);
        Classic::attach(&mut bus, &rom, 0);
        let jit = bus.pins.classic.take().expect("test ROM attached");
        if root == 0x4800 {
            crate::eag68k::Handoff::check(|flow| {
                let mut c = Cpu::new();
                c.pc = 0x4100;
                c.set_prefetch(queue(&rom[..], c.pc));
                jit.enter(
                    jit.code.as_ref().expect("worker test block"),
                    &mut c,
                    &mut bus,
                    crate::eag68k::LINK_SLICE,
                    &mut Frame::default(),
                    Some(flow),
                )
                .0
            });
            for pc in (0x4200..0x4280).step_by(4) {
                let mut c = Cpu::new();
                c.pc = pc;
                c.set_prefetch(queue(&rom[..], pc));
                c.set_sr(0x271f);
                let run = jit.enter(
                    jit.code.as_ref().expect("MOVE to CCR test block"),
                    &mut c,
                    &mut bus,
                    1,
                    &mut Frame::default(),
                    None,
                );
                assert_eq!(run, (16, 1));
            }
            for (pc, end) in [
                (0x4000, 0x47fc0),
                (0x4010, 0x47fbe),
                (0x4020, 0x47fc4),
                (0x4030, 0x47fc2),
            ] {
                for addr in [0x43ffe, 0x44000, 0x44001, 0x44002, end, end + 2] {
                    let mut c = Cpu::new();
                    c.pc = pc;
                    c.set_prefetch(queue(&rom[..], pc));
                    c.set_sr(0x201f);
                    c.a[0] = addr + 2;
                    c.ssp = if pc == 0x4020 { addr + 60 } else { addr };
                    c.d = std::array::from_fn(|r| 0x12345670 + r as u32);
                    let (_, n) = jit.enter(
                        jit.code.as_ref().expect("MOVEM test block"),
                        &mut c,
                        &mut bus,
                        1,
                        &mut Frame::default(),
                        None,
                    );
                    // A restore also reads the word following the mask's data.
                    assert_eq!(n == 1, (0x44000..=end).contains(&addr) && addr & 1 == 0);
                }
            }
        }
        for i in 0..1024 {
            let pc = i * 12;
            let mut c = Cpu::new();
            c.pc = pc;
            c.set_prefetch(queue(&rom[..], pc));
            c.set_sr(0x2000 | i as u16 & 31);
            c.d = [
                4, 0xffffffff, 0x7fff, 0x8000, 0x7fffffff, 0x80000000, 0x7f, 0x80,
            ];
            c.a = std::array::from_fn(|r| 0x45000 + 64 * r as u32);
            c.ssp = 0x46000;
            let (_, n) = jit.enter(
                jit.code.as_ref().expect("test ROM compiled"),
                &mut c,
                &mut bus,
                1,
                &mut Frame::default(),
                None,
            );
            assert!(n <= 1);
            supported += n as usize;
        }
    }
    supported
}

// A 68000 hash-table sweep can leave the linked primary RAM window on
// every iteration. Batch taken branches in the same linear bank, then
// execute the exact prefix of the last iteration up to the deadline.
fn mask_entry(
    seq: &[u8],
    regs: &mut [u32; 23],
    bus: &mut Bus68k<'_>,
    left: u32,
) -> Option<display::Run> {
    // AND.W Ds,(An) / ADDQ.W #stride,An / SUBQ.L #1,Dc / BPL.S -8.
    let &[hi, lo, add, dst, 0x53, sub, 0x6a, 0xf8, ..] = seq else {
        return None;
    };
    if hi & 0xf1 != 0xc1
        || lo & 0xf8 != 0x50
        || add & 0xf1 != 0x50
        || dst != 0x48 | (lo & 7)
        || sub & 0xf8 != 0x80
        || left == 0
    {
        return None;
    }
    let source = usize::from(hi >> 1 & 7);
    let addr = 8 + usize::from(lo & 7);
    let counter = usize::from(sub & 7);
    let to = regs[addr];
    if to & 1 != 0 || to > bus.mask || (to.wrapping_sub(bus.ram_base) as usize) < bus.ram.len() {
        return None;
    }
    let mut span = bus.mask - to + 1;
    if to < bus.ram_base {
        span = span.min(bus.ram_base - to);
    }
    let (data, 0) = bus.writable(to)? else {
        return None;
    };
    let stride = ((add >> 1).wrapping_sub(1) & 7) + 1;
    let len = data.len().min(span as usize);
    let mut data = &mut data[..len];
    let mut taken = 0;
    if stride & 1 == 0 && source != counter && regs[counter] <= 0x8000_0000 && len >= 2 {
        // A taken SUBQ/BPL clears X and leaves the mask unchanged. Reserve
        // a complete word for the final AND, even at a bank boundary.
        let step = usize::from(stride);
        taken = ((left - 1) / 38)
            .min(regs[counter])
            .min(((len - 2) / step) as u32);
        let bytes = taken as usize * step;
        let (prefix, rest) = data.split_at_mut(bytes);
        let [hi, lo] = (regs[source] as u16).to_be_bytes();
        for slot in prefix.chunks_exact_mut(step) {
            slot[0] &= hi;
            slot[1] &= lo;
        }
        data = rest;
        regs[addr] += bytes as u32;
        regs[counter] -= taken;
    }
    let left = left - 38 * taken;
    let word = data.first_chunk_mut::<2>()?;
    let result = u16::from_be_bytes(*word) & regs[source] as u16;
    *word = result.to_be_bytes();
    let mut run = display::Run {
        cost: 12,
        steps: 1,
        advance: 2,
        ccr: (if taken == 0 {
            super::flags(regs) & 16
        } else {
            0
        }) | (result >> 15 << 3)
            | (u16::from(result == 0) << 2),
    };
    if left > 12 {
        regs[addr] = regs[addr].wrapping_add(u32::from(stride));
        run.cost = 20;
        run.steps = 2;
        run.advance = 4;
    }
    if left > 20 {
        let old = regs[counter];
        let value = old.wrapping_sub(1);
        regs[counter] = value;
        run.ccr = match old {
            0 => 0x19,
            1 => 4,
            0x8000_0000 => 2,
            _ => (value >> 31) as u16 * 8,
        };
        run.cost = 28;
        run.steps = 3;
        run.advance = 6;
        if left > 28 {
            let taken = value as i32 >= 0;
            run.cost += if taken { 10 } else { 8 };
            run.steps = 4;
            run.advance = if taken { 0 } else { 8 };
        }
    }
    run.cost += taken * 38;
    run.steps += taken * 4;
    Some(run)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus68k::{Io68k, Pins};

    struct NoIo;
    impl Io68k for NoIo {
        fn read(&mut self, _: &mut Pins, _: u32, _: m68k::Size) -> u32 {
            unreachable!()
        }
        fn write(&mut self, _: &mut Pins, _: u32, _: m68k::Size, _: u32) {
            unreachable!()
        }
    }

    #[test]
    fn mask_sweep_requires_a_complete_loop_and_a_linear_word() {
        let mut pins = Pins::default();
        let mut io = NoIo;
        let mut ram = [0xaa; 16];
        let mut extra = [0xab; 4];
        let mut mirror = [0xcd; 4];
        let mut bus = Bus68k::new(0xffffff, &mut pins, &mut io)
            .ram(0x1000, &mut ram, 0)
            .ram(0x2000, &mut extra, 0)
            .mirror(0x3000, 8, &mut mirror);
        let mut code = [0xcd, 0x51, 0x50, 0x49, 0x53, 0x85, 0x6a, 0xf8];
        for addr in [0x1000, 0x2001, 0x2004, 0x3000, 0x1002000] {
            let mut regs = [0; 23];
            regs[9] = addr;
            let before = regs;
            assert!(mask_entry(&code, &mut regs, &mut bus, 64).is_none());
            assert_eq!(regs, before);
        }
        let mut regs = [0; 23];
        regs[9] = 0x2000;
        assert!(mask_entry(&code, &mut regs, &mut bus, 0).is_none());
        code[7] = 0xfa;
        assert!(mask_entry(&code, &mut regs, &mut bus, 64).is_none());
        assert_eq!(extra, [0xab; 4]);
        assert_eq!(ram, [0xaa; 16]);
        assert_eq!(mirror, [0xcd; 4]);
    }

    #[test]
    fn mask_sweep_leaves_misaligned_or_changing_operands_to_the_next_entry() {
        let mut pins = Pins::default();
        let mut io = NoIo;
        let mut ram = [0; 16];
        let mut extra = [0xff; 32];
        let mut bus = Bus68k::new(0xffffff, &mut pins, &mut io)
            .ram(0x1000, &mut ram, 0)
            .ram(0x2000, &mut extra, 0);
        for (src, add, stride) in [(0xcd, 0x52, 1), (0xcb, 0x54, 2)] {
            let seq = [src, 0x51, add, 0x49, 0x53, 0x85, 0x6a, 0xf8];
            let mut regs = [0; 23];
            regs[9] = 0x2000;
            regs[5] = 5;
            regs[6] = 0xffff;
            let run = mask_entry(&seq, &mut regs, &mut bus, 200).expect("one aligned iteration");
            assert_eq!((run.steps, run.cost, run.advance), (4, 38, 0));
            assert_eq!((regs[5], regs[9]), (4, 0x2000 + stride));
        }
        assert_eq!(&extra[..2], &[0, 5]);
        assert_eq!(extra[2..], [0xff; 30]);
    }

    #[test]
    fn mask_sweep_matches_each_68000_boundary() {
        let seq = [
            0xcd, 0x51, 0x50, 0x49, 0x53, 0x85, 0x6a, 0xf8, 0x4e, 0x71, 0x4e, 0x71,
        ];
        for count in [0, 1, 2, 5, 0x8000_0000, 0x8000_0001, 0xffff_ffff] {
            for mask in [0, 0x7f01, 0xffff] {
                for left in [
                    1, 12, 13, 20, 21, 28, 29, 38, 39, 50, 51, 58, 59, 66, 67, 76, 77, 114, 400,
                ] {
                    let mut pins = Pins::default();
                    let mut io = NoIo;
                    let mut ram = [0; 16];
                    let mut extra = [0xab; 44];
                    let mut bus = Bus68k::new(0xffffff, &mut pins, &mut io)
                        .rom(0, &seq, 0)
                        .ram(0x1000, &mut ram, 0)
                        .ram(0x2000, &mut extra, 0);
                    let mut cpu = Cpu::new();
                    cpu.set_sr(0x201f);
                    cpu.set_prefetch(queue(&seq, 0));
                    cpu.a[1] = 0x2002;
                    cpu.d[5] = count;
                    cpu.d[6] = mask;
                    let mut regs = [0; 23];
                    regs[9] = cpu.a[1];
                    regs[..8].copy_from_slice(&cpu.d);
                    super::super::pack(&mut regs, 0, left, 0x1f);
                    let run = mask_entry(&seq, &mut regs, &mut bus, left)
                        .expect("recognized mask loop in secondary RAM");
                    let word = bus.writable(0x2002).expect("mapped secondary RAM").0;
                    let got = word.to_vec();
                    word.fill(0xab);
                    let mut clocks = 0;
                    let mut steps = 0;
                    while clocks < left && cpu.pc < 8 && (cpu.pc != 0 || cpu.a[1] < 0x202c) {
                        clocks += cpu.step(&mut bus);
                        steps += 1;
                    }
                    assert_eq!(
                        (run.cost, run.steps, run.advance, run.ccr),
                        (clocks, steps, cpu.pc, cpu.sr() & 31)
                    );
                    assert_eq!(regs[9], cpu.a[1]);
                    assert_eq!(regs[..8], cpu.d);
                    assert_eq!(got, extra[2..]);
                }
            }
        }
    }
}
