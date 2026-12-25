mod arithmetic;
mod block;
mod conformance;
mod cycles;

use super::*;
use std::collections::VecDeque;

/// 64 KB of RAM (NOPs), ports that read what the test queues (else their low byte XOR
/// 0xa5), and logs of the port accesses, the acknowledges, the RETIs and the M1 fetches.
struct TestBus {
    memory: Vec<u8>,
    inputs: VecDeque<u8>,
    input_ports: Vec<u16>,
    outputs: Vec<(u16, u8)>,
    vectors: VecDeque<u8>,
    acks: usize,
    retis: usize,
    fetches: usize,
}

impl TestBus {
    fn new() -> TestBus {
        TestBus {
            memory: vec![0; 0x10000],
            inputs: VecDeque::new(),
            input_ports: Vec::new(),
            outputs: Vec::new(),
            vectors: VecDeque::new(),
            acks: 0,
            retis: 0,
            fetches: 0,
        }
    }

    fn load(&mut self, at: u16, code: &[u8]) {
        for (i, &byte) in code.iter().enumerate() {
            self.memory[(usize::from(at) + i) & 0xffff] = byte;
        }
    }

    fn word(&self, at: u16) -> u16 {
        u16::from_le_bytes([
            self.memory[usize::from(at)],
            self.memory[usize::from(at.wrapping_add(1))],
        ])
    }
}

impl Bus for TestBus {
    fn read(&mut self, address: u16) -> u8 {
        self.memory[usize::from(address)]
    }

    fn write(&mut self, address: u16, value: u8) {
        self.memory[usize::from(address)] = value;
    }

    fn fetch(&mut self, address: u16) -> u8 {
        self.fetches += 1;
        self.memory[usize::from(address)]
    }

    fn input(&mut self, port: u16) -> u8 {
        self.input_ports.push(port);
        self.inputs.pop_front().unwrap_or(port as u8 ^ 0xa5)
    }

    fn output(&mut self, port: u16, value: u8) {
        self.outputs.push((port, value));
    }

    fn interrupt_ack(&mut self) -> u8 {
        self.acks += 1;
        self.vectors.pop_front().unwrap_or(0xff)
    }

    fn reti(&mut self) {
        self.retis += 1;
    }
}

/// A CPU with `code` at 0 and the stack at 0xf000.
fn machine(code: &[u8]) -> (Cpu, TestBus) {
    let mut bus = TestBus::new();
    bus.load(0, code);
    let mut cpu = Cpu::new();
    cpu.set_sp(0xf000);
    (cpu, bus)
}

/// Runs `steps` steps; their clock cycles.
fn run(cpu: &mut Cpu, bus: &mut TestBus, steps: usize) -> u64 {
    (0..steps).map(|_| u64::from(cpu.step(bus))).sum()
}

/// Runs until the PC is `pc` (no prefix pending); the clock cycles.
fn run_until(cpu: &mut Cpu, bus: &mut TestBus, pc: u16) -> u64 {
    let start = cpu.cycles();
    for _ in 0..10_000_000 {
        if cpu.pc() == pc && cpu.attention & ATTN_PREFIX == 0 {
            return cpu.cycles() - start;
        }
        cpu.step(bus);
    }
    panic!("the PC never reached {pc:#06x}");
}

// ---- power-on, registers ----

#[test]
fn power_on_and_reset() {
    let cpu = Cpu::new();
    assert_eq!((cpu.pc(), cpu.sp(), cpu.af()), (0, 0, 0x0040));
    assert_eq!((cpu.bc(), cpu.de(), cpu.hl()), (0, 0, 0));
    assert_eq!((cpu.ix(), cpu.iy()), (0xffff, 0xffff));
    assert_eq!((cpu.i(), cpu.r(), cpu.im(), cpu.wz()), (0, 0, 0, 0));
    assert!(!cpu.iff1() && !cpu.iff2() && !cpu.halted());
    assert_eq!(cpu, Cpu::default());

    // IM 2; EI; LD A,0x80; LD I,A; LD R,A; LD BC,0x1234; HALT
    let (mut cpu, mut bus) = machine(&[
        0xed, 0x5e, 0xfb, 0x3e, 0x80, 0xed, 0x47, 0xed, 0x4f, 0x01, 0x34, 0x12, 0x76,
    ]);
    run(&mut cpu, &mut bus, 9);
    assert!(cpu.halted() && cpu.iff1());
    assert_eq!((cpu.im(), cpu.i(), cpu.pc()), (2, 0x80, 13));
    cpu.set_nmi(true);
    cpu.reset();
    assert_eq!(
        (cpu.pc(), cpu.i(), cpu.r(), cpu.im(), cpu.wz()),
        (0, 0, 0, 0, 0)
    );
    assert!(!cpu.iff1() && !cpu.iff2() && !cpu.halted());
    assert_eq!((cpu.a(), cpu.bc(), cpu.sp()), (0x80, 0x1234, 0xf000));
    // The pending NMI is gone; the line stays high, so no new edge either.
    bus.load(0, &[0x00]);
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.pc(), 1);
}

#[test]
fn register_pairs_and_loads() {
    // LD BC,0x0102; LD DE,0x0304; LD HL,0x0506; LD SP,0x0708; LD A,0x09
    let (mut cpu, mut bus) = machine(&[
        0x01, 0x02, 0x01, 0x11, 0x04, 0x03, 0x21, 0x06, 0x05, 0x31, 0x08, 0x07, 0x3e, 0x09,
    ]);
    run(&mut cpu, &mut bus, 5);
    assert_eq!(
        (cpu.bc(), cpu.de(), cpu.hl(), cpu.sp(), cpu.a()),
        (0x0102, 0x0304, 0x0506, 0x0708, 0x09)
    );
    assert_eq!(
        (cpu.b(), cpu.c(), cpu.d(), cpu.e(), cpu.h(), cpu.l()),
        (1, 2, 3, 4, 5, 6)
    );
    // LD B,A; LD C,B; LD D,C; LD E,D; LD H,E; LD L,H; LD A,L
    bus.load(14, &[0x47, 0x48, 0x51, 0x5a, 0x63, 0x6c, 0x7d]);
    run(&mut cpu, &mut bus, 7);
    assert_eq!(
        (cpu.bc(), cpu.de(), cpu.hl(), cpu.a()),
        (0x0909, 0x0909, 0x0909, 9)
    );

    let (mut cpu, mut bus) = machine(&[
        0x21, 0x00, 0x40, // LD HL,0x4000
        0x36, 0x5a, // LD (HL),0x5a
        0x7e, // LD A,(HL)
        0x01, 0x01, 0x40, // LD BC,0x4001
        0x02, // LD (BC),A
        0x11, 0x01, 0x40, // LD DE,0x4001
        0x3c, // INC A
        0x1a, // LD A,(DE)
        0x32, 0x10, 0x40, // LD (0x4010),A
        0x3a, 0x00, 0x40, // LD A,(0x4000)
        0x22, 0x20, 0x40, // LD (0x4020),HL
        0x2a, 0x00, 0x40, // LD HL,(0x4000)
        0xed, 0x73, 0x30, 0x40, // LD (0x4030),SP
        0xed, 0x5b, 0x20, 0x40, // LD DE,(0x4020)
    ]);
    run(&mut cpu, &mut bus, 14);
    assert_eq!(bus.memory[0x4000..0x4002], [0x5a, 0x5a]);
    assert_eq!(bus.memory[0x4010], 0x5a);
    assert_eq!((bus.word(0x4020), bus.word(0x4030)), (0x4000, 0xf000));
    assert_eq!((cpu.a(), cpu.hl(), cpu.de()), (0x5a, 0x5a5a, 0x4000));
    assert_eq!(cpu.pc(), 35);
}

// ---- index registers ----

#[test]
fn index_registers_and_displacements() {
    let (mut cpu, mut bus) = machine(&[
        0xdd, 0x21, 0x00, 0x40, // LD IX,0x4000
        0xfd, 0x21, 0x80, 0x40, // LD IY,0x4080
        0xdd, 0x36, 0x7f, 0x11, // LD (IX+127),0x11
        0xfd, 0x36, 0x80, 0x22, // LD (IY-128),0x22
        0xdd, 0x7e, 0x7f, // LD A,(IX+127)
        0xfd, 0x86, 0x80, // ADD A,(IY-128)
        0xdd, 0x77, 0xff, // LD (IX-1),A
        0xdd, 0x66, 0x7f, // LD H,(IX+127): H itself
        0xfd, 0x75, 0x01, // LD (IY+1),L: L itself
        0xdd, 0x34, 0x7f, // INC (IX+127)
        0xfd, 0x35, 0xff, // DEC (IY-1)
        0xdd, 0x22, 0x00, 0x50, // LD (0x5000),IX
        0xfd, 0x2a, 0x00, 0x50, // LD IY,(0x5000)
        0xdd, 0xe5, // PUSH IX
        0xfd, 0xe1, // POP IY
        0xdd, 0xf9, // LD SP,IX
        0xfd, 0xe3, // EX (SP),IY
        0xdd, 0xe9, // JP (IX)
    ]);
    cpu.set_hl(0x0077);
    run(&mut cpu, &mut bus, 9);
    assert_eq!((cpu.ix(), cpu.iy()), (0x4000, 0x4080));
    assert_eq!((bus.memory[0x407f], bus.memory[0x4000]), (0x11, 0x22));
    assert_eq!(bus.memory[0x3fff], 0x33);
    assert_eq!((cpu.a(), cpu.h(), cpu.l()), (0x33, 0x11, 0x77));
    assert_eq!(bus.memory[0x4081], 0x77);
    assert_eq!(cpu.wz(), 0x4081);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(bus.memory[0x407f], 0x11, "+1 then −1 on the same byte");
    run(&mut cpu, &mut bus, 4);
    assert_eq!(
        (cpu.iy(), bus.word(0x5000), cpu.sp()),
        (0x4000, 0x4000, 0xf000)
    );
    bus.load(0x4000, &[0x34, 0x12]);
    run(&mut cpu, &mut bus, 1);
    assert_eq!(cpu.sp(), 0x4000);
    run(&mut cpu, &mut bus, 1);
    assert_eq!(
        (cpu.iy(), bus.word(0x4000), cpu.wz()),
        (0x1234, 0x4000, 0x1234)
    );
    run(&mut cpu, &mut bus, 1);
    assert_eq!(cpu.pc(), 0x4000);

    // The displacement wraps around the address space.
    let (mut cpu, mut bus) = machine(&[0xdd, 0x7e, 0x01, 0xfd, 0x77, 0xfe]);
    cpu.set_ix(0xffff);
    cpu.set_iy(0x0001);
    run(&mut cpu, &mut bus, 2);
    assert_eq!((cpu.a(), bus.memory[0xffff]), (0xdd, 0xdd));
}

#[test]
fn index_register_halves() {
    let (mut cpu, mut bus) = machine(&[
        0xdd, 0x26, 0x12, // LD IXH,0x12
        0xdd, 0x2e, 0x34, // LD IXL,0x34
        0xfd, 0x26, 0x56, // LD IYH,0x56
        0xfd, 0x2e, 0x78, // LD IYL,0x78
        0xdd, 0x44, // LD B,IXH
        0xfd, 0x4d, // LD C,IYL
        0xdd, 0x65, // LD IXH,IXL
        0xfd, 0x6c, // LD IYL,IYH
        0xdd, 0x7d, // LD A,IXL
        0xfd, 0x84, // ADD A,IYH
        0xdd, 0x60, // LD IXH,B
        0xdd, 0xbc, // CP IXH
        0xdd, 0x24, // INC IXH
        0xfd, 0x2d, // DEC IYL
        0xdd, 0x40, // LD B,B (the prefix changes nothing)
        0xdd, 0x6e, 0x00, // LD L,(IX+0): L itself
    ]);
    cpu.set_hl(0xaaaa);
    run(&mut cpu, &mut bus, 10);
    assert_eq!((cpu.ix(), cpu.iy()), (0x3434, 0x5656));
    assert_eq!((cpu.b(), cpu.c(), cpu.a()), (0x12, 0x78, 0x34 + 0x56));
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.ix(), 0x1234);
    assert_eq!(
        cpu.f() & (ZERO | SUBTRACT | CARRY),
        SUBTRACT,
        "0x8a above 0x12"
    );
    run(&mut cpu, &mut bus, 3);
    assert_eq!((cpu.ix(), cpu.iy(), cpu.hl()), (0x1334, 0x5655, 0xaaaa));
    bus.memory[0x1334] = 0x99;
    run(&mut cpu, &mut bus, 1);
    assert_eq!(cpu.hl(), 0xaa99);
}

#[test]
fn index_prefixes_in_a_row_and_before_ed() {
    // DD FD 21: LD IY,nn (the last prefix counts); FD DD E5: PUSH IX; DD ED 44: NEG;
    // DD EB: EX DE,HL itself.
    let (mut cpu, mut bus) = machine(&[
        0xdd, 0xfd, 0x21, 0x34, 0x12, 0xfd, 0xdd, 0xe5, 0xdd, 0xed, 0x44, 0xdd, 0xeb,
    ]);
    cpu.set_ix(0x5678);
    cpu.set_af(0x0100);
    cpu.set_de(0x1111);
    cpu.set_hl(0x2222);
    assert_eq!(cpu.step(&mut bus), 4, "DD: a NOP");
    let r = cpu.r();
    assert_eq!(cpu.step(&mut bus), 14, "FD 21: LD IY,nn");
    assert_eq!(cpu.r(), r + 1, "the FD's M1 counted in the step before");
    assert_eq!((cpu.ix(), cpu.iy(), cpu.pc()), (0x5678, 0x1234, 5));
    assert_eq!(run(&mut cpu, &mut bus, 2), 4 + 15);
    assert_eq!(bus.word(0xeffe), 0x5678);
    assert_eq!(run(&mut cpu, &mut bus, 1), 12);
    assert_eq!(cpu.a(), 0xff);
    assert_eq!(run(&mut cpu, &mut bus, 1), 8);
    assert_eq!((cpu.de(), cpu.hl(), cpu.ix()), (0x2222, 0x1111, 0x5678));

    // Memory full of DD: each step a 4-state NOP, never an interrupt in between.
    let mut bus = TestBus::new();
    bus.memory.fill(0xdd);
    let mut cpu = Cpu::new();
    cpu.set_interrupts_enabled(true);
    cpu.set_im(1);
    cpu.step(&mut bus);
    cpu.set_irq(true);
    cpu.set_nmi(true);
    for _ in 0..1000 {
        assert_eq!(cpu.step(&mut bus), 4);
    }
    assert_eq!((cpu.pc(), cpu.iff1()), (1002, true));
}

#[test]
fn undocumented_ed_opcodes_and_mirrors() {
    let nops = (0x00..0x40)
        .chain([0x77, 0x7f])
        .chain(0x80..0xa0)
        .chain(0xc0..=0xff);
    for op in nops.chain([0xa4, 0xa7, 0xac, 0xaf, 0xb4, 0xb7, 0xbc, 0xbf]) {
        let (mut cpu, mut bus) = machine(&[0xed, op]);
        let before = cpu.clone();
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!(cpu.pc(), 2);
        assert_eq!(
            (cpu.af(), cpu.bc(), cpu.de(), cpu.hl(), cpu.sp()),
            (before.af(), 0, 0, 0, 0xf000)
        );
        assert!(bus.outputs.is_empty() && bus.input_ports.is_empty());
    }
    // The IM mirrors: 4e and 6e IM 0, 76 IM 1, 7e IM 2.
    for (op, mode) in [
        (0x46, 0),
        (0x4e, 0),
        (0x66, 0),
        (0x6e, 0),
        (0x56, 1),
        (0x76, 1),
        (0x5e, 2),
        (0x7e, 2),
    ] {
        let other = if mode == 2 { 0x56 } else { 0x5e };
        let (mut cpu, mut bus) = machine(&[0xed, other, 0xed, op]);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.im(), mode, "ED {op:#04x}");
    }
    // The RETN and RETI mirrors.
    for (op, reti) in [
        (0x55, 0),
        (0x65, 0),
        (0x75, 0),
        (0x5d, 1),
        (0x6d, 1),
        (0x7d, 1),
    ] {
        let (mut cpu, mut bus) = machine(&[0xed, op]);
        bus.load(0xf000, &[0x34, 0x12]);
        assert_eq!(cpu.step(&mut bus), 14);
        assert_eq!((cpu.pc(), bus.retis), (0x1234, reti));
    }
}

#[test]
fn memptr_shows_in_bit_n_hl() {
    // After each instruction, BIT 0,(HL) takes X and Y from WZ's high byte.
    let cases: [(&[u8], u16); 12] = [
        (&[0x3a, 0x34, 0x28], 0x2835),       // LD A,(nn): nn + 1
        (&[0x32, 0xff, 0x08], 0x0000),       // LD (nn),A: A, then (nn + 1) & 0xff
        (&[0x0a], 0x2001),                   // LD A,(BC): BC + 1
        (&[0x02], 0x0001),                   // LD (BC),A
        (&[0xc3, 0x07, 0x28], 0x2807),       // JP nn
        (&[0x09], 0x2801),                   // ADD HL,BC: HL + 1
        (&[0xdb, 0xff], 0x0100),             // IN A,(n): (A << 8 | n) + 1
        (&[0xed, 0x78], 0x2001),             // IN A,(C): BC + 1
        (&[0xdd, 0x7e, 0xf0], 0x07f0),       // LD A,(IX-16)
        (&[0xed, 0x6b, 0xff, 0x27], 0x2800), // LD HL,(nn): nn + 1
        (&[0xe3], 0x0000),                   // EX (SP),HL: the word read
        (&[0xed, 0x6f], 0x2801),             // RLD: HL + 1
    ];
    for (code, wz) in cases {
        let (mut cpu, mut bus) = machine(code);
        cpu.set_af(0x0000);
        cpu.set_bc(0x2000);
        cpu.set_hl(0x2800);
        cpu.set_ix(0x0800);
        cpu.step(&mut bus);
        assert_eq!(cpu.wz(), wz, "{code:02x?}");
        let pc = cpu.pc();
        bus.load(pc, &[0xcb, 0x46]);
        cpu.step(&mut bus);
        let yx = (wz >> 8) as u8 & (FLAG_X | FLAG_Y);
        assert_eq!(cpu.f() & (FLAG_X | FLAG_Y), yx, "{code:02x?}");
    }
}

// ---- I/O ----

#[test]
fn io_ports_carry_a_or_b_on_the_high_byte() {
    let (mut cpu, mut bus) = machine(&[
        0x3e, 0x12, // LD A,0x12
        0xd3, 0x34, // OUT (0x34),A
        0xdb, 0x56, // IN A,(0x56)
        0x01, 0x9a, 0x78, // LD BC,0x789a
        0xed, 0x41, // OUT (C),B
        0xed, 0x71, // OUT (C),0
        0xed, 0x50, // IN D,(C)
        0xed, 0x70, // IN (C): the flags only
    ]);
    bus.inputs.extend([0xc3, 0x00, 0x81]);
    run(&mut cpu, &mut bus, 6);
    assert_eq!(
        bus.outputs,
        [(0x1234, 0x12), (0x789a, 0x78), (0x789a, 0x00)]
    );
    assert_eq!(cpu.a(), 0xc3);
    assert_eq!(cpu.wz(), 0x789b);
    cpu.set_af(0x00ff);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(bus.input_ports, [0x1256, 0x789a, 0x789a]);
    assert_eq!(cpu.d(), 0x00);
    // IN (C) of 0x81: S, P (two ones), C kept; nothing loaded.
    assert_eq!(cpu.f(), SIGN | PARITY | CARRY);
    assert_eq!((cpu.a(), cpu.bc(), cpu.de()), (0x00, 0x789a, 0x0000));
}

// ---- R, I, the interrupts ----

#[test]
fn refresh_register_counts_m1_cycles() {
    let (mut cpu, mut bus) = machine(&[
        0x00, // NOP: 1
        0xcb, 0x00, // RLC B: 2
        0xdd, 0x21, 0, 0, // LD IX,0: 2
        0xdd, 0xcb, 0x00, 0x06, // RLC (IX+0): 2 (its opcode a plain read)
        0xed, 0xa0, // LDI: 2
        0xfd, 0xdd, 0x00, // FD (a NOP), DD NOP: 3
        0x3e, 0xff, // LD A,0xff: 1
        0xed, 0x4f, // LD R,A: R = 0xff
        0x00, 0x00, // 2 more: bit 7 stays
        0xed, 0x5f, // LD A,R
    ]);
    cpu.set_bc(5);
    run(&mut cpu, &mut bus, 5);
    assert_eq!(cpu.r(), 9);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.r(), 12);
    assert_eq!(bus.fetches, 12);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.r(), 0xff);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.r(), 0x81, "the count wraps in 7 bits");
    run(&mut cpu, &mut bus, 1);
    assert_eq!(cpu.a(), 0x83);
    // LD A,I: P/V from IFF2; S, Z, X, Y from the value; C kept.
    let (mut cpu, mut bus) = machine(&[0xfb, 0xed, 0x57, 0xf3, 0xed, 0x57]);
    cpu.set_i(0xa8);
    cpu.set_af(0x00ff);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(
        (cpu.a(), cpu.f()),
        (0xa8, SIGN | FLAG_Y | FLAG_X | PARITY | CARRY)
    );
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.f(), SIGN | FLAG_Y | FLAG_X | CARRY);
}

/// A machine for the interrupt tests: `main` at 0x0100 (SP 0xf000), the IM 1 routine at
/// 0x0038 (INC D; EI; RETI), the NMI's at 0x0066 (INC E; RETN), RST 28h's at 0x0028
/// (INC H; RET).
fn interrupt_machine(main: &[u8]) -> (Cpu, TestBus) {
    let mut bus = TestBus::new();
    bus.load(0x0028, &[0x24, 0xc9]);
    bus.load(0x0038, &[0x14, 0xfb, 0xed, 0x4d]);
    bus.load(0x0066, &[0x1c, 0xed, 0x45]);
    bus.load(0x0100, main);
    let mut cpu = Cpu::new();
    cpu.set_pc(0x0100);
    cpu.set_sp(0xf000);
    (cpu, bus)
}

#[test]
fn interrupt_mode_1_after_the_ei_delay() {
    // IM 1; EI; NOP; NOP...
    let (mut cpu, mut bus) = interrupt_machine(&[0xed, 0x56, 0xfb, 0x00, 0x00, 0x00]);
    cpu.set_irq(true);
    run(&mut cpu, &mut bus, 2);
    assert!(cpu.iff1() && cpu.iff2());
    assert_eq!(cpu.pc(), 0x0103);
    // The instruction after EI runs first.
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.pc(), 0x0104);
    let r = cpu.r();
    assert_eq!(cpu.step(&mut bus), 13);
    assert_eq!(
        (cpu.pc(), cpu.sp(), bus.word(0xeffe)),
        (0x0038, 0xeffe, 0x0104)
    );
    assert_eq!(
        (cpu.iff1(), cpu.iff2(), cpu.r(), cpu.wz()),
        (false, false, r + 1, 0x0038)
    );
    assert_eq!(bus.acks, 1);
    // INC D; EI; RETI: the line still asserted, the interrupt comes again right after
    // RETI (EI's delay covers RETI).
    assert_eq!(run(&mut cpu, &mut bus, 3), 4 + 4 + 14);
    assert_eq!((cpu.pc(), cpu.d(), bus.retis), (0x0104, 1, 1));
    assert_eq!(cpu.step(&mut bus), 13);
    assert_eq!(cpu.pc(), 0x0038);
    cpu.set_irq(false);
    run(&mut cpu, &mut bus, 3);
    assert_eq!(run(&mut cpu, &mut bus, 2), 8);
    assert_eq!((cpu.pc(), cpu.d()), (0x0106, 2));
}

#[test]
fn interrupts_wait_for_ei_and_di_blocks_them() {
    // DI; NOP; EI; EI; EI; NOP: none between the EIs, the first after the last EI's next
    // instruction.
    let (mut cpu, mut bus) = interrupt_machine(&[0xf3, 0x00, 0xfb, 0xfb, 0xfb, 0x00, 0x00]);
    cpu.set_im(1);
    cpu.set_irq(true);
    run(&mut cpu, &mut bus, 5);
    assert_eq!(cpu.pc(), 0x0105);
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.pc(), 0x0106);
    assert_eq!(cpu.step(&mut bus), 13);
    assert_eq!(bus.word(cpu.sp()), 0x0106);
}

#[test]
fn interrupt_mode_2_calls_through_the_vector_table() {
    // IM 2; LD A,0x80; LD I,A; EI; NOP
    let (mut cpu, mut bus) =
        interrupt_machine(&[0xed, 0x5e, 0x3e, 0x80, 0xed, 0x47, 0xfb, 0x00, 0x00]);
    bus.load(0x8010, &[0x00, 0x30]);
    bus.load(0x80ff, &[0x00, 0x31]);
    bus.load(0x3000, &[0xed, 0x4d]); // RETI
    bus.vectors.extend([0x10, 0xff]);
    run(&mut cpu, &mut bus, 5);
    cpu.set_irq(true);
    assert_eq!(cpu.step(&mut bus), 19);
    assert_eq!(
        (cpu.pc(), bus.word(cpu.sp()), cpu.wz()),
        (0x3000, 0x0108, 0x3000)
    );
    run(&mut cpu, &mut bus, 1);
    assert_eq!((cpu.pc(), bus.retis), (0x0108, 1));
    // An odd vector works too (all 8 bits count, as on the chip).
    cpu.set_interrupts_enabled(true);
    assert_eq!(cpu.step(&mut bus), 19);
    assert_eq!(cpu.pc(), 0x3100);
}

#[test]
fn interrupt_mode_0_runs_the_bus_byte() {
    // RST 28h from the bus: 13 states.
    let (mut cpu, mut bus) = interrupt_machine(&[0x00, 0x00, 0x00, 0x00]);
    cpu.set_interrupts_enabled(true);
    cpu.set_irq(true);
    bus.vectors.push_back(0xef);
    assert_eq!(cpu.step(&mut bus), 13);
    assert_eq!((cpu.pc(), bus.word(cpu.sp())), (0x0028, 0x0100));
    cpu.set_irq(false);
    run(&mut cpu, &mut bus, 2);
    assert_eq!((cpu.pc(), cpu.h()), (0x0100, 1));

    // CALL nn, its address from two more acknowledges.
    cpu.set_interrupts_enabled(true);
    cpu.set_irq(true);
    bus.vectors.extend([0xcd, 0x34, 0x12]);
    let acks = bus.acks;
    assert_eq!(cpu.step(&mut bus), 19);
    assert_eq!(
        (cpu.pc(), bus.word(cpu.sp()), bus.acks - acks),
        (0x1234, 0x0100, 3)
    );
    // JP nn.
    cpu.set_interrupts_enabled(true);
    bus.vectors.extend([0xc3, 0x00, 0x20]);
    let sp = cpu.sp();
    assert_eq!(cpu.step(&mut bus), 12);
    assert_eq!((cpu.pc(), cpu.sp()), (0x2000, sp));
    // Nothing on the bus: RST 38h.
    cpu.set_interrupts_enabled(true);
    assert_eq!(cpu.step(&mut bus), 13);
    assert_eq!(cpu.pc(), 0x0038);
    // EI from the bus: enabled again, but the next instruction first.
    cpu.set_pc(0x0100);
    cpu.set_interrupts_enabled(true);
    bus.vectors.push_back(0xfb);
    assert_eq!(cpu.step(&mut bus), 6);
    assert!(cpu.iff1());
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.pc(), 0x0101);
}

#[test]
fn nmi_on_the_rising_edge_and_retn() {
    // EI; NOP...: the NMI keeps IFF1 in IFF2, RETN restores it.
    let (mut cpu, mut bus) = interrupt_machine(&[0xfb, 0x00, 0x00, 0x00, 0x00, 0x00]);
    cpu.step(&mut bus);
    cpu.set_nmi(true);
    // Unlike INT, the NMI does not wait for EI's delay.
    assert_eq!(cpu.step(&mut bus), 11);
    assert_eq!((cpu.pc(), cpu.iff1(), cpu.iff2()), (0x0066, false, true));
    assert_eq!(bus.word(cpu.sp()), 0x0101);
    assert_eq!(bus.acks, 0, "no acknowledge cycle");
    assert_eq!(run(&mut cpu, &mut bus, 2), 4 + 14);
    assert_eq!((cpu.pc(), cpu.e(), cpu.iff1()), (0x0101, 1, true));
    // The line still high: no new NMI.
    run(&mut cpu, &mut bus, 3);
    assert_eq!(cpu.pc(), 0x0104);
    // Low then high: a new one, even with interrupts disabled.
    cpu.set_nmi(false);
    cpu.set_interrupts_enabled(false);
    cpu.set_nmi(true);
    assert_eq!(cpu.step(&mut bus), 11);
    assert_eq!(cpu.pc(), 0x0066);
    // The NMI before a pending INT.
    cpu.set_nmi(false);
    run(&mut cpu, &mut bus, 2);
    cpu.set_interrupts_enabled(true);
    cpu.set_im(1);
    cpu.set_irq(true);
    cpu.set_nmi(true);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x0066);
    assert_eq!(bus.acks, 0);
}

#[test]
fn halt_until_an_interrupt() {
    // EI; HALT; INC A
    let (mut cpu, mut bus) = interrupt_machine(&[0xfb, 0x76, 0x3c]);
    cpu.set_im(1);
    run(&mut cpu, &mut bus, 2);
    assert!(cpu.halted());
    assert_eq!(cpu.pc(), 0x0102, "on the next instruction");
    let r = cpu.r();
    let fetches = bus.fetches;
    for _ in 0..10 {
        assert_eq!(cpu.step(&mut bus), 4);
    }
    assert_eq!(
        (cpu.pc(), cpu.r(), bus.fetches - fetches),
        (0x0102, r + 10, 10)
    );
    assert_eq!(cpu.a(), 0, "the next instruction does not run");
    cpu.hold_irq();
    assert_eq!(cpu.step(&mut bus), 13);
    assert!(!cpu.halted());
    assert_eq!(bus.word(cpu.sp()), 0x0102);
    run(&mut cpu, &mut bus, 3);
    assert_eq!(cpu.pc(), 0x0102);
    assert_eq!(cpu.step(&mut bus), 4, "the line dropped at the acknowledge");
    assert_eq!(cpu.a(), 1);

    // An NMI ends HALT too, interrupts disabled.
    let (mut cpu, mut bus) = interrupt_machine(&[0x76, 0x00]);
    run(&mut cpu, &mut bus, 5);
    cpu.set_nmi(true);
    cpu.step(&mut bus);
    assert_eq!(
        (cpu.pc(), bus.word(cpu.sp()), cpu.halted()),
        (0x0066, 0x0101, false)
    );
}

#[test]
fn calls_returns_and_the_stack() {
    let (mut cpu, mut bus) = machine(&[
        0xcd, 0x00, 0x10, // CALL 0x1000
        0xc4, 0x00, 0x11, // CALL NZ,0x1100 (Z set: not taken)
        0xd7, // RST 10h
        0x76,
    ]);
    // PUSH BC; PUSH AF; POP HL; POP DE; RET
    bus.load(0x1000, &[0xc5, 0xf5, 0xe1, 0xd1, 0xc9]);
    bus.load(0x0010, &[0xaf, 0xc8, 0x76]); // XOR A; RET Z
    cpu.set_bc(0xbeef);
    cpu.set_af(0x1234);
    run(&mut cpu, &mut bus, 6);
    assert_eq!(
        (cpu.hl(), cpu.de(), cpu.pc(), cpu.sp()),
        (0x1234, 0xbeef, 3, 0xf000)
    );
    cpu.set_af(0x0040);
    run(&mut cpu, &mut bus, 4);
    assert_eq!((cpu.pc(), cpu.sp()), (7, 0xf000));
    // JR backwards and DJNZ: LD B,5; loop: INC A; DJNZ loop; JR $
    let (mut cpu, mut bus) = machine(&[0x06, 0x05, 0x3c, 0x10, 0xfd, 0x18, 0xfe]);
    let clocks = run_until(&mut cpu, &mut bus, 5);
    assert_eq!(clocks, 7 + 5 * 4 + 4 * 13 + 8);
    assert_eq!(cpu.a(), 5);
    assert_eq!(cpu.step(&mut bus), 12);
    assert_eq!(cpu.pc(), 5);
}

#[test]
fn exchanges() {
    // EX AF,AF'; EXX; EX DE,HL; EX (SP),HL; EX AF,AF'; EXX
    let (mut cpu, mut bus) = machine(&[0x08, 0xd9, 0xeb, 0xe3, 0x08, 0xd9]);
    cpu.set_af(0x1122);
    cpu.set_bc(0x3344);
    cpu.set_de(0x5566);
    cpu.set_hl(0x7788);
    bus.load(0xf000, &[0xcd, 0xab]);
    run(&mut cpu, &mut bus, 2);
    assert_eq!((cpu.af(), cpu.bc(), cpu.de(), cpu.hl()), (0, 0, 0, 0));
    assert_eq!(
        (cpu.af_alt(), cpu.bc_alt(), cpu.de_alt(), cpu.hl_alt()),
        (0x1122, 0x3344, 0x5566, 0x7788)
    );
    cpu.set_de(0x0102);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(
        (cpu.de(), cpu.hl(), bus.word(0xf000), cpu.wz()),
        (0, 0xabcd, 0x0102, 0xabcd)
    );
    run(&mut cpu, &mut bus, 2);
    assert_eq!(
        (cpu.af(), cpu.bc(), cpu.de(), cpu.hl()),
        (0x1122, 0x3344, 0x5566, 0x7788)
    );
}

#[test]
fn rld_and_rrd() {
    let (mut cpu, mut bus) = machine(&[0xed, 0x6f, 0xed, 0x67, 0xed, 0x67]);
    cpu.set_hl(0x4000);
    cpu.set_af(0x1201);
    bus.memory[0x4000] = 0x34;
    run(&mut cpu, &mut bus, 1);
    assert_eq!((cpu.a(), bus.memory[0x4000]), (0x13, 0x42));
    assert_eq!(cpu.f(), CARRY, "S, Z, P of A; C kept");
    run(&mut cpu, &mut bus, 2);
    // RRD back to 0x12 / 0x34, then to 0x14 / 0x23.
    assert_eq!((cpu.a(), bus.memory[0x4000]), (0x14, 0x23));
    assert_eq!(cpu.f(), PARITY | CARRY);
}

// ---- programs ----

#[test]
fn program_bcd_counter() {
    // Counts 0 to 99 in BCD in A, storing each count from 0x4000: LD HL,0x4000; XOR A;
    // loop: LD (HL),A; INC HL; ADD A,1; DAA; JR NC,loop; HALT
    let (mut cpu, mut bus) = machine(&[
        0x21, 0x00, 0x40, 0xaf, 0x77, 0x23, 0xc6, 0x01, 0x27, 0x30, 0xf9, 0x76,
    ]);
    run_until(&mut cpu, &mut bus, 0x0b);
    cpu.step(&mut bus);
    for n in 0..100usize {
        assert_eq!(bus.memory[0x4000 + n], (n / 10 * 16 + n % 10) as u8);
    }
    assert_eq!((cpu.a(), cpu.hl()), (0x00, 0x4064));
    assert!(cpu.halted());
}

#[test]
fn program_multiply() {
    // HL = DE × A (8 × 16 → 16 bits), shift and add:
    // LD HL,0; LD B,8; loop: ADD HL,HL; RLA; JR NC,skip; ADD HL,DE; skip: DJNZ loop; HALT
    let code = [
        0x21, 0x00, 0x00, 0x06, 0x08, 0x29, 0x17, 0x30, 0x01, 0x19, 0x10, 0xf9, 0x76,
    ];
    for (a, de) in [
        (0u8, 0u16),
        (1, 1),
        (13, 17),
        (255, 255),
        (200, 300),
        (7, 9000),
    ] {
        let (mut cpu, mut bus) = machine(&code);
        cpu.set_af(u16::from(a) << 8);
        cpu.set_de(de);
        run_until(&mut cpu, &mut bus, 0x0c);
        assert_eq!(cpu.hl(), u16::from(a).wrapping_mul(de), "{a} × {de}");
    }
}

#[test]
fn program_block_copy_and_compare() {
    // LDIR 256 bytes, then count the differences in IXL:
    // LD HL,0x4000; LD DE,0x5000; LD BC,0x100; LDIR;
    // LD HL,0x5000; LD DE,0x4000; LD B,0; LD IXL,0;
    // loop: LD A,(DE); CP (HL); JR Z,same; INC IXL; same: INC HL; INC DE; DJNZ loop; HALT
    let code = [
        0x21, 0x00, 0x40, 0x11, 0x00, 0x50, 0x01, 0x00, 0x01, 0xed, 0xb0, // copy
        0x21, 0x00, 0x50, 0x11, 0x00, 0x40, 0x06, 0x00, 0xdd, 0x2e, 0x00, // set up
        0x1a, 0xbe, 0x28, 0x02, 0xdd, 0x2c, 0x23, 0x13, 0x10, 0xf6, 0x76, // compare
    ];
    let (mut cpu, mut bus) = machine(&code);
    for i in 0..256 {
        bus.memory[0x4000 + i] = (i * 7) as u8;
    }
    run_until(&mut cpu, &mut bus, 0x20);
    assert_eq!(bus.memory[0x4000..0x4100], bus.memory[0x5000..0x5100]);
    assert_eq!(cpu.ix() & 0xff, 0);

    // Three bytes changed after the copy.
    let (mut cpu, mut bus) = machine(&code);
    run_until(&mut cpu, &mut bus, 0x0b);
    bus.memory[0x5010] ^= 1;
    bus.memory[0x5080] ^= 0x80;
    bus.memory[0x50ff] = !bus.memory[0x50ff];
    run_until(&mut cpu, &mut bus, 0x20);
    assert_eq!(cpu.ix() & 0xff, 3);
}

#[test]
fn snapshots_by_clone() {
    let code = [
        0x21, 0x00, 0x40, 0xaf, 0x77, 0x23, 0xc6, 0x01, 0x27, 0x30, 0xf9, 0x76,
    ];
    let (mut cpu, mut bus) = machine(&code);
    cpu.set_im(1);
    cpu.set_interrupts_enabled(true);
    run(&mut cpu, &mut bus, 100);
    let snapshot = cpu.clone();
    let memory = bus.memory.clone();
    assert_eq!(snapshot, cpu);
    run(&mut cpu, &mut bus, 500);
    let end = cpu.clone();
    let mut again = snapshot.clone();
    let mut bus2 = TestBus::new();
    bus2.memory = memory;
    run(&mut again, &mut bus2, 500);
    assert_eq!(again, end);
    assert_eq!(bus2.memory, bus.memory);
    assert_ne!(snapshot, end);
}

/// Instructions per second on this machine (`--ignored --nocapture`, in release).
#[test]
#[ignore = "a measure, read by hand"]
fn measure_speed() {
    // The multiply loop, over and over: LD HL,0; LD B,8; loop: ADD HL,HL; RLA;
    // JR NC,skip; ADD HL,DE; skip: DJNZ loop; INC A; JR start
    let (mut cpu, mut bus) = machine(&[
        0x21, 0x00, 0x00, 0x06, 0x08, 0x29, 0x17, 0x30, 0x01, 0x19, 0x10, 0xf9, 0x3c, 0x18, 0xf1,
    ]);
    cpu.set_de(0x1234);
    let steps = 50_000_000u64;
    let start = std::time::Instant::now();
    for _ in 0..steps {
        cpu.step(&mut bus);
    }
    let seconds = start.elapsed().as_secs_f64();
    println!(
        "Z80: {:.1} M instructions/s, {:.0} MHz of Z80 clock",
        steps as f64 / seconds / 1e6,
        cpu.cycles() as f64 / seconds / 1e6
    );
}
