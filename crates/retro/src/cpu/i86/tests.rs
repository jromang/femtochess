mod arithmetic;
mod conformance;
mod cycles;

use super::*;
use crate::cpu::tests::measure;
use std::collections::VecDeque;

/// What the tests read and set, and no machine does.
impl<const NEC: bool> Cpu<NEC> {
    /// The INTR line is asserted.
    fn irq(&self) -> bool {
        self.irq_line
    }

    /// The instruction pointer.
    fn ip(&self) -> u16 {
        self.ip
    }

    /// Sets the instruction pointer.
    fn set_ip(&mut self, ip: u16) {
        self.ip = ip;
        self.prefetch_reset = true;
    }

    /// The linear address of the next instruction: CS × 16 + IP.
    fn pc(&self) -> u32 {
        ((u32::from(self.sregs[CS]) << 4) + u32::from(self.ip)) & ADDRESS_MASK
    }

    /// A word register (`AX` … `DI`).
    fn reg(&self, r: usize) -> u16 {
        self.regs[r & 7]
    }

    /// Sets a word register.
    fn set_reg(&mut self, r: usize, value: u16) {
        self.regs[r & 7] = value;
    }

    /// A segment register (`ES`, `CS`, `SS`, `DS`).
    fn sreg(&self, s: usize) -> u16 {
        self.sregs[s & 3]
    }

    /// Sets a segment register.
    fn set_sreg(&mut self, s: usize, value: u16) {
        self.sregs[s & 3] = value;
    }

    /// The flags as PUSHF pushes them (bits 12 to 15 set).
    fn flags(&self) -> u16 {
        self.compress_flags()
    }

    /// Sets the flags as POPF does.
    fn set_flags(&mut self, flags: u16) {
        self.expand_flags(flags);
    }
}

/// 1 MB of RAM, ports that read what the test queues (else their low byte XOR 0x5a), and
/// logs of the port writes, the acknowledges and the interrupt flag's changes.
struct TestBus {
    memory: Vec<u8>,
    inputs: VecDeque<u8>,
    outputs: Vec<(u16, u8)>,
    vectors: VecDeque<u8>,
    acks: usize,
    iflag: Vec<bool>,
}

impl TestBus {
    fn new() -> TestBus {
        TestBus {
            memory: vec![0; 0x10_0000],
            inputs: VecDeque::new(),
            outputs: Vec::new(),
            vectors: VecDeque::new(),
            acks: 0,
            iflag: Vec::new(),
        }
    }

    fn load(&mut self, at: u32, bytes: &[u8]) {
        for (i, &byte) in bytes.iter().enumerate() {
            self.memory[(at as usize + i) & 0xf_ffff] = byte;
        }
    }

    fn word(&self, at: u32) -> u16 {
        u16::from_le_bytes([
            self.memory[at as usize],
            self.memory[(at as usize + 1) & 0xf_ffff],
        ])
    }

    fn set_word(&mut self, at: u32, value: u16) {
        self.load(at, &value.to_le_bytes());
    }

    /// Interrupt `n` calls `segment:offset`.
    fn set_vector(&mut self, n: u8, segment: u16, offset: u16) {
        self.set_word(u32::from(n) * 4, offset);
        self.set_word(u32::from(n) * 4 + 2, segment);
    }
}

impl Bus for TestBus {
    fn read(&mut self, address: u32) -> u8 {
        self.memory[address as usize]
    }

    fn write(&mut self, address: u32, value: u8) {
        self.memory[address as usize] = value;
    }

    fn input(&mut self, port: u16) -> u8 {
        self.inputs.pop_front().unwrap_or(port as u8 ^ 0x5a)
    }

    fn output(&mut self, port: u16, value: u8) {
        self.outputs.push((port, value));
    }

    fn interrupt_ack(&mut self) -> u8 {
        self.acks += 1;
        self.vectors.pop_front().unwrap_or(0xff)
    }

    fn interrupt_flag(&mut self, set: bool) {
        self.iflag.push(set);
    }
}

/// Code at 0000:0100, the stack at 0000:F000, DS 0x3000, ES 0x5000, SS 0.
fn machine<const NEC: bool>(code: &[u8]) -> (Cpu<NEC>, TestBus) {
    let mut bus = TestBus::new();
    bus.load(0x100, code);
    let mut cpu = Cpu::<NEC>::new();
    cpu.set_sreg(CS, 0);
    cpu.set_ip(0x100);
    cpu.set_sreg(DS, 0x3000);
    cpu.set_sreg(ES, 0x5000);
    cpu.set_reg(SP, 0xf000);
    (cpu, bus)
}

fn run<const NEC: bool>(cpu: &mut Cpu<NEC>, bus: &mut TestBus, steps: usize) -> u64 {
    (0..steps).map(|_| u64::from(cpu.step(bus))).sum()
}

/// Steps until IP reaches `ip`; the cycles.
fn run_to<const NEC: bool>(cpu: &mut Cpu<NEC>, bus: &mut TestBus, ip: u16) -> u64 {
    let mut cycles = 0;
    for _ in 0..1_000_000 {
        if cpu.ip() == ip {
            return cycles;
        }
        cycles += u64::from(cpu.step(bus));
    }
    panic!("IP never reached {ip:04x}");
}

/// The arithmetic flags.
const ARITH: u16 = CARRY | PARITY | AUX | ZERO | SIGN | OVERFLOW;

fn parity(value: u32) -> bool {
    (value as u8).count_ones().is_multiple_of(2)
}

/// The flags of a result (`bits` wide) with carry, aux and overflow.
fn flags_of(result: u32, bits: u32, carry: bool, aux: bool, overflow: bool) -> u16 {
    let mask = (1u32 << bits) - 1;
    let sign = 1u32 << (bits - 1);
    let r = result & mask;
    let mut f = 0;
    if carry {
        f |= CARRY;
    }
    if parity(r) {
        f |= PARITY;
    }
    if aux {
        f |= AUX;
    }
    if r == 0 {
        f |= ZERO;
    }
    if r & sign != 0 {
        f |= SIGN;
    }
    if overflow {
        f |= OVERFLOW;
    }
    f
}

#[test]
fn reset_state() {
    let cpu = I8086::new();
    assert_eq!(cpu.sreg(CS), 0xffff);
    assert_eq!(cpu.ip(), 0);
    assert_eq!(cpu.pc(), 0xffff0);
    assert_eq!(cpu.flags(), 0xf002);
    assert_eq!(V20::new().flags(), 0xf002);
}

/// MOV AX,[ea] from `code`, with BX, SI, DI, BP and DS, SS set.
fn load_ax<const NEC: bool>(bus: &mut TestBus, code: &[u8]) -> u16 {
    bus.load(0x100, code);
    let mut cpu = Cpu::<NEC>::new();
    cpu.set_sreg(CS, 0);
    cpu.set_ip(0x100);
    cpu.set_sreg(DS, 0x3000);
    cpu.set_sreg(SS, 0x4000);
    cpu.set_reg(BX, 0x1000);
    cpu.set_reg(SI, 0x0200);
    cpu.set_reg(DI, 0x0030);
    cpu.set_reg(BP, 0x2000);
    cpu.step(bus);
    cpu.reg(AX)
}

#[test]
fn effective_addresses() {
    let (bx, si, di, bp) = (0x1000u16, 0x0200u16, 0x0030u16, 0x2000u16);
    let (ds, ss) = (0x3000u32, 0x4000u32);
    for mode in 0..3u8 {
        for rm in 0..8u8 {
            for disp in [0u16, 0x7f, 0xff80, 0x1234] {
                let disp = if mode == 1 {
                    disp as u8 as i8 as u16
                } else {
                    disp
                };
                let (base, seg) = match rm {
                    0 => (bx.wrapping_add(si), ds),
                    1 => (bx.wrapping_add(di), ds),
                    2 => (bp.wrapping_add(si), ss),
                    3 => (bp.wrapping_add(di), ss),
                    4 => (si, ds),
                    5 => (di, ds),
                    6 if mode == 0 => (0, ds),
                    6 => (bp, ss),
                    _ => (bx, ds),
                };
                let offset = if mode == 0 && rm == 6 {
                    0x1234
                } else {
                    base.wrapping_add(if mode == 0 { 0 } else { disp })
                };
                let address = (seg << 4) + u32::from(offset);
                let mut code = vec![0x8b, mode << 6 | rm];
                match mode {
                    0 if rm == 6 => code.extend_from_slice(&0x1234u16.to_le_bytes()),
                    1 => code.push(disp as u8),
                    2 => code.extend_from_slice(&disp.to_le_bytes()),
                    _ => {}
                }
                let mut bus = TestBus::new();
                bus.set_word(address, 0xbeef ^ offset);
                assert_eq!(load_ax::<false>(&mut bus, &code), 0xbeef ^ offset);
                assert_eq!(load_ax::<true>(&mut bus, &code), 0xbeef ^ offset);
            }
        }
    }
}

fn segment_overrides<const NEC: bool>() {
    // ES: MOV AX,[BX]; CS: MOV CX,[BP]; SS: MOV DX,[SI]
    let (mut cpu, mut bus) =
        machine::<NEC>(&[0x26, 0x8b, 0x07, 0x2e, 0x8b, 0x4e, 0x00, 0x36, 0x8b, 0x14]);
    bus.set_word(0x50010, 0x1111);
    bus.set_word(0x00020, 0x2222);
    bus.set_word(0x00030, 0x3333);
    cpu.set_reg(BX, 0x10);
    cpu.set_reg(BP, 0x20);
    cpu.set_reg(SI, 0x30);
    run(&mut cpu, &mut bus, 3);
    assert_eq!([AX, CX, DX].map(|r| cpu.reg(r)), [0x1111, 0x2222, 0x3333]);
}

#[test]
fn segment_overrides_apply() {
    segment_overrides::<false>();
    segment_overrides::<true>();
}

#[test]
fn moves_exchanges_and_pointers() {
    // MOV [0x0010],AX (A3); MOV CL,[0x0010] (8A 0E 10 00); XCHG AX,DX (92);
    // XCHG [BX],CH (86 2F); LES SI,[BX] (C4 37); LDS DI,[BX+4] (C5 7F 04);
    // MOV ES,AX (8E C0); MOV BX,ES (8C C3); LEA BP,[BX+SI+0x10] (8D 68 10)
    let code = [
        0xa3, 0x10, 0x00, 0x8a, 0x0e, 0x10, 0x00, 0x92, 0x86, 0x2f, 0xc4, 0x37, 0xc5, 0x7f, 0x04,
        0x8e, 0xc0, 0x8c, 0xc3, 0x8d, 0x68, 0x10,
    ];
    let (mut cpu, mut bus) = machine::<false>(&code);
    cpu.set_reg(AX, 0x1234);
    cpu.set_reg(DX, 0x5678);
    cpu.set_reg(CX, 0xab00);
    cpu.set_reg(BX, 0x20);
    bus.load(0x30020, &[0x99, 0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22]);
    cpu.step(&mut bus);
    assert_eq!(bus.word(0x30010), 0x1234);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(CX), 0xab34);
    cpu.step(&mut bus);
    assert_eq!((cpu.reg(AX), cpu.reg(DX)), (0x5678, 0x1234));
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(CX), 0x9934);
    assert_eq!(bus.memory[0x30020], 0xab);
    cpu.step(&mut bus);
    assert_eq!((cpu.reg(SI), cpu.sreg(ES)), (0x88ab, 0x6677));
    cpu.step(&mut bus);
    assert_eq!((cpu.reg(DI), cpu.sreg(DS)), (0x4455, 0x2233));
    cpu.step(&mut bus);
    assert_eq!(cpu.sreg(ES), 0x5678);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(BX), 0x5678);
    cpu.step(&mut bus);
    assert_eq!(
        cpu.reg(BP),
        0x5678u16.wrapping_add(0x88ab).wrapping_add(0x10)
    );
}

#[test]
fn stack_calls_and_returns() {
    // CALL +3; HLT; NOP; NOP; at 0x106: PUSH AX; POP BX; PUSH SP; POP AX; RET
    let code = [
        0xe8, 0x03, 0x00, 0xf4, 0x90, 0x90, 0x50, 0x5b, 0x54, 0x58, 0xc3,
    ];
    let (mut cpu, mut bus) = machine::<false>(&code);
    cpu.set_reg(AX, 0x4321);
    cpu.step(&mut bus);
    assert_eq!(cpu.ip(), 0x106);
    assert_eq!(bus.word(0xeffe), 0x103);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.reg(BX), 0x4321);
    cpu.step(&mut bus);
    // PUSH SP pushes SP after the push.
    assert_eq!(bus.word(0xeffc), 0xeffc);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0xeffc);
    cpu.step(&mut bus);
    assert_eq!(cpu.ip(), 0x103);
    assert_eq!(cpu.reg(SP), 0xf000);
    cpu.step(&mut bus);
    assert!(cpu.halted());
    // Far: CALL 0x0020:0x0004; at 0x204: RETF 2
    let (mut cpu, mut bus) = machine::<false>(&[0x9a, 0x04, 0x00, 0x20, 0x00]);
    bus.load(0x204, &[0xca, 0x02, 0x00]);
    cpu.step(&mut bus);
    assert_eq!((cpu.sreg(CS), cpu.ip()), (0x20, 4));
    cpu.step(&mut bus);
    assert_eq!((cpu.sreg(CS), cpu.ip()), (0, 0x105));
    assert_eq!(cpu.reg(SP), 0xf002);
    // Indirect: CALL [BX]; JMP FAR [BX+2]
    let (mut cpu, mut bus) = machine::<false>(&[0xff, 0x17]);
    bus.set_word(0x30000, 0x0300);
    cpu.step(&mut bus);
    assert_eq!(cpu.ip(), 0x300);
    bus.load(0x300, &[0xff, 0x6f, 0x02]);
    bus.set_word(0x30002, 0x0011);
    bus.set_word(0x30004, 0x0022);
    cpu.step(&mut bus);
    assert_eq!((cpu.sreg(CS), cpu.ip()), (0x22, 0x11));
}

#[test]
fn conditional_jumps_and_loops() {
    let flag_sets = [
        0u16,
        CARRY,
        ZERO,
        SIGN,
        OVERFLOW,
        PARITY,
        CARRY | ZERO,
        SIGN | OVERFLOW,
    ];
    for code in 0x70..=0x7fu8 {
        for &flags in &flag_sets {
            let cf = flags & CARRY != 0;
            let zf = flags & ZERO != 0;
            let sf = flags & SIGN != 0;
            let of = flags & OVERFLOW != 0;
            let pf = flags & PARITY != 0;
            let base = match (code >> 1) & 7 {
                0 => of,
                1 => cf,
                2 => zf,
                3 => cf || zf,
                4 => sf,
                5 => pf,
                6 => sf != of,
                _ => zf || sf != of,
            };
            let taken = base != (code & 1 != 0);
            // The 8086 runs 0x60 to 0x6F as these.
            for alias in [code, code - 0x10] {
                let (mut cpu, mut bus) = machine::<false>(&[alias, 0x10]);
                cpu.set_flags(flags);
                let cycles = cpu.step(&mut bus);
                assert_eq!(cpu.ip(), if taken { 0x112 } else { 0x102 });
                assert_eq!(cycles, if taken { 16 } else { 4 });
            }
        }
    }
    // MOV CX,3; loop: INC AX; LOOP loop; JCXZ +1; HLT; HLT
    let (mut cpu, mut bus) =
        machine::<false>(&[0xb9, 0x03, 0x00, 0x40, 0xe2, 0xfd, 0xe3, 0x01, 0xf4, 0xf4]);
    run_to(&mut cpu, &mut bus, 0x109);
    assert_eq!(cpu.reg(AX), 3);
    // LOOPE stops at a difference, LOOPNE at an equality.
    let (mut cpu, mut bus) = machine::<false>(&[0x40, 0x3c, 0x02, 0xe1, 0xfb]);
    cpu.set_reg(CX, 10);
    cpu.set_reg(AX, 1);
    run_to(&mut cpu, &mut bus, 0x105);
    assert_eq!(cpu.reg(AX), 3);
    let (mut cpu, mut bus) = machine::<false>(&[0x40, 0x3c, 0x05, 0xe0, 0xfb]);
    cpu.set_reg(CX, 10);
    run_to(&mut cpu, &mut bus, 0x105);
    assert_eq!(cpu.reg(AX), 5);
}

#[test]
fn the_8086s_undocumented_opcodes() {
    // 0xC0 as RET imm; 0xC9 as RETF; SALC; POP CS
    let (mut cpu, mut bus) = machine::<false>(&[0xc0, 0x04, 0x00]);
    bus.set_word(0xf000, 0x0200);
    cpu.step(&mut bus);
    assert_eq!((cpu.ip(), cpu.reg(SP)), (0x200, 0xf006));
    let (mut cpu, mut bus) = machine::<false>(&[0xc9]);
    bus.set_word(0xf000, 0x0010);
    bus.set_word(0xf002, 0x0040);
    cpu.step(&mut bus);
    assert_eq!((cpu.sreg(CS), cpu.ip()), (0x40, 0x10));
    let (mut cpu, mut bus) = machine::<false>(&[0xd6, 0x0f]);
    cpu.set_flags(CARRY);
    bus.set_word(0xf000, 0x0050);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX) & 0xff, 0xff);
    cpu.step(&mut bus);
    assert_eq!(cpu.sreg(CS), 0x50);
}

#[test]
fn string_instructions() {
    // CLD; MOVSB; MOVSW; STD; LODSB; CLD; STOSW; SCASB; CMPSB
    let code = [0xfc, 0xa4, 0xa5, 0xfd, 0xac, 0xfc, 0xab, 0xae, 0xa6];
    let (mut cpu, mut bus) = machine::<false>(&code);
    bus.load(0x30000, &[0x11, 0x22, 0x33, 0x44]);
    run(&mut cpu, &mut bus, 3);
    assert_eq!(&bus.memory[0x50000..0x50003], &[0x11, 0x22, 0x33]);
    assert_eq!((cpu.reg(SI), cpu.reg(DI)), (3, 3));
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.reg(AX) & 0xff, 0x44);
    assert_eq!(cpu.reg(SI), 2);
    cpu.set_reg(AX, 0xbbaa);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(bus.word(0x50003), 0xbbaa);
    // SCASB: AL (0xAA) against ES:[5] (0).
    cpu.step(&mut bus);
    assert_eq!(cpu.flags() & (ZERO | SIGN), SIGN);
    // CMPSB: DS:[2] (0x33) against ES:[6] (0).
    cpu.step(&mut bus);
    assert_eq!(cpu.flags() & (ZERO | CARRY), 0);
}

fn rep_movsb<const NEC: bool>() {
    // REP MOVSB of 1000 bytes; HLT
    let (mut cpu, mut bus) = machine::<NEC>(&[0xf3, 0xa4, 0xf4]);
    for i in 0..1000usize {
        bus.memory[0x30000 + i] = (i * 7) as u8;
    }
    cpu.set_reg(CX, 1000);
    let mut steps = 0;
    while cpu.ip() != 0x102 {
        cpu.step(&mut bus);
        steps += 1;
    }
    assert!(steps > 10, "the copy takes several steps");
    assert_eq!(cpu.reg(CX), 0);
    assert_eq!((cpu.reg(SI), cpu.reg(DI)), (1000, 1000));
    assert_eq!(bus.memory[0x50000..0x503e8], bus.memory[0x30000..0x303e8]);
}

#[test]
fn repeated_strings() {
    rep_movsb::<false>();
    rep_movsb::<true>();
    // REPE CMPSB stops after the first difference.
    let (mut cpu, mut bus) = machine::<false>(&[0xf3, 0xa6]);
    bus.load(0x30000, b"chess king");
    bus.load(0x50000, b"chess kong");
    cpu.set_reg(CX, 10);
    cpu.step(&mut bus);
    assert_eq!(cpu.ip(), 0x102);
    assert_eq!(cpu.reg(CX), 2);
    assert_eq!(cpu.reg(SI), 8);
    assert_eq!(cpu.flags() & ZERO, 0);
    // REPNE SCASB finds a byte.
    let (mut cpu, mut bus) = machine::<true>(&[0xf2, 0xae]);
    bus.load(0x50000, b"abcdefgh");
    cpu.set_reg(CX, 8);
    cpu.set_reg(AX, u16::from(b'e'));
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(DI), 5);
    assert_eq!(cpu.reg(CX), 3);
    assert_ne!(cpu.flags() & ZERO, 0);
    // REP with CX 0 does nothing; REP STOSW with DF set steps down.
    let (mut cpu, mut bus) = machine::<false>(&[0xf3, 0xab, 0xfd, 0xf3, 0xab]);
    cpu.set_reg(AX, 0x1234);
    cpu.set_reg(DI, 0x10);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.reg(DI), 0x10);
    cpu.set_reg(CX, 3);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(DI), 0x0a);
    assert_eq!(bus.word(0x5000e), 0x1234);
    assert_eq!(bus.word(0x5000c), 0x1234);
    // A segment override on the source: REP ES: MOVSB copies ES to ES.
    let (mut cpu, mut bus) = machine::<true>(&[0xf3, 0x26, 0xa4]);
    bus.load(0x50000, b"xy");
    cpu.set_reg(CX, 2);
    cpu.set_reg(DI, 0x10);
    cpu.step(&mut bus);
    assert_eq!(&bus.memory[0x50010..0x50012], b"xy");
    // The V20's REPC and REPNC look at CF after a comparison only.
    let (mut cpu, mut bus) = machine::<true>(&[0x65, 0xa4, 0x65, 0xa6]);
    cpu.set_reg(CX, 4);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(CX), 0);
    cpu.set_reg(CX, 4);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(CX), 3);
    let (mut cpu, mut bus) = machine::<true>(&[0x64, 0xa4]);
    cpu.set_reg(CX, 4);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(CX), 0);
}

fn interrupt_in_rep<const NEC: bool>() {
    // STI; REP STOSB of 2000 bytes, an interrupt in the middle: its handler (IRET) runs,
    // then the fill goes on.
    let (mut cpu, mut bus) = machine::<NEC>(&[0xfb, 0xf3, 0xaa, 0xf4]);
    bus.set_vector(0x20, 0x0000, 0x0400);
    bus.load(0x400, &[0xcf]);
    bus.vectors.push_back(0x20);
    cpu.set_reg(CX, 2000);
    cpu.set_reg(AX, 0x55);
    run(&mut cpu, &mut bus, 4);
    assert!(cpu.reg(CX) < 2000 && cpu.reg(CX) > 0);
    cpu.hold_irq();
    cpu.step(&mut bus);
    assert_eq!(bus.acks, 1);
    while cpu.ip() != 0x103 {
        cpu.step(&mut bus);
    }
    assert_eq!(cpu.reg(CX), 0);
    assert!(bus.memory[0x50000..0x507d0].iter().all(|&b| b == 0x55));
}

#[test]
fn interrupts_during_a_repeat() {
    interrupt_in_rep::<false>();
    interrupt_in_rep::<true>();
}

#[test]
fn port_input_and_output() {
    // IN AL,0x12; OUT 0x34,AL; MOV DX,0x0f; IN AX,DX; OUT DX,AX
    let (mut cpu, mut bus) =
        machine::<false>(&[0xe4, 0x12, 0xe6, 0x34, 0xba, 0x0f, 0x00, 0xed, 0xef]);
    bus.inputs.push_back(0x77);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.reg(AX) & 0xff, 0x77);
    assert_eq!(bus.outputs, [(0x34, 0x77)]);
    run(&mut cpu, &mut bus, 3);
    assert_eq!(cpu.reg(AX), u16::from_le_bytes([0x0f ^ 0x5a, 0x10 ^ 0x5a]));
    assert_eq!(
        &bus.outputs[1..],
        &[(0x0f, 0x0f ^ 0x5a), (0x10, 0x10 ^ 0x5a)]
    );
}

fn external_interrupts<const NEC: bool>() {
    // STI; NOP; NOP; NOP; HLT — the handler at 0x0040:0000: IRET
    let (mut cpu, mut bus) = machine::<NEC>(&[0xfb, 0x90, 0x90, 0x90, 0xf4]);
    bus.set_vector(0x08, 0x0040, 0x0000);
    bus.load(0x400, &[0xcf]);
    bus.vectors.push_back(0x08);
    cpu.hold_irq();
    cpu.step(&mut bus);
    // The 8086 runs one instruction after STI first.
    if !NEC {
        assert_eq!(bus.acks, 0);
        cpu.step(&mut bus);
        assert_eq!(cpu.ip(), 0x102);
    }
    cpu.step(&mut bus);
    assert_eq!(bus.acks, 1);
    // The handler's IRET ran in the same step.
    assert_eq!(cpu.ip(), if NEC { 0x101 } else { 0x102 });
    assert!(!cpu.irq(), "a held line drops when acknowledged");
    assert_eq!(cpu.flags() & INTERRUPT, INTERRUPT);
    // IF clear: the line waits.
    let (mut cpu, mut bus) = machine::<NEC>(&[0xfa, 0x90, 0xfb, 0x90, 0x90]);
    bus.set_vector(0xff, 0x0040, 0x0000);
    bus.load(0x400, &[0xcf]);
    cpu.set_irq(true);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(bus.acks, 0);
    run(&mut cpu, &mut bus, 3);
    assert!(bus.acks > 0);
    // A level line stays up after the interrupt until the machine drops it (the 8086); the
    // V20 drops its request when it takes it.
    assert_eq!(cpu.irq(), !NEC);
}

#[test]
fn interrupts() {
    external_interrupts::<false>();
    external_interrupts::<true>();
    // HLT until an interrupt.
    let (mut cpu, mut bus) = machine::<false>(&[0xfb, 0xf4, 0x90]);
    bus.set_vector(0xff, 0x0040, 0x0000);
    bus.load(0x400, &[0xcf]);
    run(&mut cpu, &mut bus, 5);
    assert!(cpu.halted());
    cpu.hold_irq();
    cpu.step(&mut bus);
    assert!(!cpu.halted());
    assert_eq!(cpu.ip(), 0x102);
    // INT 0x21 and INTO.
    let (mut cpu, mut bus) = machine::<false>(&[0xcd, 0x21, 0xce]);
    bus.set_vector(0x21, 0x0050, 0x0006);
    bus.set_vector(4, 0x0060, 0x0000);
    cpu.set_flags(OVERFLOW | INTERRUPT | CARRY);
    cpu.step(&mut bus);
    assert_eq!((cpu.sreg(CS), cpu.ip()), (0x50, 6));
    assert_eq!(bus.word(0xeffa), 0x102);
    assert_eq!(bus.word(0xeffc), 0);
    assert_eq!(bus.word(0xeffe), 0xfa03);
    assert_eq!(cpu.flags() & INTERRUPT, 0);
    bus.load(0x506, &[0xcf]);
    cpu.step(&mut bus);
    assert_eq!(cpu.flags() & (INTERRUPT | CARRY), INTERRUPT | CARRY);
    cpu.step(&mut bus);
    assert_eq!(cpu.sreg(CS), 0x60);
}

#[test]
fn the_8086_shows_its_interrupt_flag() {
    // STI; CLI; STI; PUSHF; CLI; POPF (IF set again)
    let (mut cpu, mut bus) = machine::<false>(&[0xfb, 0xfa, 0xfb, 0x9c, 0xfa, 0x9d]);
    run(&mut cpu, &mut bus, 6);
    assert_eq!(bus.iflag, [true, false, true, false, true]);
    // An interrupt clears it, IRET sets it again.
    let (mut cpu, mut bus) = machine::<false>(&[0xfb, 0x90, 0x90]);
    bus.set_vector(0xff, 0x0040, 0x0000);
    bus.load(0x400, &[0x90, 0xcf]);
    run(&mut cpu, &mut bus, 2);
    cpu.hold_irq();
    run(&mut cpu, &mut bus, 2);
    assert_eq!(bus.iflag, [true, false, true]);
    // The V20 has no such pin.
    let (mut cpu, mut bus) = machine::<true>(&[0xfb, 0xfa]);
    run(&mut cpu, &mut bus, 2);
    assert!(bus.iflag.is_empty());
}

#[test]
fn flags_by_lahf_sahf_pushf_popf() {
    // SAHF; LAHF; PUSHF; POP BX; PUSH CX; POPF
    let (mut cpu, mut bus) = machine::<false>(&[0x9e, 0x9f, 0x9c, 0x5b, 0x51, 0x9d]);
    cpu.set_reg(AX, 0xd5ff);
    cpu.set_reg(CX, 0x0cd5);
    run(&mut cpu, &mut bus, 4);
    assert_eq!(cpu.reg(AX) >> 8, 0xd7);
    assert_eq!(cpu.reg(BX), 0xf0d7);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.flags(), 0xfcd7);
}

fn sum_of_a_table<const NEC: bool>() -> u16 {
    // MOV SI,0; MOV CX,10; XOR AX,AX; loop: ADD AL,[SI]; ADC AH,0; INC SI; LOOP loop; HLT
    let code = [
        0xbe, 0x00, 0x00, 0xb9, 0x0a, 0x00, 0x31, 0xc0, 0x02, 0x04, 0x80, 0xd4, 0x00, 0x46, 0xe2,
        0xf8, 0xf4,
    ];
    let (mut cpu, mut bus) = machine::<NEC>(&code);
    bus.load(0x30000, &[200, 150, 100, 250, 1, 2, 3, 4, 5, 6]);
    run_to(&mut cpu, &mut bus, 0x111);
    cpu.reg(AX)
}

#[test]
fn program_sum_of_a_table() {
    assert_eq!(sum_of_a_table::<false>(), 721);
    assert_eq!(sum_of_a_table::<true>(), 721);
}

#[test]
fn snapshots_by_clone() {
    let code = [
        0xbe, 0x00, 0x00, 0xb9, 0x0a, 0x00, 0x31, 0xc0, 0x02, 0x04, 0x80, 0xd4, 0x00, 0x46, 0xe2,
        0xf8, 0xeb, 0xee,
    ];
    let (mut cpu, mut bus) = machine::<true>(&code);
    run(&mut cpu, &mut bus, 20);
    let snapshot = cpu.clone();
    let memory = bus.memory.clone();
    run(&mut cpu, &mut bus, 500);
    let mut again = snapshot.clone();
    let mut bus2 = TestBus::new();
    bus2.memory = memory;
    run(&mut again, &mut bus2, 500);
    assert_eq!(again, cpu);
    assert_ne!(snapshot, cpu);
}

/// Instructions per second on this machine (`--ignored --nocapture`, in release).
#[test]
#[ignore = "a measure, read by hand"]
fn measure_speed() {
    let code = [
        0xbe, 0x00, 0x00, 0xb9, 0x0a, 0x00, 0x31, 0xc0, 0x02, 0x04, 0x80, 0xd4, 0x00, 0x46, 0xe2,
        0xf8, 0xeb, 0xee,
    ];
    let (mut cpu, mut bus) = machine::<false>(&code);
    measure("8086", &mut cpu, &mut bus);
}
