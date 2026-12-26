//! Differential mode for RV32 builds. Replay every native call through
//! Cpu::step without giving it any board access, including rejected entries.
use super::super::{Board, Part};
use super::Cpu;
fn enter(cpu: &mut Cpu, native: &super::Linked, window: Option<&mut [u8]>) {
    super::enter(cpu, native, window, None);
}

struct NoIo(Option<Vec<u8>>, Option<[u8; 3]>);
impl Board for NoIo {
    fn read_port(&mut self, _: u64, port: u8) -> u8 {
        self.1
            .expect("a block that reads the ports should be given their pins")
            [usize::from(port - 5)]
    }
    fn write_port(&mut self, _: u64, _: u8, _: u8, _: u8) {
        panic!("native port write")
    }
    fn read(&mut self, _: u64, a: u16) -> u8 {
        self.0
            .as_ref()
            .expect("a block that reads outside should be given a bank")[usize::from(a) - 0x8000]
    }
    fn write(&mut self, _: u64, a: u16, v: u8) {
        self.0
            .as_mut()
            .expect("a block that writes outside should be given a bank")
            [usize::from(a) - 0x8000] = v;
    }
}

pub(super) fn compare(
    mut cpu: Cpu,
    native: &Cpu,
    steps: u32,
    shadow: Option<Vec<u8>>,
    window: Option<&mut [u8]>,
    pins: Option<[u8; 3]>,
) {
    let mut board = NoIo(shadow, pins);
    let start = cpu.pc;
    for _ in 0..steps {
        assert!(cpu.elapsed < cpu.next, "past event at {start:04x}");
        let deadline = cpu.next;
        let op = cpu.rom[usize::from(cpu.pc / 2)];
        cpu.elapsed += cpu
            .step(&mut board)
            .expect("the interpreter should run what the block ran");
        if cpu.defer {
            // Validate the skipped scheduler transition independently.
            assert!(matches!(op >> 8, 4 | 6));
            assert!(cpu.elapsed < deadline);
            assert!(op & 0xff80 != 0x0600 || cpu.pending == 0);
            cpu.next = deadline;
            cpu.defer = false;
        }
    }
    assert!(
        board.0.as_deref() == window.as_deref(),
        "external RAM at {start:04x}"
    );
    let op = cpu.rom[start as usize / 2];
    assert_eq!(
        (cpu.pc, cpu.r, cpu.ccr, cpu.elapsed, cpu.next),
        (native.pc, native.r, native.ccr, native.elapsed, native.next),
        "start {start:04x} opcode {op:04x}, {steps} steps"
    );
    assert!(
        cpu.ram == native.ram && cpu.io == native.io,
        "memory at {start:04x} opcode {op:04x}"
    );
    assert_eq!(
        (cpu.sleep, cpu.pending, cpu.defer, cpu.last),
        (native.sleep, native.pending, native.defer, native.last)
    );
}

/// Sweep the first word with a one-clock budget. Every successfully
/// translated instruction must cross the deadline exactly once.
pub fn check_opcodes() -> usize {
    let mut supported = 0;
    for base in (0..65536).step_by(4096) {
        let mut rom = Vec::new();
        for i in 0..4096 {
            rom.extend_from_slice(&((base + i) as u16).to_be_bytes());
            rom.extend_from_slice(&[0xfd, 0x04]);
        }
        let mut cpu = Cpu::new(Part::H8325, &rom);
        let code = cpu
            .native
            .get(&cpu, || 32768)
            .expect("the image should compile within its room");
        for i in 0..4096 {
            let mut ran = false;
            for (r, flags) in [
                (
                    [0x8000, 0x7fff, 0x80ff, 0xffff, 0x0101, 0x0080, 0, 0xfe82],
                    0x00,
                ),
                (
                    [
                        0xfc10, 0xfc21, 0xfd70, 0xfe31, 0xff00, 0x00ff, 0xff7f, 0xfe80,
                    ],
                    0xff,
                ),
                (
                    [0x80, 0x007f, 0xff80, 0xfffe, 0xff82, 0x8100, 1, 0x0100],
                    0xaa,
                ),
            ] {
                cpu.pc = i * 4;
                cpu.elapsed = 0;
                cpu.next = 1;
                cpu.r = r;
                cpu.ccr = flags;
                enter(&mut cpu, code.as_ref(), None);
                ran |= cpu.elapsed != 0;
            }
            supported += usize::from(ran);
        }
    }
    check_boundaries();
    // Force long forward and backward jumps across a large image. Probe
    // both sides of the deadline.
    let mut rom = 0x0801u16.to_be_bytes().repeat(16384);
    rom[..4].copy_from_slice(&[0x5a, 0, 0x7f, 0xfc]);
    rom[0x7ffc..].copy_from_slice(&[0x5a, 0, 0, 0]);
    let mut cpu = Cpu::new(Part::H83214, &rom);
    let code = cpu
        .native
        .get(&cpu, || 32768)
        .expect("the long links should compile within their room");
    for limit in 1..=31 {
        cpu.pc = 0;
        cpu.next = limit;
        cpu.elapsed = 0;
        enter(&mut cpu, code.as_ref(), None);
        assert_eq!(cpu.elapsed, limit.div_ceil(6) * 6);
    }
    supported
}

// Exercise the guarded paths the single-clock sweep cannot reach.
fn check_boundaries() {
    // All ORC/ANDC masks, both initial flag extremes and a following
    // NOP. The defer guard must leave the entire CCR intact at two clocks.
    let mut rom = Vec::new();
    for op in [4, 6] {
        for mask in 0..=255 {
            rom.extend_from_slice(&[op, mask, 0, 0]);
        }
    }
    let mut flags = Cpu::new(Part::H8325, &rom);
    let code = flags
        .native
        .get(&flags, || 16384)
        .expect("the flag updates should compile within their room");
    for i in 0..512 {
        for initial in [0, 0xff] {
            for clocks in [2, 3] {
                flags.pc = i * 4;
                flags.ccr = initial;
                flags.elapsed = 0;
                flags.next = clocks;
                enter(&mut flags, &code, None);
                let changed = if i < 256 { i } else { !i };
                assert_eq!(
                    flags.elapsed,
                    if clocks > 2 && changed & 0x50 == 0 {
                        4
                    } else {
                        0
                    }
                );
            }
        }
    }

    check_deadlines();
    check_guards();
    check_short_bank();
}

/// Cross byte carry, word carry and every instruction deadline.
fn check_deadlines() {
    let mut counter = Cpu::new(Part::H8325, &[0x89, 1, 0x91, 0, 0x44, 0xfa]);
    let code = counter
        .native
        .get(&counter, || 16384)
        .expect("the carry loop should compile within its room");
    for start in [0, 1, 0x12ff, 0x7fff, 0xfffc, 0xfffe, 0xffff] {
        for limit in 1..=33 {
            counter.pc = 0;
            counter.ccr = 0xff;
            counter.r[1] = start;
            counter.elapsed = 0;
            counter.next = limit;
            enter(&mut counter, &code, None);
            assert_ne!(counter.elapsed, 0);
        }
    }
}

/// ANDC, NOP, MOV.B timer, MOV.W @R0,R1, MOV.W R1,@R0, JMP @R0.
fn check_guards() {
    let mut cpu = Cpu::new(
        Part::H83214,
        &[
            0x06, 0x7f, 0, 0, 0x28, 0xd4, 0x69, 0x01, 0x69, 0x81, 0x59, 0x00,
        ],
    );
    let code = cpu
        .native
        .get(&cpu, || 32768)
        .expect("the guards should compile within their room");
    for (pending, clocks, spent) in [(0, 2, 0), (1 << 12, 3, 0), (0, 3, 4)] {
        cpu.pc = 0;
        cpu.ccr = super::I;
        cpu.pending = pending;
        cpu.elapsed = 0;
        cpu.next = clocks;
        enter(&mut cpu, code.as_ref(), None);
        assert_eq!(cpu.elapsed, spent);
    }
    for mode in 0..8 {
        cpu.pc = 4;
        cpu.io[0x50] = mode;
        cpu.elapsed = 0;
        cpu.next = 1;
        enter(&mut cpu, code.as_ref(), None);
        assert_eq!(cpu.elapsed != 0, mode == 0);
    }
    let mut bank = vec![0x42; 32768];
    let bank: &mut [u8; 32768] = bank
        .as_mut_slice()
        .try_into()
        .expect("the bank is 32 KiB long");
    for pc in [6, 8] {
        for a in [
            0x7fff, 0x8000, 0x8001, 0xfb7f, 0xfb80, 0xff7f, 0xff80, 0xffff,
        ] {
            cpu.pc = pc;
            cpu.r[0] = a;
            cpu.r[1] = 0x1234;
            cpu.elapsed = 0;
            cpu.next = 1;
            enter(&mut cpu, code.as_ref(), Some(&mut *bank));
            assert_eq!(cpu.elapsed != 0, (0x8000..0xff80).contains(&a));
        }
    }
    for a in [1, 12, 0xfffe] {
        cpu.pc = 10;
        cpu.r[0] = a;
        cpu.elapsed = 0;
        cpu.next = 100;
        enter(&mut cpu, code.as_ref(), None);
        assert_eq!((cpu.pc, cpu.elapsed), (a, 4));
    }
}

/// A bank ending at $bfff must never alias the next bank.
fn check_short_bank() {
    let mut short = Cpu::new(Part::H8325, &[0x69, 0x01, 0x69, 0x81, 0x7d, 0, 0x70, 0]);
    let code16 = short
        .native
        .get(&short, || 16384)
        .expect("the 16 KiB bank should compile within its room");
    let mut page = vec![0; 16384];
    for pc in [0, 2, 4] {
        for addr in [0x7fff, 0x8000, 0xbffe, 0xbfff, 0xc000] {
            short.pc = pc;
            short.r[0] = addr;
            short.elapsed = 0;
            short.next = 1;
            enter(&mut short, &code16, Some(&mut page));
            assert_eq!(short.elapsed != 0, (0x8000..0xc000).contains(&addr));
        }
    }
}
