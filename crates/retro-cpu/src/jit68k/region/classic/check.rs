//! The translated ROMs against the interpreter, to which [`Classic::enter`] compares each entry:
//! every opcode, both ends of the memories, and what two processors hand over to one another.
use super::{Classic, Frame, queue};
use crate::bus68k::link::{Handoff, LINK_SLICE};
use crate::bus68k::{Bus68k, Io68k, Pins};
use m68k::m68000::Cpu;
use std::sync::Arc;

struct NoIo;
impl Io68k for NoIo {
    fn read(&mut self, _: &mut Pins, _: u32, _: m68k::Size) -> u32 {
        unreachable!()
    }
    fn write(&mut self, _: &mut Pins, _: u32, _: m68k::Size, _: u32) {
        unreachable!()
    }
}

const NOP: [u8; 2] = [0x4e, 0x71];

/// How many instructions the translation of every opcode ran.
pub fn check_classic() -> usize {
    check_berlin();
    // What the opcodes of one ROM leave in the RAM is what those of the next find.
    let mut ram = vec![0x83; 0x4000];
    check_primary(&mut ram);
    (0..=0xffff)
        .step_by(1024)
        .map(|root| check_opcodes(root, &mut ram))
        .sum()
}

/// The processor about to run the instruction at `pc`.
fn at(rom: &[u8], pc: u32) -> Cpu {
    let mut c = Cpu::new();
    c.pc = pc;
    c.set_prefetch(queue(rom, pc));
    c
}

impl Classic {
    /// Runs the translation directly, so that the interpreter cannot mask a miss.
    fn run_native(
        &self,
        c: &mut Cpu,
        bus: &mut Bus68k<'_>,
        cycles: u32,
        flow: Option<&Handoff<'_>>,
    ) -> (u32, u32) {
        let code = self.code.as_ref().expect("a translated ROM");
        self.enter(code, c, bus, cycles, &mut Frame::default(), flow)
    }
}

/// MOVE.L D0,(A0) / MOVE.L (A0),D1 / NOP at the end of Berlin RAM.
fn check_berlin() {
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
    let mut c = at(&rom, 0x100);
    c.a[0] = 0x87fffc;
    c.d[0] = 0x12345678;
    let mut frame = Frame::default();
    let code = jit.code.as_ref().expect("Berlin test block");
    let result = jit.enter(code, &mut c, &mut bus, 28, &mut frame, None);
    jit.flush(&mut c, &mut frame);
    assert_eq!(result, (28, 3));
    assert_eq!(c.d[1], c.d[0]);
    assert_eq!(&bus.ram[0x7fffc..], &c.d[0].to_be_bytes());
}

fn check_primary(ram: &mut [u8]) {
    let mut rom = crate::bus68k::filled::<0x20000>(0xff);
    rom[0x4100..0x4130].copy_from_slice(&NOP.repeat(24));
    rom[0x411e..0x4122].copy_from_slice(&[0x30, 0x3c, 0x12, 0x34]);
    let rom: Arc<[u8; 0x20000]> = rom.into();
    let mut pins = Pins::default();
    let mut io = NoIo;
    let mut bus = Bus68k::new(0xffffff, &mut pins, &mut io)
        .rom(0, &rom[..], 0)
        .ram(0x104000, ram, 0);
    Classic::attach(&mut bus, &rom, 0);
    let jit = bus.pins.classic.take().expect("primary test ROM");
    Handoff::check_primary(|flow, pc| {
        let mut c = at(&rom[..], pc);
        jit.run_native(&mut c, &mut bus, LINK_SLICE, Some(flow)).0
    });
}

/// The 1024 opcodes from `root` on, each with the same words after it.
fn check_opcodes(root: u16, ram: &mut [u8]) -> usize {
    let mut rom = crate::bus68k::filled::<0x10000>(0xff);
    for (op, place) in (root..=0xffff).zip(rom[..0x3000].as_chunks_mut::<12>().0) {
        place[..2].copy_from_slice(&op.to_be_bytes());
        place[2..6].copy_from_slice(&[0, 4, 0, 8]);
    }
    if root == 0x4800 {
        write_chosen(&mut rom[..]);
    }
    let rom: Arc<[u8; 0x10000]> = rom.into();
    let mut pins = Pins::default();
    let mut io = NoIo;
    let mut bus = Bus68k::new(0xffffff, &mut pins, &mut io)
        .rom(0, &rom[..], 0)
        .ram(0x44000, ram, 0);
    Classic::attach(&mut bus, &rom, 0);
    let jit = bus.pins.classic.take().expect("test ROM attached");
    if root == 0x4800 {
        check_chosen(&jit, &rom[..], &mut bus);
    }
    let mut supported = 0;
    for i in 0..1024 {
        let mut c = at(&rom[..], u32::from(i) * 12);
        c.set_sr(0x2000 | i & 31);
        c.d = [
            4, 0xffffffff, 0x7fff, 0x8000, 0x7fffffff, 0x80000000, 0x7f, 0x80,
        ];
        c.a = std::array::from_fn(|r| 0x45000 + 64 * r as u32);
        c.ssp = 0x46000;
        let (_, n) = jit.run_native(&mut c, &mut bus, 1, None);
        assert!(n <= 1);
        supported += n as usize;
    }
    supported
}

/// All 16 registers including the addressing register and A7, with a negative displacement and
/// word-aligned longwords; then each value of the flags, and what a handover resumes.
fn write_chosen(rom: &mut [u8]) {
    rom[0x4000..0x4006].copy_from_slice(&[0x48, 0xe8, 0xff, 0xff, 0xff, 0xfe]);
    rom[0x4010..0x4016].copy_from_slice(&[0x4c, 0xe8, 0xff, 0xff, 0xff, 0xfe]);
    // A word-aligned stack with all registers except A7.
    rom[0x4020..0x4024].copy_from_slice(&[0x48, 0xe7, 0xff, 0xfe]);
    rom[0x4030..0x4034].copy_from_slice(&[0x4c, 0xdf, 0x7f, 0xff]);
    // 24 NOPs take 96 clocks. The unsupported word after them
    // ends a resumed slice before it could wait for another peer.
    rom[0x4100..0x4130].copy_from_slice(&NOP.repeat(24));
    for (ccr, place) in (0xe0..=0xff).zip(rom[0x4200..].as_chunks_mut().0) {
        *place = [0x44, 0xfc, 0xff, ccr];
    }
}

fn check_chosen(jit: &Classic, rom: &[u8], bus: &mut Bus68k<'_>) {
    Handoff::check(|flow| {
        let mut c = at(rom, 0x4100);
        jit.run_native(&mut c, bus, LINK_SLICE, Some(flow)).0
    });
    for pc in (0x4200..0x4280).step_by(4) {
        let mut c = at(rom, pc);
        c.set_sr(0x271f);
        assert_eq!(jit.run_native(&mut c, bus, 1, None), (16, 1));
    }
    for (pc, end) in [
        (0x4000, 0x47fc0),
        (0x4010, 0x47fbe),
        (0x4020, 0x47fc4),
        (0x4030, 0x47fc2),
    ] {
        for addr in [0x43ffe, 0x44000, 0x44001, 0x44002, end, end + 2] {
            let mut c = at(rom, pc);
            c.set_sr(0x201f);
            c.a[0] = addr + 2;
            c.ssp = if pc == 0x4020 { addr + 60 } else { addr };
            c.d = std::array::from_fn(|r| 0x12345670 + r as u32);
            let (_, n) = jit.run_native(&mut c, bus, 1, None);
            // A restore also reads the word following the mask's data.
            assert_eq!(n == 1, (0x44000..=end).contains(&addr) && addr & 1 == 0);
        }
    }
}
