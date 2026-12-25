mod conformance;
mod peripherals;

use super::*;

/// What the tests read and set, and no machine does.
impl Cpu {
    /// The scratchpad pair H (r10, r11).
    fn h(&self) -> u16 {
        self.pair(H)
    }

    /// The scratchpad pair K (r12, r13).
    fn k(&self) -> u16 {
        self.pair(K)
    }

    /// The scratchpad pair Q (r14, r15).
    fn q(&self) -> u16 {
        self.pair(Q)
    }
}

/// The same of the timer.
impl Timer {
    /// The interrupt request line. A request latched while both sources are disabled waits for
    /// one to be enabled again (MAME would vector to 0 at once).
    fn requesting(&self) -> bool {
        self.request && (self.external_enabled || self.timer_enabled)
    }
}

/// 64 KB of RAM, input ports, a log of the outputs, a pending interrupt and a 3853 at ports
/// 0x0C to 0x0F.
struct TestBus {
    memory: Vec<u8>,
    inputs: [u8; 256],
    outputs: Vec<(u8, u8)>,
    pending: Option<u16>,
    timer: Timer,
    acknowledged: u32,
}

impl Bus for TestBus {
    fn read(&mut self, address: u16) -> u8 {
        self.memory[usize::from(address)]
    }

    fn write(&mut self, address: u16, value: u8) {
        self.memory[usize::from(address)] = value;
    }

    fn port_read(&mut self, port: u8) -> u8 {
        match port {
            0x0c..=0x0f => self.timer.read(port),
            _ => self.inputs[usize::from(port)],
        }
    }

    fn port_write(&mut self, port: u8, value: u8) {
        self.outputs.push((port, value));
        if let 0x0c..=0x0f = port {
            self.timer.write(port, value);
        }
    }

    fn interrupt(&mut self) -> Option<u16> {
        let vector = self.pending.take().or_else(|| self.timer.acknowledge());
        if vector.is_some() {
            self.acknowledged += 1;
        }
        vector
    }
}

/// A CPU at `at`, its program there.
fn load_at(at: u16, program: &[u8]) -> (Cpu, TestBus) {
    let mut memory = vec![0x2b; 0x10000]; // NOP everywhere
    let start = usize::from(at);
    memory[start..start + program.len()].copy_from_slice(program);
    let mut cpu = Cpu::new();
    cpu.pc0 = at;
    let bus = TestBus {
        memory,
        inputs: [0; 256],
        outputs: Vec::new(),
        pending: None,
        timer: Timer::new(Chip::F3853),
        acknowledged: 0,
    };
    (cpu, bus)
}

fn load(program: &[u8]) -> (Cpu, TestBus) {
    load_at(0, program)
}

/// Runs `n` instructions; their cycles.
fn run(cpu: &mut Cpu, bus: &mut TestBus, n: usize) -> u32 {
    (0..n).map(|_| cpu.step(bus)).sum()
}

/// The flags of a binary sum, computed independently of the core.
fn sum_flags(n: u8, m: u8, carry: bool) -> u8 {
    let wide = u16::from(n) + u16::from(m) + u16::from(carry);
    let result = wide as u8;
    let signed = i16::from(n as i8) + i16::from(m as i8) + i16::from(carry);
    let mut w = 0;
    if result < 0x80 {
        w |= SIGN;
    }
    if result == 0 {
        w |= ZERO;
    }
    if wide > 0xff {
        w |= CARRY;
    }
    if !(-128..=127).contains(&signed) {
        w |= OVERFLOW;
    }
    w
}

fn bcd(n: u32) -> u8 {
    (n / 10 * 16 + n % 10) as u8
}

// ---- The CPU ----

#[test]
fn power_on_and_reset() {
    let mut cpu = Cpu::new();
    assert_eq!(cpu, Cpu::default());
    assert_eq!((cpu.pc0, cpu.pc1, cpu.dc0, cpu.a, cpu.w), (0, 0, 0, 0, 0));
    cpu.pc0 = 0x1234;
    cpu.dc0 = 0x5678;
    cpu.a = 0x42;
    cpu.w = 0x1f;
    cpu.reset();
    assert_eq!(cpu.pc0, 0);
    assert_eq!(cpu.pc1, 0x1234);
    assert_eq!(cpu.w, 0x0f);
    assert_eq!((cpu.a, cpu.dc0), (0x42, 0x5678));
}

#[test]
fn accumulator_and_named_registers() {
    // LIS 9; LR KU,A; LIS 8; LR KL,A; LIS 7; LR QU,A; LIS 6; LR QL,A
    let (mut cpu, mut bus) = load(&[0x79, 0x04, 0x78, 0x05, 0x77, 0x06, 0x76, 0x07]);
    run(&mut cpu, &mut bus, 8);
    assert_eq!(cpu.k(), 0x0908);
    assert_eq!(cpu.q(), 0x0706);
    assert_eq!(&cpu.scratchpad[12..16], &[9, 8, 7, 6]);
    for (op, expected) in [(0x00, 9), (0x01, 8), (0x02, 7), (0x03, 6)] {
        cpu.pc0 = 0x100;
        bus.memory[0x100] = op;
        cpu.step(&mut bus);
        assert_eq!(cpu.a, expected, "opcode {op:02x}");
    }
    // LIS leaves the flags alone.
    cpu.w = 0x0f;
    cpu.pc0 = 0x100;
    bus.memory[0x100] = 0x7f;
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.w), (0x0f, 0x0f));
}

#[test]
fn scratchpad_direct() {
    for r in 0..12u8 {
        // LI 0x80+r; LR r,A; LIS 0; LR A,r
        let (mut cpu, mut bus) = load(&[0x20, 0x80 + r, 0x50 + r, 0x70, 0x40 + r]);
        cpu.w = OVERFLOW | CARRY;
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.scratchpad[usize::from(r)], 0x80 + r);
        assert_eq!(cpu.scratchpad.iter().filter(|&&b| b != 0).count(), 1);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.a, 0x80 + r);
        // Moves leave the flags alone.
        assert_eq!(cpu.w, OVERFLOW | CARRY);
    }
    // J and H are r9 to r11.
    let (mut cpu, _) = load(&[]);
    cpu.scratchpad[10] = 0xab;
    cpu.scratchpad[11] = 0xcd;
    assert_eq!(cpu.h(), 0xabcd);
}

#[test]
fn isar_addressing() {
    // LISU 2; LISL 7: ISAR = octal 27.
    let (mut cpu, mut bus) = load(&[0x62, 0x6f]);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.isar, 0o27);
    // LR I,A (5D) increments within the bank: 27 -> 20.
    cpu.a = 0x55;
    cpu.pc0 = 0x100;
    bus.memory[0x100..0x103].copy_from_slice(&[0x5d, 0x5e, 0x5c]);
    cpu.step(&mut bus);
    assert_eq!((cpu.scratchpad[0o27], cpu.isar), (0x55, 0o20));
    // LR D,A (5E) decrements within the bank: 20 -> 27.
    cpu.a = 0x66;
    cpu.step(&mut bus);
    assert_eq!((cpu.scratchpad[0o20], cpu.isar), (0x66, 0o27));
    // LR S,A (5C) leaves it.
    cpu.a = 0x77;
    cpu.step(&mut bus);
    assert_eq!((cpu.scratchpad[0o27], cpu.isar), (0x77, 0o27));
    // LR A,I / LR A,D / LR A,S read the same ways.
    bus.memory[0x103..0x106].copy_from_slice(&[0x4d, 0x4e, 0x4c]);
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.isar), (0x77, 0o20));
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.isar), (0x66, 0o27));
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.isar), (0x77, 0o27));
    // LISU keeps the lower bits, LISL the upper ones.
    bus.memory[0x106..0x108].copy_from_slice(&[0x65, 0x6a]);
    cpu.step(&mut bus);
    assert_eq!(cpu.isar, 0o57);
    cpu.step(&mut bus);
    assert_eq!(cpu.isar, 0o52);
    // LR A,IS; LR IS,A keeps 6 bits.
    bus.memory[0x108..0x10c].copy_from_slice(&[0x0a, 0x20, 0xff, 0x0b]);
    cpu.step(&mut bus);
    assert_eq!(cpu.a, 0o52);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.isar, 0x3f);
    // The ISAR reaches the registers above r15: bank 7.
    cpu.scratchpad[0x3f] = 0x12;
    bus.memory[0x10c] = 0x4c;
    cpu.step(&mut bus);
    assert_eq!(cpu.a, 0x12);
}

#[test]
fn isar_operations() {
    // AS I, XS D, NS S, DS I, ASD S at octal 30/31.
    let (mut cpu, mut bus) = load(&[0x63, 0x68, 0xcd, 0xee, 0xfc, 0x3d, 0xdc]);
    cpu.scratchpad[0o30] = 0x0f;
    cpu.scratchpad[0o31] = 0x3c;
    cpu.a = 0x01;
    run(&mut cpu, &mut bus, 3);
    assert_eq!((cpu.a, cpu.isar), (0x10, 0o31));
    cpu.step(&mut bus); // XS D: 0x10 ^ 0x3c
    assert_eq!((cpu.a, cpu.isar), (0x2c, 0o30));
    cpu.step(&mut bus); // NS S: 0x2c & 0x0f
    assert_eq!((cpu.a, cpu.isar), (0x0c, 0o30));
    cpu.step(&mut bus); // DS I
    assert_eq!((cpu.scratchpad[0o30], cpu.isar), (0x0e, 0o31));
    cpu.a = 0x66 + 0x15;
    cpu.step(&mut bus); // ASD S: 15 + 3C is not BCD, but the arithmetic is defined
    assert_eq!(cpu.isar, 0o31);
}

#[test]
fn br7_loop_sums_a_bank() {
    // LISU 2; LISL 0; LIS 0; loop: AS I; BR7 loop. Ends when the ISAR reaches octal 27.
    let (mut cpu, mut bus) = load(&[0x62, 0x68, 0x70, 0xcd, 0x8f, 0xfe]);
    for (i, r) in (0o20..0o30).enumerate() {
        cpu.scratchpad[r] = 1 << i;
    }
    let mut steps = 0;
    while cpu.pc0 != 6 {
        cpu.step(&mut bus);
        steps += 1;
        assert!(steps < 100);
    }
    assert_eq!(cpu.a, 0x7f); // r16 to r22, not r23
    assert_eq!(cpu.isar, 0o27);
}

#[test]
fn add_flags_every_pair() {
    // AS 0
    let (mut cpu, mut bus) = load(&[0xc0]);
    for n in 0..=255u8 {
        for m in 0..=255u8 {
            cpu.pc0 = 0;
            cpu.a = n;
            cpu.scratchpad[0] = m;
            cpu.w = ICB ^ CARRY; // the carry in is not used
            bus.memory[0] = 0xc0;
            cpu.step(&mut bus);
            assert_eq!(cpu.a, n.wrapping_add(m));
            assert_eq!(cpu.w, ICB | sum_flags(n, m, false), "{n:02x} + {m:02x}");
        }
    }
}

#[test]
fn add_flags_examples() {
    for (n, m, sum, w) in [
        (0x01, 0x01, 0x02, SIGN),
        (0x7f, 0x01, 0x80, OVERFLOW),
        (0xff, 0x01, 0x00, CARRY | ZERO | SIGN),
        (0x80, 0x80, 0x00, CARRY | OVERFLOW | ZERO | SIGN),
        (0xff, 0xff, 0xfe, CARRY),
        (0x40, 0x40, 0x80, OVERFLOW),
        (0x00, 0x00, 0x00, ZERO | SIGN),
    ] {
        // AI m
        let (mut cpu, mut bus) = load(&[0x24, m]);
        cpu.a = n;
        assert_eq!(cpu.step(&mut bus), 10);
        assert_eq!((cpu.a, cpu.w), (sum, w), "{n:02x} + {m:02x}");
    }
    // AM
    let (mut cpu, mut bus) = load(&[0x88]);
    bus.memory[0x400] = 0x90;
    cpu.dc0 = 0x400;
    cpu.a = 0x90;
    assert_eq!(cpu.step(&mut bus), 10);
    assert_eq!(
        (cpu.a, cpu.w, cpu.dc0),
        (0x20, CARRY | OVERFLOW | SIGN, 0x401)
    );
}

#[test]
fn compare_every_pair() {
    // CI m: the flags of m - A; A unchanged.
    let (mut cpu, mut bus) = load(&[0x25, 0]);
    for a in 0..=255u8 {
        for m in 0..=255u8 {
            cpu.pc0 = 0;
            cpu.a = a;
            cpu.w = 0;
            bus.memory[1] = m;
            cpu.step(&mut bus);
            assert_eq!(cpu.a, a);
            let difference = m.wrapping_sub(a);
            let mut w = 0;
            if difference < 0x80 {
                w |= SIGN;
            }
            if difference == 0 {
                w |= ZERO;
            }
            if m >= a {
                w |= CARRY; // no borrow
            }
            if (m as i8).checked_sub(a as i8).is_none() {
                w |= OVERFLOW;
            }
            assert_eq!(cpu.w, w, "CI {m:02x} with A {a:02x}");
        }
    }
    // CM, and its pointer.
    let (mut cpu, mut bus) = load(&[0x8d, 0x8d]);
    bus.memory[0x300] = 5;
    bus.memory[0x301] = 3;
    cpu.dc0 = 0x300;
    cpu.a = 5;
    assert_eq!(cpu.step(&mut bus), 10);
    assert_eq!(cpu.w, CARRY | ZERO | SIGN);
    cpu.step(&mut bus);
    assert_eq!((cpu.w, cpu.a, cpu.dc0), (0, 5, 0x302)); // 3 - 5: negative, borrow
}

#[test]
fn increment_decrement_link() {
    // INC
    for (a, result, w) in [
        (0x00, 0x01, SIGN),
        (0x7f, 0x80, OVERFLOW),
        (0xff, 0x00, CARRY | ZERO | SIGN),
    ] {
        let (mut cpu, mut bus) = load(&[0x1f]);
        cpu.a = a;
        assert_eq!(cpu.step(&mut bus), 4);
        assert_eq!((cpu.a, cpu.w), (result, w));
    }
    // DS r: the carry is set unless the register was 0.
    for (r, result, w) in [
        (0x01, 0x00, CARRY | ZERO | SIGN),
        (0x00, 0xff, 0),
        (0x80, 0x7f, CARRY | OVERFLOW | SIGN),
        (0x02, 0x01, CARRY | SIGN),
    ] {
        let (mut cpu, mut bus) = load(&[0x35]);
        cpu.scratchpad[5] = r;
        assert_eq!(cpu.step(&mut bus), 6);
        assert_eq!((cpu.scratchpad[5], cpu.w), (result, w), "DS of {r:02x}");
    }
    // LNK adds the carry and sets every flag; without a carry it only tests A.
    let (mut cpu, mut bus) = load(&[0x19, 0x19]);
    cpu.a = 0xff;
    cpu.w = CARRY | OVERFLOW;
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.w), (0x00, CARRY | ZERO | SIGN));
    cpu.a = 0x7f;
    cpu.w = OVERFLOW;
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.w), (0x7f, SIGN));
    // A 16-bit add with LNK: 0x01ff + 0x0001.
    // LR A,1; AS 3; LR 1,A; LR A,0; LNK; AS 2; LR 0,A
    let (mut cpu, mut bus) = load(&[0x41, 0xc3, 0x51, 0x40, 0x19, 0xc2, 0x50]);
    cpu.scratchpad[..4].copy_from_slice(&[0x01, 0xff, 0x00, 0x01]);
    run(&mut cpu, &mut bus, 7);
    assert_eq!(&cpu.scratchpad[..2], &[0x02, 0x00]);
}

#[test]
fn logic_and_shifts() {
    let cases: &[(&[u8], u8, u8, u8)] = &[
        (&[0x21, 0x0f], 0x3c, 0x0c, SIGN),        // NI
        (&[0x21, 0x00], 0xff, 0x00, ZERO | SIGN), // NI
        (&[0x22, 0x80], 0x01, 0x81, 0),           // OI
        (&[0x23, 0xff], 0xff, 0x00, ZERO | SIGN), // XI
        (&[0x18], 0x0f, 0xf0, 0),                 // COM
        (&[0x18], 0xff, 0x00, ZERO | SIGN),       // COM
        (&[0x12], 0x81, 0x40, SIGN),              // SR 1: no carry out
        (&[0x12], 0x01, 0x00, ZERO | SIGN),       // SR 1
        (&[0x13], 0x81, 0x02, SIGN),              // SL 1: no carry out
        (&[0x13], 0x40, 0x80, 0),                 // SL 1: no overflow
        (&[0x13], 0x80, 0x00, ZERO | SIGN),       // SL 1
        (&[0x14], 0xf5, 0x0f, SIGN),              // SR 4
        (&[0x15], 0x1f, 0xf0, 0),                 // SL 4
        (&[0x15], 0xf0, 0x00, ZERO | SIGN),       // SL 4
    ];
    for &(program, a, result, w) in cases {
        let (mut cpu, mut bus) = load(program);
        cpu.a = a;
        cpu.w = ICB | OVERFLOW | CARRY;
        cpu.step(&mut bus);
        assert_eq!(
            (cpu.a, cpu.w),
            (result, ICB | w),
            "{program:02x?} on {a:02x}"
        );
    }
    // NS, XS
    let (mut cpu, mut bus) = load(&[0xf3, 0xe4]);
    cpu.scratchpad[3] = 0xf0;
    cpu.scratchpad[4] = 0xa0;
    cpu.a = 0xaa;
    cpu.w = CARRY;
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.w), (0xa0, 0));
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.w), (0x00, ZERO | SIGN));
    // NM, OM, XM through DC0.
    let (mut cpu, mut bus) = load(&[0x8a, 0x8b, 0x8c]);
    bus.memory[0x500..0x503].copy_from_slice(&[0x3c, 0x81, 0xff]);
    cpu.dc0 = 0x500;
    cpu.a = 0x0f;
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.w), (0x0c, SIGN));
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.w), (0x8d, 0));
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.w, cpu.dc0), (0x72, SIGN, 0x503));
}

#[test]
fn decimal_add_every_pair() {
    // ASD 0 and AMD, with the augend's 0x66 added beforehand.
    let (mut cpu, mut bus) = load(&[0xd0, 0x89]);
    for a in 0..100 {
        for b in 0..100 {
            let expected = (bcd((a + b) % 100), a + b >= 100);
            cpu.pc0 = 0;
            cpu.a = bcd(a).wrapping_add(0x66);
            cpu.scratchpad[0] = bcd(b);
            assert_eq!(cpu.step(&mut bus), 8);
            assert_eq!((cpu.a, cpu.w & CARRY != 0), expected, "ASD {a} + {b}");
            cpu.pc0 = 1;
            cpu.a = bcd(a).wrapping_add(0x66);
            cpu.dc0 = 0x200;
            bus.memory[0x200] = bcd(b);
            assert_eq!(cpu.step(&mut bus), 10);
            assert_eq!((cpu.a, cpu.w & CARRY != 0), expected, "AMD {a} + {b}");
            assert_eq!(cpu.dc0, 0x201);
        }
    }
}

#[test]
fn decimal_add_flags_are_the_binary_sums() {
    // 00 + 00: 0x66 + 0x00 = 0x66, adjusted to 0x00; the flags are those of 0x66.
    let (mut cpu, mut bus) = load(&[0xd1]);
    cpu.a = 0x66;
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.w), (0x00, SIGN));
    // 34 + 66: 0x9A + 0x66 = 0x100: carry, zero.
    let (mut cpu, mut bus) = load(&[0xd1]);
    cpu.a = 0x9a;
    cpu.scratchpad[1] = 0x66;
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.w), (0x00, CARRY | ZERO | SIGN));
    // 19 + 28: 0x7F + 0x28 = 0xA7, overflow, negative; adjusted to 0x47.
    let (mut cpu, mut bus) = load(&[0xd1]);
    cpu.a = 0x7f;
    cpu.scratchpad[1] = 0x28;
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.w), (0x47, OVERFLOW));
    // A 4-digit BCD counter in r0:r1, incremented 1234 times.
    // LIS 1; AI 0x66; ASD 1; LR 1,A; LI 0x66; LNK; ASD 0; LR 0,A
    let program = [0x71, 0x24, 0x66, 0xd1, 0x51, 0x20, 0x66, 0x19, 0xd0, 0x50];
    let (mut cpu, mut bus) = load(&program);
    for _ in 0..1234 {
        cpu.pc0 = 0;
        run(&mut cpu, &mut bus, 8);
    }
    assert_eq!(&cpu.scratchpad[..2], &[0x12, 0x34]);
}

#[test]
fn data_counters() {
    // DCI 0x1234; LM; ST; XDC; DCI 0x2000; LR Q,DC; XDC; LR H,DC
    let program = [
        0x2a, 0x12, 0x34, 0x16, 0x17, 0x2c, 0x2a, 0x20, 0x00, 0x0e, 0x2c, 0x11,
    ];
    let (mut cpu, mut bus) = load(&program);
    bus.memory[0x1234] = 0x99;
    cpu.w = 0x0a;
    assert_eq!(cpu.step(&mut bus), 24);
    assert_eq!(cpu.dc0, 0x1234);
    assert_eq!(cpu.step(&mut bus), 10);
    assert_eq!((cpu.a, cpu.dc0), (0x99, 0x1235));
    assert_eq!(cpu.step(&mut bus), 10);
    assert_eq!((bus.memory[0x1235], cpu.dc0), (0x99, 0x1236));
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!((cpu.dc0, cpu.dc1), (0, 0x1236));
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.q(), 0x2000);
    cpu.step(&mut bus);
    assert_eq!((cpu.dc0, cpu.dc1), (0x1236, 0x2000));
    cpu.step(&mut bus);
    assert_eq!(cpu.h(), 0x1236);
    assert_eq!(cpu.w, 0x0a); // none of these touch the flags
    // LR DC,Q and LR DC,H.
    let (mut cpu, mut bus) = load(&[0x0f, 0x10]);
    cpu.scratchpad[10..16].copy_from_slice(&[0xab, 0xcd, 0, 0, 0x12, 0x34]);
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!(cpu.dc0, 0x1234);
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!(cpu.dc0, 0xabcd);
    // ADC adds A, signed; the pointer wraps.
    let (mut cpu, mut bus) = load(&[0x8e, 0x8e, 0x8e]);
    cpu.dc0 = 0x1000;
    cpu.a = 0x7f;
    cpu.step(&mut bus);
    assert_eq!(cpu.dc0, 0x107f);
    cpu.a = 0x80;
    cpu.step(&mut bus);
    assert_eq!(cpu.dc0, 0x0fff);
    cpu.dc0 = 0xffff;
    cpu.a = 0x01;
    cpu.step(&mut bus);
    assert_eq!(cpu.dc0, 0x0000);
    // LM wraps at the top of memory.
    let (mut cpu, mut bus) = load(&[0x16]);
    cpu.dc0 = 0xffff;
    bus.memory[0xffff] = 0x5a;
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.dc0), (0x5a, 0));
}

#[test]
fn block_copy_with_both_counters() {
    // DCI 0x0200; XDC; DCI 0x0300; XDC; LI 16; LR 1,A;
    // loop: LM; XDC; ST; XDC; DS 1; BNZ loop
    let program = [
        0x2a, 0x02, 0x00, 0x2c, 0x2a, 0x03, 0x00, 0x2c, 0x20, 0x10, 0x51, 0x16, 0x2c, 0x17, 0x2c,
        0x31, 0x94, 0xfa,
    ];
    let (mut cpu, mut bus) = load(&program);
    for i in 0..32 {
        bus.memory[0x200 + i] = i as u8 + 1;
    }
    while cpu.pc0 != program.len() as u16 {
        cpu.step(&mut bus);
    }
    assert_eq!(bus.memory[0x300..0x310], bus.memory[0x200..0x210]);
    assert_eq!(bus.memory[0x310], 0x2b);
    assert_eq!((cpu.dc0, cpu.dc1), (0x210, 0x310));
}

#[test]
fn calls_and_returns() {
    // 0000: PI 0x0123
    let (mut cpu, mut bus) = load(&[0x28, 0x01, 0x23]);
    cpu.w = 0x0f;
    assert_eq!(cpu.step(&mut bus), 26);
    assert_eq!(
        (cpu.pc0, cpu.pc1, cpu.a, cpu.w),
        (0x0123, 0x0003, 0x01, 0x0f)
    );
    // 0123: POP
    bus.memory[0x123] = 0x1c;
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.pc0, 3);
    // JMP keeps the high byte in A, and leaves PC1.
    let (mut cpu, mut bus) = load(&[0x29, 0xbe, 0xef]);
    cpu.pc1 = 0x4444;
    assert_eq!(cpu.step(&mut bus), 22);
    assert_eq!((cpu.pc0, cpu.pc1, cpu.a), (0xbeef, 0x4444, 0xbe));
    // LR K,P; LR P,K; PK; LR P0,Q.
    let (mut cpu, mut bus) = load(&[0x08, 0x09, 0x0c]);
    cpu.pc1 = 0x5678;
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!(cpu.k(), 0x5678);
    cpu.scratchpad[12] = 0x0a;
    cpu.scratchpad[13] = 0xbc;
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!(cpu.pc1, 0x0abc);
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!((cpu.pc0, cpu.pc1), (0x0abc, 0x0003));
    let (mut cpu, mut bus) = load(&[0x0d]);
    cpu.scratchpad[14] = 0x76;
    cpu.scratchpad[15] = 0x54;
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!(cpu.pc0, 0x7654);
}

#[test]
fn nested_calls() {
    // 0000: PI 0x0100; 0003: LIS 1 (back home)
    // 0100: LR K,P; PI 0x0200; LR P,K; POP
    // 0200: LI 0x42; POP
    let (mut cpu, mut bus) = load(&[0x28, 0x01, 0x00, 0x71]);
    bus.memory[0x100..0x106].copy_from_slice(&[0x08, 0x28, 0x02, 0x00, 0x09, 0x1c]);
    bus.memory[0x200..0x203].copy_from_slice(&[0x20, 0x42, 0x1c]);
    let mut trace = Vec::new();
    for _ in 0..8 {
        trace.push(cpu.pc0);
        cpu.step(&mut bus);
    }
    assert_eq!(
        trace,
        [
            0x0000, 0x0100, 0x0101, 0x0200, 0x0202, 0x0104, 0x0105, 0x0003
        ]
    );
    assert_eq!((cpu.a, cpu.pc0), (1, 4));
}

#[test]
fn status_through_j() {
    // LR J,W; LR W,J
    let (mut cpu, mut bus) = load(&[0x1e, 0x1d]);
    cpu.w = ICB | CARRY | SIGN;
    cpu.step(&mut bus);
    assert_eq!(cpu.scratchpad[9], ICB | CARRY | SIGN);
    cpu.w = 0;
    cpu.scratchpad[9] = 0xff;
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.w, 0x1f);
}

#[test]
fn every_branch_condition() {
    for w in 0..16u8 {
        for op in (0x80..=0x87).chain(0x90..=0x9f) {
            for (displacement, target) in [(0x10u8, 0x0211u16), (0xf0, 0x01f1), (0x00, 0x201)] {
                let (mut cpu, mut bus) = load_at(0x200, &[op, displacement]);
                cpu.w = w;
                let taken = if op < 0x90 {
                    w & op & 7 != 0
                } else {
                    w & op & 15 == 0
                };
                let cycles = cpu.step(&mut bus);
                if taken {
                    assert_eq!((cpu.pc0, cycles), (target, 14), "{op:02x} with W {w:x}");
                } else {
                    assert_eq!((cpu.pc0, cycles), (0x202, 12), "{op:02x} with W {w:x}");
                }
                assert_eq!(cpu.w, w);
            }
        }
    }
    // BT 0 never branches, BR (BF 0) always does.
    let (mut cpu, mut bus) = load(&[0x80, 0x10, 0x90, 0x10]);
    cpu.w = 0x0f;
    cpu.step(&mut bus);
    assert_eq!(cpu.pc0, 2);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc0, 0x13);
    // BR7 on each ISAR.
    for isar in 0..64 {
        let (mut cpu, mut bus) = load_at(0x200, &[0x8f, 0x20]);
        cpu.isar = isar;
        let cycles = cpu.step(&mut bus);
        if isar & 7 == 7 {
            assert_eq!((cpu.pc0, cycles), (0x202, 8));
        } else {
            assert_eq!((cpu.pc0, cycles), (0x221, 10));
        }
    }
    // A backward branch wraps around address 0.
    let (mut cpu, mut bus) = load(&[0x90, 0xfe]);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc0, 0xffff);
}

#[test]
fn counted_loop() {
    // LIS 5; LR 0,A; loop: DS 0; BNZ loop
    let (mut cpu, mut bus) = load(&[0x75, 0x50, 0x30, 0x94, 0xfe]);
    let mut cycles = 0;
    while cpu.pc0 != 5 {
        cycles += cpu.step(&mut bus);
    }
    assert_eq!(cpu.scratchpad[0], 0);
    assert_eq!(cycles, 4 + 4 + 5 * 6 + 4 * 14 + 12);
    assert_eq!(cpu.cycles, u64::from(cycles));
}

#[test]
fn io_ports() {
    // IN 0x40; OUT 0x41; INS 0; INS 1; INS 5; OUTS 0; OUTS 1; OUTS 7
    let program = [0x26, 0x40, 0x27, 0x41, 0xa0, 0xa1, 0xa5, 0xb0, 0xb1, 0xb7];
    let (mut cpu, mut bus) = load(&program);
    bus.inputs[0x40] = 0x80;
    bus.inputs[0] = 0x00;
    bus.inputs[1] = 0x11;
    bus.inputs[5] = 0x55;
    cpu.w = OVERFLOW | CARRY;
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!((cpu.a, cpu.w), (0x80, 0));
    cpu.w = CARRY;
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!(bus.outputs, [(0x41, 0x80)]);
    assert_eq!(cpu.w, CARRY); // OUT leaves the flags
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!((cpu.a, cpu.w), (0x00, ZERO | SIGN));
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!((cpu.a, cpu.w), (0x11, SIGN));
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!(cpu.a, 0x55);
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!(bus.outputs, [(0x41, 0x80), (0, 0x55), (1, 0x55), (7, 0x55)]);
    // Every short-form port reaches the bus (0x0C to 0x0F are the test bus's timer).
    for port in (0..2).chain(4..12) {
        let (mut cpu, mut bus) = load(&[0xa0 + port, 0xb0 + port]);
        bus.inputs[usize::from(port)] = 0x30 + port;
        run(&mut cpu, &mut bus, 2);
        assert_eq!(bus.outputs, [(port, 0x30 + port)]);
    }
}

#[test]
fn interrupt_taken_after_the_instruction() {
    // EI; NOP; NOP
    let (mut cpu, mut bus) = load(&[0x1b, 0x2b, 0x2b]);
    bus.pending = Some(0x0abc);
    // EI is privileged: the NOP after it runs first.
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!((cpu.pc0, cpu.w), (1, ICB));
    assert_eq!(bus.pending, Some(0x0abc));
    // After the NOP: PC1 = the next instruction, PC0 = the vector, ICB clear.
    assert_eq!(cpu.step(&mut bus), 4 + 24);
    assert_eq!((cpu.pc0, cpu.pc1, cpu.w), (0x0abc, 2, 0));
    assert_eq!(bus.pending, None);
    assert_eq!(cpu.cycles, 8 + 28);
}

#[test]
fn interrupt_needs_the_icb() {
    // DI; NOP
    let (mut cpu, mut bus) = load(&[0x1a, 0x2b, 0x2b]);
    cpu.w = ICB;
    bus.pending = Some(0x0abc);
    assert_eq!(cpu.step(&mut bus), 8);
    run(&mut cpu, &mut bus, 2);
    assert_eq!((cpu.pc0, bus.pending), (3, Some(0x0abc)));
    // Other flags do not matter.
    cpu.w = ICB | CARRY;
    cpu.step(&mut bus);
    assert_eq!((cpu.pc0, cpu.pc1, cpu.w), (0x0abc, 4, CARRY));
}

#[test]
fn privileged_instructions_defer_interrupts() {
    let privileged: &[&[u8]] = &[
        &[0x0c],             // PK
        &[0x1b],             // EI
        &[0x1c],             // POP
        &[0x1d],             // LR W,J (with J = ICB)
        &[0x27, 0x41],       // OUT
        &[0x28, 0x02, 0x00], // PI
        &[0x29, 0x02, 0x00], // JMP
        &[0xb4],             // OUTS 4
        &[0xb7],             // OUTS 7
        &[0xb8],             // OUTS 8
        &[0xbb],             // OUTS 11
        &[0xbf],             // OUTS 15
    ];
    for &program in privileged {
        let (mut cpu, mut bus) = load_at(0x100, program);
        cpu.w = ICB;
        cpu.scratchpad[J] = ICB;
        cpu.scratchpad[K..K + 2].copy_from_slice(&[0x02, 0x00]);
        cpu.pc1 = 0x200;
        bus.pending = Some(0x0abc);
        cpu.step(&mut bus);
        assert_eq!(bus.pending, Some(0x0abc), "{program:02x?}");
        assert_ne!(cpu.pc0, 0x0abc);
        // The next instruction runs, then the interrupt comes.
        let next = cpu.pc0;
        cpu.step(&mut bus);
        assert_eq!((cpu.pc0, cpu.pc1), (0x0abc, next + 1), "{program:02x?}");
    }
    let ordinary: &[&[u8]] = &[
        &[0x2b],             // NOP
        &[0xb0],             // OUTS 0
        &[0xb1],             // OUTS 1
        &[0x26, 0x40],       // IN
        &[0xa4],             // INS 4
        &[0x2c],             // XDC
        &[0x09],             // LR P,K
        &[0x2a, 0x12, 0x34], // DCI
        &[0x1e],             // LR J,W
        &[0x90, 0x10],       // BR
        &[0x16],             // LM
        &[0x30],             // DS 0
    ];
    for &program in ordinary {
        let (mut cpu, mut bus) = load_at(0x100, program);
        cpu.w = ICB;
        bus.pending = Some(0x0abc);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc0, 0x0abc, "{program:02x?}");
    }
}

#[test]
fn interrupt_cycles_follow_the_instruction() {
    // DS takes a long cycle; with an interrupt, 24 more.
    let (mut cpu, mut bus) = load(&[0x30]);
    cpu.w = ICB;
    bus.pending = Some(0x0800);
    assert_eq!(cpu.step(&mut bus), 6 + 24);
    // A taken branch.
    let (mut cpu, mut bus) = load(&[0x90, 0x10]);
    cpu.w = ICB;
    bus.pending = Some(0x0800);
    assert_eq!(cpu.step(&mut bus), 14 + 24);
    assert_eq!(cpu.pc1, 0x11);
}

#[test]
fn interrupt_routine_returns() {
    // 0000: EI; 0001: LIS 1; 0002: LIS 2; 0003: LIS 3
    // 0800: LR J,W; LR 0,A (saves); LIS 0xf; LR W,J; EI; POP
    let (mut cpu, mut bus) = load(&[0x1b, 0x71, 0x72, 0x73]);
    bus.memory[0x800..0x806].copy_from_slice(&[0x1e, 0x50, 0x7f, 0x1d, 0x1b, 0x1c]);
    cpu.step(&mut bus);
    bus.pending = Some(0x0800);
    cpu.step(&mut bus); // LIS 1, then the interrupt
    assert_eq!((cpu.pc0, cpu.pc1, cpu.a), (0x800, 2, 1));
    run(&mut cpu, &mut bus, 5); // through EI
    assert_eq!((cpu.scratchpad[0], cpu.w & ICB), (1, ICB));
    // A request now waits for POP and for the instruction after it.
    bus.pending = Some(0x0800);
    cpu.step(&mut bus);
    assert_eq!((cpu.pc0, bus.pending), (2, Some(0x0800)));
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.pc0, cpu.pc1), (2, 0x800, 3));
    assert_eq!(bus.acknowledged, 2);
}

#[test]
fn cycle_counts() {
    let cases: &[(&[u8], u32)] = &[
        (&[0x00], 4),        // LR A,KU
        (&[0x08], 16),       // LR K,P
        (&[0x0a], 4),        // LR A,IS
        (&[0x0c], 16),       // PK
        (&[0x0e], 16),       // LR Q,DC
        (&[0x11], 16),       // LR H,DC
        (&[0x12], 4),        // SR 1
        (&[0x16], 10),       // LM
        (&[0x17], 10),       // ST
        (&[0x18], 4),        // COM
        (&[0x19], 4),        // LNK
        (&[0x1a], 8),        // DI
        (&[0x1b], 8),        // EI
        (&[0x1c], 8),        // POP
        (&[0x1d], 8),        // LR W,J
        (&[0x1e], 4),        // LR J,W
        (&[0x1f], 4),        // INC
        (&[0x20, 0], 10),    // LI
        (&[0x25, 0], 10),    // CI
        (&[0x26, 0], 16),    // IN
        (&[0x27, 0], 16),    // OUT
        (&[0x28, 0, 0], 26), // PI
        (&[0x29, 0, 0], 22), // JMP
        (&[0x2a, 0, 0], 24), // DCI
        (&[0x2b], 4),        // NOP
        (&[0x2c], 8),        // XDC
        (&[0x3c], 6),        // DS S
        (&[0x4d], 4),        // LR A,I
        (&[0x5e], 4),        // LR D,A
        (&[0x63], 4),        // LISU
        (&[0x6b], 4),        // LISL
        (&[0x7a], 4),        // LIS
        (&[0x88], 10),       // AM
        (&[0x89], 10),       // AMD
        (&[0x8e], 10),       // ADC
        (&[0xa1], 8),        // INS 1
        (&[0xac], 16),       // INS 12
        (&[0xb1], 8),        // OUTS 1
        (&[0xbc], 16),       // OUTS 12
        (&[0xc5], 4),        // AS
        (&[0xd5], 8),        // ASD
        (&[0xe5], 4),        // XS
        (&[0xf5], 4),        // NS
        (&[0x81, 0], 12),    // BP, not taken (W clear)
    ];
    for &(program, cycles) in cases {
        let (mut cpu, mut bus) = load(program);
        assert_eq!(cpu.step(&mut bus), cycles, "{program:02x?}");
        assert_eq!(cpu.cycles, u64::from(cycles));
    }
}

#[test]
fn undefined_opcodes() {
    for op in [
        0x2d, 0x2e, 0x2f, 0x3f, 0x4f, 0x5f, 0xa2, 0xa3, 0xb2, 0xb3, 0xcf, 0xdf, 0xef, 0xff,
    ] {
        let (mut cpu, mut bus) = load_at(0x40, &[op]);
        let before = cpu.clone();
        let cycles = cpu.step(&mut bus);
        assert_eq!(cycles, if op == 0x3f { 6 } else { 4 });
        assert_eq!(cpu.illegal, Some(0x40));
        assert_eq!(cpu.pc0, 0x41);
        assert_eq!(
            (cpu.a, cpu.w, cpu.scratchpad),
            (before.a, before.w, before.scratchpad)
        );
        assert!(bus.outputs.is_empty());
    }
}
