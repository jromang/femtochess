//! The instructions, against references written from the documented formulas.

use super::*;

fn nz(r: u8) -> u8 {
    (if r & 0x80 != 0 { N } else { 0 }) | (if r == 0 { Z } else { 0 })
}

fn nz16_reference(r: u16) -> u8 {
    (if r & 0x8000 != 0 { N } else { 0 }) | (if r == 0 { Z } else { 0 })
}

/// An 8-bit addition: its result and H, N, Z, V, C.
fn add_reference(a: u8, m: u8, carry: u8) -> (u8, u8) {
    let sum = u16::from(a) + u16::from(m) + u16::from(carry);
    let signed = i16::from(a as i8) + i16::from(m as i8) + i16::from(carry);
    let r = sum as u8;
    let mut flags = nz(r);
    if (a & 0x0f) + (m & 0x0f) + carry > 0x0f {
        flags |= H;
    }
    if !(-128..=127).contains(&signed) {
        flags |= V;
    }
    if sum > 0xff {
        flags |= C;
    }
    (r, flags)
}

/// An 8-bit subtraction: its result and N, Z, V, C.
fn sub_reference(a: u8, m: u8, borrow: u8) -> (u8, u8) {
    let signed = i16::from(a as i8) - i16::from(m as i8) - i16::from(borrow);
    let r = a.wrapping_sub(m).wrapping_sub(borrow);
    let mut flags = nz(r);
    if !(-128..=127).contains(&signed) {
        flags |= V;
    }
    if u16::from(a) < u16::from(m) + u16::from(borrow) {
        flags |= C;
    }
    (r, flags)
}

/// The accumulator and memory operations by their low nibble (NEG, COM, LSR, ROR, ASR, ASL,
/// ROL, DEC, INC, TST, CLR): the result and the condition codes from `cc`.
fn unary_reference(low: u8, m: u8, cc: u8) -> (u8, u8) {
    let c = cc & C;
    let kept = cc & (0xc0 | H | I);
    let shifted = |r: u8, carry: u8| {
        let n = r >> 7;
        kept | nz(r) | carry | if n == carry { 0 } else { V }
    };
    match low {
        0x0 => {
            let r = 0u8.wrapping_sub(m);
            let v = if m == 0x80 { V } else { 0 };
            (r, kept | nz(r) | v | if m != 0 { C } else { 0 })
        }
        0x3 => (!m, kept | nz(!m) | C),
        0x4 => (m >> 1, shifted(m >> 1, m & 1)),
        0x6 => {
            let r = (m >> 1) | (c << 7);
            (r, shifted(r, m & 1))
        }
        0x7 => {
            let r = ((m as i8) >> 1) as u8;
            (r, shifted(r, m & 1))
        }
        0x8 => (m << 1, shifted(m << 1, m >> 7)),
        0x9 => {
            let r = (m << 1) | c;
            (r, shifted(r, m >> 7))
        }
        0xa => {
            let r = m.wrapping_sub(1);
            (r, kept | c | nz(r) | if m == 0x80 { V } else { 0 })
        }
        0xc => {
            let r = m.wrapping_add(1);
            (r, kept | c | nz(r) | if m == 0x7f { V } else { 0 })
        }
        0xd => (m, kept | nz(m)),
        _ => (0, kept | Z),
    }
}

/// An operation of a register or memory byte with an operand.
type Combine = fn(u8, u8) -> u8;

// ---- Arithmetic and logic ----

#[derive(Clone, Copy, PartialEq)]
enum Alu {
    Add,
    Adc,
    Sub,
    Sbc,
    Cmp,
}

#[test]
fn eight_bit_arithmetic_matches_a_reference_for_all_operands() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    let ops = [
        (0x8b, false, Alu::Add),
        (0x89, false, Alu::Adc),
        (0x80, false, Alu::Sub),
        (0x82, false, Alu::Sbc),
        (0x81, false, Alu::Cmp),
        (0xcb, true, Alu::Add),
        (0xc9, true, Alu::Adc),
        (0xc0, true, Alu::Sub),
        (0xc2, true, Alu::Sbc),
        (0xc1, true, Alu::Cmp),
    ];
    let other = 0x5a;
    for (op, on_b, alu) in ops {
        for r in 0..=255u8 {
            for m in 0..=255u8 {
                for carry in 0..=1u8 {
                    if on_b {
                        (cpu.a, cpu.b) = (other, r);
                    } else {
                        (cpu.a, cpu.b) = (r, other);
                    }
                    // H is set before: subtractions keep it.
                    cpu.cc = 0xc0 | I | H | carry;
                    assert_eq!(one(&mut cpu, &mut bus, &[op, m]), 2);
                    let (result, flags) = match alu {
                        Alu::Add => add_reference(r, m, 0),
                        Alu::Adc => add_reference(r, m, carry),
                        Alu::Sub | Alu::Cmp => sub_reference(r, m, 0),
                        Alu::Sbc => sub_reference(r, m, carry),
                    };
                    let result = if alu == Alu::Cmp { r } else { result };
                    let kept = match alu {
                        Alu::Add | Alu::Adc => 0xc0 | I,
                        _ => 0xc0 | I | H,
                    };
                    let (acc, unchanged) = if on_b { (cpu.b, cpu.a) } else { (cpu.a, cpu.b) };
                    assert_eq!(
                        (acc, unchanged, cpu.cc),
                        (result, other, kept | flags),
                        "{op:02x} {r:02x} {m:02x} carry {carry}"
                    );
                }
            }
        }
    }
}

#[test]
fn aba_sba_cba_work_on_the_accumulators() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    for a in 0..=255u8 {
        for b in (0..=255u8).step_by(3) {
            (cpu.a, cpu.b, cpu.cc) = (a, b, 0xc0 | I | C);
            assert_eq!(one(&mut cpu, &mut bus, &[0x1b]), 1);
            let (r, flags) = add_reference(a, b, 0);
            assert_eq!(
                (cpu.a, cpu.cc),
                (r, 0xc0 | I | flags),
                "ABA {a:02x} {b:02x}"
            );
            (cpu.a, cpu.b, cpu.cc) = (a, b, 0xc0 | I | H | C);
            one(&mut cpu, &mut bus, &[0x10]);
            let (r, flags) = sub_reference(a, b, 0);
            assert_eq!(
                (cpu.a, cpu.cc),
                (r, 0xc0 | I | H | flags),
                "SBA {a:02x} {b:02x}"
            );
            (cpu.a, cpu.b, cpu.cc) = (a, b, 0xc0 | I);
            one(&mut cpu, &mut bus, &[0x11]);
            assert_eq!(
                (cpu.a, cpu.cc),
                (a, 0xc0 | I | flags),
                "CBA {a:02x} {b:02x}"
            );
        }
    }
}

#[test]
fn logical_operations_set_n_and_z_clear_v_and_keep_c() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    let ops: [(u8, Combine, bool); 5] = [
        (0x84, |r, m| r & m, true),
        (0x8a, |r, m| r | m, true),
        (0x88, |r, m| r ^ m, true),
        (0x85, |r, m| r & m, false),
        (0x86, |_, m| m, true),
    ];
    for (op, f, stores) in ops {
        for (offset, on_b) in [(0x00, false), (0x40, true)] {
            for r in 0..=255u8 {
                for m in 0..=255u8 {
                    (cpu.a, cpu.b) = if on_b { (0x5a, r) } else { (r, 0x5a) };
                    cpu.cc = 0xc0 | I | H | V | C;
                    assert_eq!(one(&mut cpu, &mut bus, &[op + offset, m]), 2);
                    let result = f(r, m);
                    let acc = if on_b { cpu.b } else { cpu.a };
                    let expected = if stores { result } else { r };
                    assert_eq!((acc, cpu.cc), (expected, 0xc0 | I | H | C | nz(result)));
                }
            }
        }
    }
}

#[test]
fn daa_adjusts_bcd_sums() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    let bcd = |n: u32| ((n / 10) << 4 | (n % 10)) as u8;
    for a in 0..100u32 {
        for b in 0..100u32 {
            for carry in 0..=1u32 {
                cpu.a = bcd(a);
                cpu.cc = 0xc0 | I | V | carry as u8;
                bus.load(START, &[0x89, bcd(b), 0x19]);
                cpu.pc = START;
                cpu.step(&mut bus);
                assert_eq!(cpu.step(&mut bus), 2);
                let sum = a + b + carry;
                let expected = bcd(sum % 100);
                let c = if sum >= 100 { C } else { 0 };
                let kept = cpu.cc & H;
                assert_eq!(
                    (cpu.a, cpu.cc),
                    (expected, 0xc0 | I | kept | nz(expected) | c),
                    "{a} + {b} + {carry}"
                );
            }
        }
    }
}

#[test]
fn daa_keeps_a_carry_and_clears_v() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    // 0x05 with C: 0x65, C stays.
    (cpu.a, cpu.cc) = (0x05, 0xc0 | V | C);
    one(&mut cpu, &mut bus, &[0x19]);
    assert_eq!((cpu.a, cpu.cc), (0x65, 0xc0 | C));
    // 0x9a: both nibbles corrected, 0x00 with C.
    (cpu.a, cpu.cc) = (0x9a, 0xc0);
    one(&mut cpu, &mut bus, &[0x19]);
    assert_eq!((cpu.a, cpu.cc), (0x00, 0xc0 | Z | C));
}

#[test]
fn one_operand_operations_match_a_reference_in_every_mode() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    let lows = [0x0, 0x3, 0x4, 0x6, 0x7, 0x8, 0x9, 0xa, 0xc, 0xd, 0xf];
    for low in lows {
        for m in 0..=255u8 {
            for before in [
                0xc0 | I,
                0xc0 | I | C,
                0xc0 | I | H | V,
                0xc0 | V | C | N | Z,
            ] {
                let (result, cc) = unary_reference(low, m, before);
                // A and B.
                (cpu.a, cpu.b, cpu.cc) = (m, 0x77, before);
                assert_eq!(one(&mut cpu, &mut bus, &[0x40 | low]), 1);
                assert_eq!(
                    (cpu.a, cpu.b, cpu.cc),
                    (result, 0x77, cc),
                    "{low:x}A {m:02x}"
                );
                (cpu.a, cpu.b, cpu.cc) = (0x77, m, before);
                assert_eq!(one(&mut cpu, &mut bus, &[0x50 | low]), 1);
                assert_eq!(
                    (cpu.a, cpu.b, cpu.cc),
                    (0x77, result, cc),
                    "{low:x}B {m:02x}"
                );
                // Indexed and extended.
                let memory_cycles = match low {
                    0xd => 4,
                    0xf => 5,
                    _ => 6,
                };
                let stored = if low == 0xd { m } else { result };
                bus.mem[0x2005] = m;
                (cpu.x, cpu.cc) = (0x2000, before);
                assert_eq!(one(&mut cpu, &mut bus, &[0x60 | low, 0x05]), memory_cycles);
                assert_eq!(
                    (bus.byte(0x2005), cpu.cc),
                    (stored, cc),
                    "{low:x} 5,X {m:02x}"
                );
                bus.mem[0x3456] = m;
                cpu.cc = before;
                assert_eq!(
                    one(&mut cpu, &mut bus, &[0x70 | low, 0x34, 0x56]),
                    memory_cycles
                );
                assert_eq!(
                    (bus.byte(0x3456), cpu.cc),
                    (stored, cc),
                    "{low:x} ext {m:02x}"
                );
            }
        }
    }
}

#[test]
fn sixteen_bit_arithmetic_matches_a_reference() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    let mut lcg = Lcg(0x1234_5678);
    let edges = [
        0x0000, 0x0001, 0x007f, 0x0080, 0x00ff, 0x7fff, 0x8000, 0x8001, 0xffff,
    ];
    let mut pairs: Vec<(u16, u16)> = edges
        .iter()
        .flat_map(|&d| edges.iter().map(move |&m| (d, m)))
        .collect();
    pairs.extend((0..50_000).map(|_| (lcg.word(), lcg.word())));
    for (d, m) in pairs {
        let [high, low] = m.to_be_bytes();
        // ADDD
        cpu.set_d(d);
        cpu.cc = 0xc0 | I | H;
        assert_eq!(one(&mut cpu, &mut bus, &[0xc3, high, low]), 3);
        let r = d.wrapping_add(m);
        let signed = i32::from(d as i16) + i32::from(m as i16);
        let v = if i16::try_from(signed).is_err() { V } else { 0 };
        let c = if u32::from(d) + u32::from(m) > 0xffff {
            C
        } else {
            0
        };
        assert_eq!(
            (cpu.d(), cpu.cc),
            (r, 0xc0 | I | H | nz16_reference(r) | v | c)
        );
        // SUBD and CPX
        let r = d.wrapping_sub(m);
        let signed = i32::from(d as i16) - i32::from(m as i16);
        let v = if i16::try_from(signed).is_err() { V } else { 0 };
        let c = if d < m { C } else { 0 };
        let flags = 0xc0 | I | H | nz16_reference(r) | v | c;
        cpu.set_d(d);
        cpu.cc = 0xc0 | I | H;
        assert_eq!(one(&mut cpu, &mut bus, &[0x83, high, low]), 3);
        assert_eq!((cpu.d(), cpu.cc), (r, flags), "SUBD {d:04x} {m:04x}");
        cpu.x = d;
        cpu.cc = 0xc0 | I | H;
        assert_eq!(one(&mut cpu, &mut bus, &[0x8c, high, low]), 3);
        assert_eq!((cpu.x, cpu.cc), (d, flags), "CPX {d:04x} {m:04x}");
    }
}

#[test]
fn d_shifts_and_mul_match_a_reference() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    for d in 0..=0xffffu16 {
        cpu.set_d(d);
        cpu.cc = 0xc0 | H;
        assert_eq!(one(&mut cpu, &mut bus, &[0x04]), 1);
        let r = d >> 1;
        let c = (d & 1) as u8;
        let flags = nz16_reference(r) | c | if c != 0 { V } else { 0 };
        assert_eq!((cpu.d(), cpu.cc), (r, 0xc0 | H | flags), "LSRD {d:04x}");
        cpu.set_d(d);
        cpu.cc = 0xc0 | H;
        one(&mut cpu, &mut bus, &[0x05]);
        let r = d << 1;
        let (n, c) = ((r >> 15) as u8, (d >> 15) as u8);
        let flags = nz16_reference(r) | c | if n == c { 0 } else { V };
        assert_eq!((cpu.d(), cpu.cc), (r, 0xc0 | H | flags), "ASLD {d:04x}");
        // MUL: A × B in D, C = bit 7 of the product, the other flags kept.
        let [a, b] = d.to_be_bytes();
        cpu.set_d(d);
        cpu.cc = 0xc0 | N | Z | V;
        assert_eq!(one(&mut cpu, &mut bus, &[0x3d]), 7);
        let product = u16::from(a) * u16::from(b);
        let c = if product & 0x80 != 0 { C } else { 0 };
        assert_eq!(
            (cpu.d(), cpu.cc),
            (product, 0xc0 | N | Z | V | c),
            "MUL {a} {b}"
        );
    }
}

#[test]
fn abx_xgdx_and_the_index_and_stack_moves() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    (cpu.x, cpu.b, cpu.cc) = (0xfff0, 0x20, 0xc0);
    assert_eq!(one(&mut cpu, &mut bus, &[0x3a]), 1);
    assert_eq!(
        (cpu.x, cpu.cc),
        (0x0010, 0xc0),
        "ABX wraps, B unsigned, no flag"
    );
    (cpu.a, cpu.b, cpu.x) = (0x12, 0x34, 0xabcd);
    assert_eq!(one(&mut cpu, &mut bus, &[0x18]), 2);
    assert_eq!((cpu.d(), cpu.x, cpu.cc), (0xabcd, 0x1234, 0xc0), "XGDX");
    cpu.x = 0xffff;
    one(&mut cpu, &mut bus, &[0x08]);
    assert_eq!((cpu.x, cpu.cc & Z), (0, Z), "INX to zero");
    one(&mut cpu, &mut bus, &[0x09]);
    assert_eq!((cpu.x, cpu.cc & Z), (0xffff, 0), "DEX");
    cpu.cc = 0xc0 | N | V | C;
    cpu.x = 1;
    one(&mut cpu, &mut bus, &[0x09]);
    assert_eq!(cpu.cc, 0xc0 | N | Z | V | C, "DEX changes Z only");
    // The undocumented 0x12 and 0x13 add the byte above the stack to X.
    (cpu.sp, cpu.x) = (0x0eff, 0x1000);
    bus.mem[0x0f00] = 0x34;
    assert_eq!(one(&mut cpu, &mut bus, &[0x12]), 4);
    assert_eq!(cpu.x, 0x1034);
    one(&mut cpu, &mut bus, &[0x13]);
    assert_eq!(cpu.x, 0x1068);
}

#[test]
fn transfers_and_flag_instructions() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    (cpu.a, cpu.b, cpu.cc) = (0x80, 0x00, 0xc0 | V | C);
    one(&mut cpu, &mut bus, &[0x16]);
    assert_eq!((cpu.b, cpu.cc), (0x80, 0xc0 | N | C), "TAB");
    cpu.b = 0;
    one(&mut cpu, &mut bus, &[0x17]);
    assert_eq!((cpu.a, cpu.cc), (0, 0xc0 | Z | C), "TBA");
    for (op, before, after) in [
        (0x0a, 0xff, !V),
        (0x0b, 0xc0, 0xc0 | V),
        (0x0c, 0xff, !C),
        (0x0d, 0xc0, 0xc0 | C),
        (0x0e, 0xff, !I),
        (0x0f, 0xc0, 0xc0 | I),
    ] {
        cpu.cc = before;
        one(&mut cpu, &mut bus, &[op]);
        assert_eq!(cpu.cc, after, "{op:02x}");
    }
    cpu.cc = 0xc0 | I;
    cpu.a = 0x0b;
    one(&mut cpu, &mut bus, &[0x06]);
    assert_eq!(cpu.cc, 0xcb, "TAP, bits 7 and 6 stay set");
    one(&mut cpu, &mut bus, &[0x07]);
    assert_eq!(cpu.a, 0xcb, "TPA");
}

// ---- Addressing modes ----

#[test]
fn every_addressing_mode_reads_the_same_operand() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    let ops8 = [
        0x80, 0x81, 0x82, 0x84, 0x85, 0x86, 0x88, 0x89, 0x8a, 0x8b, 0xc0, 0xc1, 0xc2, 0xc4, 0xc5,
        0xc6, 0xc8, 0xc9, 0xca, 0xcb,
    ];
    let mut lcg = Lcg(99);
    for op in ops8 {
        for _ in 0..200 {
            let (a, b, m) = (lcg.word() as u8, lcg.word() as u8, lcg.word() as u8);
            let cc = 0xc0 | (lcg.word() as u8 & 0x3f);
            let mut results = Vec::new();
            for (mode, code, cycles) in [
                (0, vec![op, m], 2),
                (1, vec![op + 0x10, 0x90], 3),
                (2, vec![op + 0x20, 0x10], 4),
                (3, vec![op + 0x30, 0x34, 0x56], 4),
            ] {
                // The direct operand is in the internal RAM, the bus has another value.
                cpu.ram_mut()[0x10] = m;
                bus.mem[0x90] = !m;
                bus.mem[0x2010] = m;
                bus.mem[0x3456] = m;
                (cpu.a, cpu.b, cpu.x, cpu.cc) = (a, b, 0x2000, cc);
                assert_eq!(
                    one(&mut cpu, &mut bus, &code),
                    cycles,
                    "{op:02x} mode {mode}"
                );
                results.push((cpu.a, cpu.b, cpu.cc));
            }
            assert!(
                results.iter().all(|&r| r == results[0]),
                "{op:02x}: {results:x?}"
            );
        }
    }
    // 16-bit operands: SUBD, LDS, ADDD, LDD, LDX (CPX below).
    for op in [0x83, 0x8e, 0xc3, 0xcc, 0xce] {
        for _ in 0..200 {
            let (d, m) = (lcg.word(), lcg.word());
            let [high, low] = m.to_be_bytes();
            let mut results = Vec::new();
            for (mode, code, cycles) in [
                (0, vec![op, high, low], 3),
                (1, vec![op + 0x10, 0x90], 4),
                (2, vec![op + 0x20, 0x10], 5),
                (3, vec![op + 0x30, 0x34, 0x56], 5),
            ] {
                cpu.ram_mut()[0x10..0x12].copy_from_slice(&[high, low]);
                bus.load(0x0090, &[!high, !low]);
                bus.load(0x2010, &[high, low]);
                bus.load(0x3456, &[high, low]);
                cpu.set_d(d);
                (cpu.x, cpu.sp, cpu.cc) = (0x2000, 0x0fff, 0xc0);
                assert_eq!(
                    one(&mut cpu, &mut bus, &code),
                    cycles,
                    "{op:02x} mode {mode}"
                );
                results.push((cpu.d(), cpu.x, cpu.sp, cpu.cc));
            }
            assert!(
                results.iter().all(|&r| r == results[0]),
                "{op:02x}: {results:x?}"
            );
        }
    }
}

#[test]
fn cpx_compares_x_in_every_mode() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    for (x, m, flags) in [
        (0x1234u16, 0x1234u16, Z),
        (0x1234, 0x1235, N | C),
        (0x8000, 0x0001, V),
    ] {
        let [high, low] = u16::to_be_bytes(m);
        cpu.ram_mut()[0x10..0x12].copy_from_slice(&[high, low]);
        bus.load(x.wrapping_add(0x10), &[high, low]);
        bus.load(0x3456, &[high, low]);
        for code in [
            vec![0x8c, high, low],
            vec![0x9c, 0x90],
            vec![0xac, 0x10],
            vec![0xbc, 0x34, 0x56],
        ] {
            (cpu.x, cpu.cc) = (x, 0xc0);
            one(&mut cpu, &mut bus, &code);
            assert_eq!((cpu.x, cpu.cc), (x, 0xc0 | flags), "{code:x?}");
        }
    }
}

#[test]
fn stores_write_every_mode_and_set_n_and_z() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    // STAA, STAB (one byte), STD, STX, STS (two).
    for (op, wide) in [
        (0x97, false),
        (0xd7, false),
        (0xdd, true),
        (0xdf, true),
        (0x9f, true),
    ] {
        for (mode, cycles8, cycles16) in [(0, 3, 4), (1, 4, 5), (2, 4, 5)] {
            for value in [0x0000u16, 0x8001, 0x4080] {
                let code = match mode {
                    0 => vec![op, 0x90],
                    1 => vec![op + 0x10, 0x10],
                    _ => vec![op + 0x20, 0x34, 0x56],
                };
                if op == 0xdf && mode == 1 && value < 0x100 {
                    // X would index the registers.
                    continue;
                }
                let [high, low] = value.to_be_bytes();
                cpu.set_d(value);
                (cpu.x, cpu.sp, cpu.cc) = (0x2000, value, 0xc0 | V | C);
                if op == 0xdf {
                    cpu.x = value;
                }
                let (a, b) = (cpu.a, cpu.b);
                let index_base = cpu.x;
                let expected_cycles = if wide { cycles16 } else { cycles8 };
                assert_eq!(one(&mut cpu, &mut bus, &code), expected_cycles);
                let stored = match op {
                    0x97 => u16::from(a),
                    0xd7 => u16::from(b),
                    _ => value,
                };
                let address = match mode {
                    0 => 0x90,
                    1 => index_base.wrapping_add(0x10),
                    _ => 0x3456,
                };
                let read = |cpu: &Cpu, bus: &TestBus, at: u16| {
                    if (0x80..0x100).contains(&at) {
                        cpu.ram()[usize::from(at - 0x80)]
                    } else {
                        bus.byte(at)
                    }
                };
                let flags = if wide {
                    nz16_reference(stored)
                } else {
                    nz(stored as u8)
                };
                assert_eq!(cpu.cc, 0xc0 | C | flags, "{op:02x} mode {mode} {value:04x}");
                if wide {
                    assert_eq!(
                        [read(&cpu, &bus, address), read(&cpu, &bus, address + 1)],
                        [high, low],
                        "{op:02x} mode {mode}"
                    );
                } else {
                    assert_eq!(read(&cpu, &bus, address), stored as u8);
                }
            }
        }
    }
}

#[test]
fn aim_oim_eim_tim_combine_an_immediate_with_memory() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    let ops: [(u8, Combine, bool); 4] = [
        (0x61, |m, i| m & i, true),
        (0x62, |m, i| m | i, true),
        (0x65, |m, i| m ^ i, true),
        (0x6b, |m, i| m & i, false),
    ];
    let mut lcg = Lcg(7);
    for (op, f, writes) in ops {
        for _ in 0..500 {
            let (m, mask) = (lcg.word() as u8, lcg.word() as u8);
            let r = f(m, mask);
            let stored = if writes { r } else { m };
            // Indexed.
            bus.mem[0x2008] = m;
            (cpu.x, cpu.cc) = (0x2000, 0xc0 | V | C);
            let cycles = if writes { 7 } else { 5 };
            assert_eq!(one(&mut cpu, &mut bus, &[op, mask, 0x08]), cycles);
            assert_eq!((bus.byte(0x2008), cpu.cc), (stored, 0xc0 | C | nz(r)));
            // Direct, in the internal RAM.
            cpu.ram_mut()[0x20] = m;
            cpu.cc = 0xc0 | V | C;
            let cycles = if writes { 6 } else { 4 };
            assert_eq!(one(&mut cpu, &mut bus, &[op + 0x10, mask, 0xa0]), cycles);
            assert_eq!((cpu.ram()[0x20], cpu.cc), (stored, 0xc0 | C | nz(r)));
        }
    }
}

// ---- Branches, jumps, the stack ----

#[test]
fn branches_follow_their_conditions() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    for op in 0x20..=0x2fu8 {
        for flags in 0..16u8 {
            let (n, z, v, c) = (
                flags & N != 0,
                flags & Z != 0,
                flags & V != 0,
                flags & C != 0,
            );
            let taken = match op {
                0x20 => true,
                0x21 => false,
                0x22 => !c && !z,
                0x23 => c || z,
                0x24 => !c,
                0x25 => c,
                0x26 => !z,
                0x27 => z,
                0x28 => !v,
                0x29 => v,
                0x2a => !n,
                0x2b => n,
                0x2c => n == v,
                0x2d => n != v,
                0x2e => !z && n == v,
                _ => z || n != v,
            };
            cpu.cc = 0xc0 | flags;
            assert_eq!(one(&mut cpu, &mut bus, &[op, 0x10]), 3);
            assert_eq!(
                cpu.pc,
                if taken { START + 0x12 } else { START + 2 },
                "{op:02x}"
            );
            assert_eq!(cpu.cc, 0xc0 | flags);
            one(&mut cpu, &mut bus, &[op, 0xf0]);
            assert_eq!(
                cpu.pc,
                if taken { START - 14 } else { START + 2 },
                "{op:02x} back"
            );
        }
    }
}

#[test]
fn subroutines_and_jumps_in_every_mode() {
    let code = [
        0xbd, 0x20, 0x00, // JSR $2000
        0x9d, 0x50, // JSR $50 (external on the V parts)
        0xce, 0x21, 0x00, // LDX #$2100
        0xad, 0x04, // JSR 4,X
        0x8d, 0x05, // BSR +5
        0x7e, 0x10, 0x13, // JMP $1013
        0x01, 0x01, // (skipped)
        0x4c, 0x39, // INCA, RTS: the BSR's routine
        0xce, 0x10, 0x18, // LDX #$1018
        0x6e, 0x00, // JMP 0,X: the end
    ];
    let (program, end) = ended(&code);
    assert_eq!(end, 0x1018);
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
    for routine in [0x2000, 0x0050, 0x2104] {
        bus.load(routine, &[0x4c, 0x39]);
    }
    assert_eq!(cpu.step(&mut bus), 6);
    assert_eq!((cpu.pc, cpu.sp), (0x2000, STACK - 2));
    assert_eq!(
        bus.word(STACK - 1),
        0x1003,
        "the return address, high byte first"
    );
    run_to(&mut cpu, &mut bus, end);
    assert_eq!((cpu.a, cpu.sp), (4, STACK));
}

#[test]
fn pushes_pulls_and_stack_transfers() {
    let code = [
        0x86, 0x11, // LDAA #$11
        0xc6, 0x22, // LDAB #$22
        0xce, 0x33, 0x44, // LDX #$3344
        0x36, // PSHA
        0x37, // PSHB
        0x3c, // PSHX
        0x30, // TSX
        0xff, 0x21, 0x00, // STX $2100
        0x4f, 0x5f, // CLRA, CLRB
        0xce, 0x00, 0x00, // LDX #0
        0x38, // PULX
        0xff, 0x21, 0x02, // STX $2102
        0x33, // PULB
        0x32, // PULA
        0x34, // DES
        0x34, // DES
        0x31, // INS
        0xbf, 0x21, 0x04, // STS $2104
        0xce, 0x20, 0x00, // LDX #$2000
        0x35, // TXS
    ];
    let (cpu, bus, _) = run(Variant::Hd6301V1, &code);
    assert_eq!(bus.word(0x2100), STACK - 3, "TSX: the last byte pushed");
    assert_eq!(bus.word(0x2102), 0x3344, "PULX");
    assert_eq!((cpu.a, cpu.b), (0x11, 0x22));
    assert_eq!(bus.word(0x2104), STACK - 1, "DES, DES, INS");
    assert_eq!(cpu.sp, 0x1fff, "TXS");
    assert_eq!([bus.byte(STACK), bus.byte(STACK - 1)], [0x11, 0x22]);
    assert_eq!(bus.word(STACK - 3), 0x3344);
}
