mod cdp1806;
mod conformance;

use super::*;

/// What the tests read and set, and no machine does.
impl Cpu {
    /// Sets the interrupt line, a level: asserted, the CPU takes an interrupt after each
    /// instruction while IE (and XIE on the CDP1806) is set.
    fn set_irq(&mut self, asserted: bool) {
        self.irq = asserted;
        self.irq_hold = false;
    }

    /// Q, the output line.
    fn q(&self) -> bool {
        self.q
    }

    /// R(P): the address of the next instruction.
    fn pc(&self) -> u16 {
        self.r[usize::from(self.p & 0xf)]
    }
}

/// 64 KB of RAM, the ports and EF lines, and what the CPU did with them.
struct TestBus {
    memory: Vec<u8>,
    inputs: [u8; 8],
    outputs: Vec<(u8, u8)>,
    ef: [bool; 4],
    q: Vec<bool>,
    reads: Vec<u16>,
}

impl TestBus {
    fn new() -> TestBus {
        TestBus {
            memory: vec![0; 0x10000],
            inputs: [0; 8],
            outputs: Vec::new(),
            ef: [false; 4],
            q: Vec::new(),
            reads: Vec::new(),
        }
    }

    fn load(&mut self, address: u16, bytes: &[u8]) {
        for (i, &byte) in bytes.iter().enumerate() {
            self.memory[usize::from(address.wrapping_add(i as u16))] = byte;
        }
    }
}

impl Bus for TestBus {
    fn read(&mut self, address: u16) -> u8 {
        self.reads.push(address);
        self.memory[usize::from(address)]
    }

    fn write(&mut self, address: u16, value: u8) {
        self.memory[usize::from(address)] = value;
    }

    fn input(&mut self, port: u8) -> u8 {
        self.inputs[usize::from(port)]
    }

    fn output(&mut self, port: u8, value: u8) {
        self.outputs.push((port, value));
    }

    fn ef(&mut self, line: u8) -> bool {
        self.ef[usize::from(line - 1)]
    }

    fn q(&mut self, on: bool) {
        self.q.push(on);
    }
}

/// A CPU past its initialisation cycle, its program at `at` and run by R3.
fn machine(model: Model, at: u16, program: &[u8]) -> (Cpu, TestBus) {
    let mut bus = TestBus::new();
    bus.load(at, program);
    let mut cpu = Cpu::new(model);
    assert_eq!(cpu.step(&mut bus), 9);
    cpu.p = 3;
    cpu.r[3] = at;
    (cpu, bus)
}

/// Steps until the program reaches IDL; the clocks it took.
fn run(cpu: &mut Cpu, bus: &mut TestBus) -> u64 {
    let start = cpu.cycles;
    for _ in 0..1_000_000 {
        if cpu.is_idle() {
            return cpu.cycles - start;
        }
        cpu.step(bus);
    }
    panic!("the program did not reach IDL");
}

/// Steps until the CPU takes an interrupt; the clocks before it.
fn until_interrupt(cpu: &mut Cpu, bus: &mut TestBus) -> u64 {
    let start = cpu.cycles;
    for _ in 0..1_000_000 {
        let before = cpu.cycles;
        let clocks = cpu.step(bus);
        if cpu.p == 1 && cpu.x == 2 && !cpu.ie && clocks == MACHINE_CYCLE {
            return before - start;
        }
    }
    panic!("no interrupt");
}

/// The BCD byte of 0 to 99.
fn bcd(n: u32) -> u8 {
    (((n / 10) << 4) | (n % 10)) as u8
}

#[test]
fn reset_and_initialisation() {
    let mut bus = TestBus::new();
    bus.load(0x0100, &[0x7b]);
    let mut cpu = Cpu::new(Model::Cdp1802);
    assert_eq!(cpu.step(&mut bus), 9);
    assert_eq!((cpu.p, cpu.x, cpu.r[0], cpu.t), (0, 0, 0, 0));
    assert!(cpu.ie && !cpu.q());
    assert_eq!(bus.q, [false]);

    // SEQ, then registers as a program would leave them.
    cpu.p = 3;
    cpu.r[3] = 0x0100;
    assert_eq!(cpu.step(&mut bus), 16);
    assert!(cpu.q());
    cpu.x = 0xa;
    cpu.r[0] = 0x1234;
    cpu.r[5] = 0x5555;
    cpu.d = 0x77;
    cpu.df = true;
    cpu.ie = false;

    cpu.reset();
    assert!(!cpu.q() && cpu.ie);
    assert_eq!(cpu.step(&mut bus), 9);
    assert_eq!(cpu.t, 0xa3);
    assert_eq!((cpu.p, cpu.x, cpu.r[0], cpu.pc()), (0, 0, 0, 0));
    assert_eq!(
        (cpu.r[3], cpu.r[5], cpu.d, cpu.df),
        (0x0101, 0x5555, 0x77, true)
    );
    assert_eq!(bus.q, [false, true, false]);
    assert_eq!(cpu.cycles, 9 + 16 + 9);
}

#[test]
fn the_first_instruction_runs_before_an_interrupt() {
    let mut bus = TestBus::new();
    bus.load(0, &[0xf8, 0x42]);
    let mut cpu = Cpu::new(Model::Cdp1802);
    cpu.set_irq(true);
    assert_eq!(cpu.step(&mut bus), 9);
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!(cpu.d, 0x42);
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!((cpu.p, cpu.x, cpu.t, cpu.ie), (1, 2, 0x00, false));
}

#[test]
fn memory_reference() {
    let program = [
        0x05, // LDN R5
        0x45, // LDA R5
        0x45, // LDA R5
        0x55, // STR R5
        0xe6, // SEX 6
        0xf0, // LDX
        0x72, // LDXA
        0x73, // STXD
        0xf8, 0x99, // LDI 99
        0x47, // LDA R7
    ];
    let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
    bus.load(0x2000, &[0x11, 0x22]);
    bus.load(0x3000, &[0x33, 0x44]);
    cpu.r[5] = 0x2000;
    cpu.r[6] = 0x3000;
    cpu.r[7] = 0xffff;
    bus.memory[0xffff] = 0x5a;

    cpu.step(&mut bus);
    assert_eq!((cpu.d, cpu.r[5]), (0x11, 0x2000));
    cpu.step(&mut bus);
    assert_eq!((cpu.d, cpu.r[5]), (0x11, 0x2001));
    cpu.step(&mut bus);
    assert_eq!((cpu.d, cpu.r[5]), (0x22, 0x2002));
    cpu.step(&mut bus);
    assert_eq!(bus.memory[0x2002], 0x22);
    cpu.step(&mut bus);
    assert_eq!(cpu.x, 6);
    cpu.step(&mut bus);
    assert_eq!((cpu.d, cpu.r[6]), (0x33, 0x3000));
    cpu.step(&mut bus);
    assert_eq!((cpu.d, cpu.r[6]), (0x33, 0x3001));
    cpu.step(&mut bus);
    assert_eq!((bus.memory[0x3001], cpu.r[6]), (0x33, 0x3000));
    cpu.step(&mut bus);
    assert_eq!((cpu.d, cpu.pc()), (0x99, 0x010a));
    cpu.step(&mut bus);
    assert_eq!((cpu.d, cpu.r[7]), (0x5a, 0x0000));
}

#[test]
fn register_operations() {
    for n in 0..16u8 {
        // INC Rn, DEC Rn, DEC Rn, run by R3 (R4 when n is 3).
        let pc = if n == 3 { 4 } else { 3 };
        let program = [0x10 | n, 0x20 | n, 0x20 | n];
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
        cpu.p = pc;
        cpu.r[usize::from(pc)] = 0x0100;
        cpu.r[usize::from(n)] = 0xffff;
        cpu.step(&mut bus);
        assert_eq!(cpu.r[usize::from(n)], 0x0000);
        cpu.step(&mut bus);
        assert_eq!(cpu.r[usize::from(n)], 0xffff);
        cpu.step(&mut bus);
        assert_eq!(cpu.r[usize::from(n)], 0xfffe);
    }

    let program = [
        0x85, // GLO R5
        0x95, // GHI R5
        0xa6, // PLO R6
        0xf8, 0x12, // LDI 12
        0xb6, // PHI R6
        0xe7, // SEX 7
        0x60, // IRX
    ];
    let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
    cpu.r[5] = 0xabcd;
    cpu.r[6] = 0x5555;
    cpu.r[7] = 0xffff;
    cpu.step(&mut bus);
    assert_eq!(cpu.d, 0xcd);
    cpu.step(&mut bus);
    assert_eq!(cpu.d, 0xab);
    cpu.step(&mut bus);
    assert_eq!(cpu.r[6], 0x55ab);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(cpu.r[6], 0x12ab);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(cpu.r[7], 0x0000);
}

#[test]
fn logic_and_shifts() {
    let program = [
        0xf1, // OR
        0xf9, 0x0f, // ORI 0F
        0xf2, // AND
        0xfa, 0x3c, // ANI 3C
        0xf3, // XOR
        0xfb, 0xff, // XRI FF
        0xf8, 0x81, // LDI 81
        0xf6, // SHR
        0x76, // SHRC
        0x76, // SHRC
        0xfe, // SHL
        0x7e, // SHLC
        0xf8, 0x80, // LDI 80
        0x7e, // SHLC
        0x7e, // SHLC
    ];
    let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
    cpu.x = 4;
    cpu.r[4] = 0x2000;
    bus.memory[0x2000] = 0x50;
    cpu.d = 0x0a;
    cpu.df = true;
    let mut expect = |d: u8, df: bool| {
        cpu.step(&mut bus);
        assert_eq!((cpu.d, cpu.df), (d, df));
    };
    // The logic leaves DF alone.
    expect(0x5a, true);
    expect(0x5f, true);
    expect(0x50, true);
    expect(0x10, true);
    expect(0x40, true);
    expect(0xbf, true);
    expect(0x81, true);
    // SHR: bit 0 into DF, 0 into bit 7.
    expect(0x40, true);
    // SHRC: DF into bit 7, bit 0 into DF.
    expect(0xa0, false);
    expect(0x50, false);
    // SHL: bit 7 into DF; SHLC: DF into bit 0.
    expect(0xa0, false);
    expect(0x40, true);
    expect(0x80, true);
    expect(0x01, true);
    expect(0x03, false);
}

#[test]
fn arithmetic_matches_its_definition() {
    let sum = |a: u8, b: u8, carry: bool| {
        let s = u16::from(a) + u16::from(b) + u16::from(carry);
        (s as u8, s > 0xff)
    };
    // DF set: no borrow.
    let difference = |a: u8, b: u8, borrow: bool| {
        let s = i16::from(a) - i16::from(b) - i16::from(borrow);
        (s as u8, s >= 0)
    };
    let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &[]);
    cpu.x = 4;
    cpu.r[4] = 0x2000;
    let ops = [
        0xf4, 0xfc, 0x74, 0x7c, 0xf5, 0xfd, 0x75, 0x7d, 0xf7, 0xff, 0x77, 0x7f,
    ];
    for op in ops {
        for a in 0..=255u8 {
            for b in 0..=255u8 {
                for c in [false, true] {
                    bus.load(0x0100, &[op, b]);
                    bus.memory[0x2000] = b;
                    bus.reads.clear();
                    cpu.r[3] = 0x0100;
                    cpu.d = a;
                    cpu.df = c;
                    assert_eq!(cpu.step(&mut bus), 16);
                    let expected = match op & 0xf7 {
                        // ADD, ADI; ADC, ADCI
                        0xf4 => sum(a, b, false),
                        0x74 => sum(a, b, c),
                        // SD, SDI; SDB, SDBI
                        0xf5 => difference(b, a, false),
                        0x75 => difference(b, a, !c),
                        // SM, SMI; SMB, SMBI
                        0xf7 => difference(a, b, false),
                        _ => difference(a, b, !c),
                    };
                    assert_eq!((cpu.d, cpu.df), expected, "{op:02x}: {a:02x} {b:02x} {c}");
                    let immediate = op & 0x08 != 0;
                    assert_eq!(cpu.pc(), if immediate { 0x0102 } else { 0x0101 });
                    assert_eq!(cpu.r[4], 0x2000);
                }
            }
        }
    }
}

/// The conditions all true (Q, D = 0, DF, IE, EF1–4) or all false.
fn conditions(cpu: &mut Cpu, bus: &mut TestBus, on: bool) {
    cpu.q = on;
    cpu.d = u8::from(!on);
    cpu.df = on;
    cpu.ie = on;
    bus.ef = [on; 4];
}

#[test]
fn short_branches() {
    for op in 0x30..=0x3fu8 {
        for on in [true, false] {
            let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0120, &[op, 0x42]);
            conditions(&mut cpu, &mut bus, on);
            assert_eq!(cpu.step(&mut bus), 16);
            let taken = match op {
                0x30 => true,
                0x38 => false,
                0x31..=0x37 => on,
                _ => !on,
            };
            assert_eq!(
                cpu.pc(),
                if taken { 0x0142 } else { 0x0122 },
                "{op:02x} {on}"
            );
        }
    }

    // B1–B4 and BN1–BN4 each look at their own line.
    for line in 1..=4u8 {
        for op in (0x34..=0x37u8).chain(0x3c..=0x3f) {
            let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0120, &[op, 0x42]);
            bus.ef[usize::from(line - 1)] = true;
            cpu.step(&mut bus);
            let own = (op & 3) + 1 == line;
            let taken = if op < 0x38 { own } else { !own };
            let pc = if taken { 0x0142 } else { 0x0122 };
            assert_eq!(cpu.pc(), pc, "{op:02x} EF{line}");
        }
    }

    // The page is the operand's.
    let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x01fe, &[0x30, 0x42]);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x0142);
    let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x01ff, &[0x30, 0x42]);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x0242);
    let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x01ff, &[0x38, 0x42]);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x0201);
}

#[test]
fn long_branches_and_skips() {
    for op in 0xc0..=0xcfu8 {
        for on in [true, false] {
            let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0120, &[op, 0x12, 0x34]);
            conditions(&mut cpu, &mut bus, on);
            assert_eq!(cpu.step(&mut bus), 24);
            let branch = matches!(op, 0xc0..=0xc3 | 0xc9..=0xcb);
            let taken = match op {
                0xc0 | 0xc8 => true,
                0xc4 => false,
                0xc1..=0xc3 | 0xcc..=0xcf => on,
                _ => !on,
            };
            let pc = match (branch, taken) {
                (true, true) => 0x1234,
                (true, false) | (false, true) => 0x0123,
                (false, false) => 0x0121,
            };
            assert_eq!(cpu.pc(), pc, "{op:02x} {on}");
        }
    }
}

#[test]
fn sep_and_sex() {
    // SEP 4 to a subroutine run by R4, which comes back by SEP 3.
    let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &[0xd4, 0xe5, 0x00]);
    bus.load(0x0200, &[0xf8, 0x77, 0xd3]);
    cpu.r[4] = 0x0200;
    run(&mut cpu, &mut bus);
    assert_eq!((cpu.d, cpu.p, cpu.x), (0x77, 3, 5));
    assert_eq!((cpu.r[3], cpu.r[4]), (0x0103, 0x0203));
}

#[test]
fn input_and_output() {
    let program = [
        0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67, // OUT 1–7
        0x69, 0x6a, 0x6b, 0x6c, 0x6d, 0x6e, 0x6f, // INP 1–7
    ];
    let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
    cpu.x = 2;
    cpu.r[2] = 0x3000;
    bus.load(0x3000, &[0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6]);
    bus.inputs = [0xee, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77];
    for _ in 0..7 {
        assert_eq!(cpu.step(&mut bus), 16);
    }
    let expected: Vec<(u8, u8)> = (1..=7).map(|n| (n, 0x9f + n)).collect();
    assert_eq!(bus.outputs, expected);
    assert_eq!(cpu.r[2], 0x3007);
    for n in 1..=7u8 {
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!(cpu.d, n * 0x11);
        assert_eq!(bus.memory[0x3007], n * 0x11);
        assert_eq!(cpu.r[2], 0x3007);
    }
}

#[test]
fn inp_0_on_the_1802_is_the_prefix_on_the_1806() {
    let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &[0x68, 0xc5, 0x12, 0x34]);
    cpu.x = 2;
    cpu.r[2] = 0x3000;
    bus.inputs[0] = 0x99;
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!((cpu.d, bus.memory[0x3000], cpu.pc()), (0x99, 0x99, 0x0101));
    // 0xC5: LSNQ, Q off: a skip.
    assert_eq!(cpu.step(&mut bus), 24);
    assert_eq!(cpu.pc(), 0x0104);

    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &[0x68, 0xc5, 0x12, 0x34]);
    assert_eq!(cpu.step(&mut bus), 40);
    assert_eq!((cpu.r[5], cpu.pc()), (0x1234, 0x0104));
}

#[test]
fn q_line() {
    let program = [
        0x7b, // SEQ
        0x31, 0x04, // BQ 04
        0x00, // IDL
        0x7b, // SEQ
        0x7a, // REQ
        0x39, 0x09, // BNQ 09
        0x00, // IDL
        0xf8, 0x01, // LDI 01
        0x00, // IDL
    ];
    let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
    run(&mut cpu, &mut bus);
    assert_eq!((cpu.d, cpu.pc()), (0x01, 0x010c));
    assert!(!cpu.q());
    assert_eq!(bus.q, [false, true, true, false]);
}

/// An interrupt routine: back to the program by RET, X and P from the stack.
const RETURN: [u8; 3] = [
    0x22, // DEC R2
    0x78, // SAV
    0x70, // RET
];

#[test]
fn interrupt_entry_and_return() {
    let program = [0xf8, 0x01, 0xf8, 0x02, 0x00];
    let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
    bus.load(0x0300, &RETURN);
    cpu.x = 7;
    cpu.r[1] = 0x0300;
    cpu.r[2] = 0x0fff;
    assert_eq!(cpu.step(&mut bus), 16);
    cpu.set_irq(true);
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(
        (cpu.t, cpu.x, cpu.p, cpu.ie, cpu.pc()),
        (0x73, 2, 1, false, 0x0300)
    );
    // Masked by IE: the routine runs, the line still asserted.
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(bus.memory[0x0ffe], 0x73);
    cpu.set_irq(false);
    cpu.step(&mut bus);
    assert_eq!(
        (cpu.x, cpu.p, cpu.ie, cpu.r[2], cpu.pc()),
        (7, 3, true, 0x0fff, 0x0102)
    );
    cpu.step(&mut bus);
    assert_eq!(cpu.d, 0x02);

    // A line still asserted at RET: the interrupt comes back at once.
    let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
    bus.load(0x0300, &RETURN);
    cpu.r[1] = 0x0300;
    cpu.r[2] = 0x0fff;
    cpu.set_irq(true);
    // The first instruction after the initialisation cycle runs first.
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!(cpu.step(&mut bus), 8);
    for _ in 0..3 {
        cpu.step(&mut bus);
    }
    assert_eq!((cpu.p, cpu.ie), (3, true));
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!((cpu.p, cpu.ie, cpu.r[3]), (1, false, 0x0102));
}

#[test]
fn a_held_interrupt_is_released_when_taken() {
    let program = [0xf8, 0x01, 0xf8, 0x02, 0x00];
    let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
    bus.load(0x0300, &RETURN);
    cpu.r[1] = 0x0300;
    cpu.r[2] = 0x0fff;
    assert_eq!(cpu.step(&mut bus), 16);
    cpu.hold_irq();
    assert_eq!(cpu.step(&mut bus), 8);
    for _ in 0..3 {
        cpu.step(&mut bus);
    }
    // Back to the program, the line released: LDI 02 and IDL run.
    assert_eq!(run(&mut cpu, &mut bus), 16 + 16);
    assert_eq!(cpu.d, 0x02);
}

#[test]
fn dis_ret_mark_and_sav() {
    let program = [
        0x71, // DIS: X, P ← 2, 3; IE off
        0xf8, 0x11, // LDI 11
        0xcc, // LSIE: IE off, no skip
        0x79, // MARK: T ← 23, M(R2) ← 23, X ← 3, R2 − 1
        0xe2, // SEX 2
        0x60, // IRX
        0x70, // RET: X, P ← 2, 3; IE on
        0xf8, 0x22, // LDI 22, not reached: the interrupt comes first
    ];
    let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
    cpu.x = 2;
    cpu.r[1] = 0x0300;
    cpu.r[2] = 0x0fff;
    bus.memory[0x0fff] = 0x23;
    cpu.step(&mut bus);
    assert_eq!((cpu.x, cpu.p, cpu.ie, cpu.r[2]), (2, 3, false, 0x1000));
    cpu.set_irq(true);
    cpu.step(&mut bus);
    assert_eq!(cpu.d, 0x11);
    assert_eq!(cpu.step(&mut bus), 24);
    assert_eq!(cpu.pc(), 0x0104);
    cpu.step(&mut bus);
    assert_eq!(
        (cpu.t, bus.memory[0x1000], cpu.x, cpu.r[2]),
        (0x23, 0x23, 3, 0x0fff)
    );
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(cpu.r[2], 0x1000);
    cpu.step(&mut bus);
    assert_eq!((cpu.x, cpu.p, cpu.ie, cpu.r[2]), (2, 3, true, 0x1001));
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!((cpu.t, cpu.p, cpu.r[3]), (0x23, 1, 0x0108));

    // SAV: T to M(R(X)).
    let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &[0x78]);
    cpu.x = 9;
    cpu.r[9] = 0x2345;
    cpu.t = 0x5a;
    cpu.step(&mut bus);
    assert_eq!((bus.memory[0x2345], cpu.r[9]), (0x5a, 0x2345));
}

#[test]
fn idle_waits_for_an_interrupt() {
    for model in [Model::Cdp1802, Model::Cdp1806] {
        let (mut cpu, mut bus) = machine(model, 0x0100, &[0x00, 0xf8, 0x5a, 0x00]);
        bus.load(0x0300, &RETURN);
        cpu.r[0] = 0x4000;
        cpu.r[1] = 0x0300;
        cpu.r[2] = 0x0fff;
        bus.reads.clear();
        assert_eq!(cpu.step(&mut bus), 16);
        assert!(cpu.is_idle());
        // The CDP1802 reads M(R0) in each idle machine cycle, the CDP1806 not.
        let idle_reads = if model == Model::Cdp1802 {
            vec![0x4000]
        } else {
            vec![]
        };
        let mut expected = vec![0x0100];
        expected.extend(&idle_reads);
        assert_eq!(bus.reads, expected);
        for _ in 0..100 {
            bus.reads.clear();
            assert_eq!(cpu.step(&mut bus), 8);
            assert_eq!(bus.reads, idle_reads);
        }
        assert_eq!(cpu.pc(), 0x0101);
        cpu.set_irq(true);
        assert_eq!(cpu.step(&mut bus), 8);
        assert!(!cpu.is_idle());
        assert_eq!((cpu.p, cpu.t), (1, 0x03));
        cpu.set_irq(false);
        assert_eq!(run(&mut cpu, &mut bus), 3 * 16 + 2 * 16);
        assert_eq!(cpu.d, 0x5a);
    }
}

#[test]
fn instruction_clocks() {
    for op in 0..=255u8 {
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &[op, 0x00, 0x00]);
        let expected = if op >> 4 == 0xc { 24 } else { 16 };
        assert_eq!(cpu.step(&mut bus), expected, "{op:02x}");
    }
    // The CDP1806's: MAME's machine cycles after the two fetches.
    for op in 0..=255u8 {
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &[0x68, op, 0x00, 0x00]);
        let execute = match op >> 4 {
            0x2 | 0x6 | 0xa | 0xc => 3,
            0x7 if op == 0x76 => 4,
            0x8 => 8,
            0x9 => 6,
            0x7 | 0xb | 0xf => 2,
            _ => 1,
        };
        assert_eq!(cpu.step(&mut bus), (2 + execute) * 8, "68 {op:02x}");
        assert_eq!(cpu.cycles, 9 + u64::from(2 + execute) * 8);
    }
}

/// The RCA interrupt routine: D and T saved on the R2 stack, R7 counting the interrupts, R1
/// left at the entry by RET. `extra` runs before the count.
fn counting_routine(extra: &[u8]) -> Vec<u8> {
    let mut routine = vec![
        0x72, // LDXA: D back
        0x70, // RET
        0x22, // entry: DEC R2
        0x78, // SAV
        0x22, // DEC R2
        0x52, // STR R2: D saved
    ];
    routine.extend(extra);
    routine.extend([0x17, 0x30, 0x00]); // INC R7, BR to the exit
    routine
}

#[test]
fn periodic_interrupts_on_the_1802() {
    // As on the Mephisto I–III: an interrupt held every 0x10000 clocks.
    let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &[0x30, 0x00]);
    bus.load(0x0300, &counting_routine(&[]));
    cpu.x = 2;
    cpu.r[1] = 0x0302;
    cpu.r[2] = 0x0fff;
    let period = 0x10000;
    let mut next = period;
    while cpu.cycles < 10 * period + period / 2 {
        if cpu.cycles >= next {
            cpu.hold_irq();
            next += period;
        }
        cpu.step(&mut bus);
    }
    assert_eq!((cpu.r[7], cpu.r[2], cpu.r[1]), (10, 0x0fff, 0x0302));
    assert_eq!((cpu.p, cpu.x, cpu.ie), (3, 2, true));
}

#[test]
fn timer_interrupts_on_the_1806() {
    // As on the MM I: the timer's interrupt, its latch cleared by BCI in the routine.
    let program = [0xf8, 0x04, 0x68, 0x06, 0x68, 0x07, 0x30, 0x06];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    bus.load(0x0300, &counting_routine(&[0x68, 0x3e, 0x09]));
    cpu.x = 2;
    cpu.r[1] = 0x0302;
    cpu.r[2] = 0x0fff;
    for _ in 0..3 {
        cpu.step(&mut bus);
    }
    let start = cpu.cycles;
    while cpu.cycles - start < (10 * 4 * 32 + 64) * 8 {
        cpu.step(&mut bus);
    }
    assert_eq!((cpu.r[7], cpu.r[2], cpu.r[1]), (10, 0x0fff, 0x0302));
    assert_eq!((cpu.p, cpu.x, cpu.ie, cpu.cil), (3, 2, true, false));
}

#[test]
fn a_clone_is_a_snapshot() {
    let program = [0xf8, 0x04, 0x68, 0x06, 0x68, 0x07, 0x30, 0x06];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    bus.load(0x0300, &counting_routine(&[0x68, 0x3e, 0x09]));
    cpu.x = 2;
    cpu.r[1] = 0x0302;
    cpu.r[2] = 0x0fff;
    for _ in 0..100 {
        cpu.step(&mut bus);
    }
    let mut copy = cpu.clone();
    let mut copy_bus = TestBus::new();
    copy_bus.memory.clone_from(&bus.memory);
    for _ in 0..1000 {
        assert_eq!(cpu.step(&mut bus), copy.step(&mut copy_bus));
    }
    assert_eq!(cpu, copy);
    assert_eq!(bus.memory, copy_bus.memory);
}
