//! The arithmetic and the logic, against references written from the documented formulas.

use super::*;

// ---- references: the documented formulas, written apart from the core ----

pub(super) fn sz53(r: u8) -> u8 {
    let mut f = 0;
    if r & 0x80 != 0 {
        f |= SIGN;
    }
    if r == 0 {
        f |= ZERO;
    }
    if r & 0x20 != 0 {
        f |= FLAG_Y;
    }
    if r & 0x08 != 0 {
        f |= FLAG_X;
    }
    f
}

pub(super) fn parity(r: u8) -> u8 {
    if r.count_ones().is_multiple_of(2) {
        PARITY
    } else {
        0
    }
}

/// The eight ALU operations: the new A and flags.
fn reference_alu(operation: u8, a: u8, v: u8, carry_in: bool) -> (u8, u8) {
    let c = i32::from(carry_in && (operation == 1 || operation == 3));
    match operation {
        0 | 1 => {
            let unsigned = i32::from(a) + i32::from(v) + c;
            let signed = i32::from(a as i8) + i32::from(v as i8) + c;
            let r = unsigned as u8;
            let mut f = sz53(r);
            if i32::from(a & 15) + i32::from(v & 15) + c > 15 {
                f |= HALF_CARRY;
            }
            if !(-128..=127).contains(&signed) {
                f |= PARITY;
            }
            if unsigned > 255 {
                f |= CARRY;
            }
            (r, f)
        }
        2 | 3 | 7 => {
            let unsigned = i32::from(a) - i32::from(v) - c;
            let signed = i32::from(a as i8) - i32::from(v as i8) - c;
            let r = unsigned as u8;
            let mut f = sz53(r) | SUBTRACT;
            if i32::from(a & 15) - i32::from(v & 15) - c < 0 {
                f |= HALF_CARRY;
            }
            if !(-128..=127).contains(&signed) {
                f |= PARITY;
            }
            if unsigned < 0 {
                f |= CARRY;
            }
            if operation == 7 {
                // CP: A unchanged, X and Y from the operand.
                (a, (f & !(FLAG_X | FLAG_Y)) | (v & (FLAG_X | FLAG_Y)))
            } else {
                (r, f)
            }
        }
        4 => (a & v, sz53(a & v) | parity(a & v) | HALF_CARRY),
        5 => (a ^ v, sz53(a ^ v) | parity(a ^ v)),
        _ => (a | v, sz53(a | v) | parity(a | v)),
    }
}

/// DAA by the tables of "The Undocumented Z80 Documented" (S. Young), section 4.7.
fn reference_daa(a: u8, f: u8) -> (u8, u8) {
    let (high, low) = (a >> 4, a & 15);
    let (c, h, n) = (f & CARRY != 0, f & HALF_CARRY != 0, f & SUBTRACT != 0);
    // The table's rows: C, H, the high nibble, the low nibble.
    let diff = match (c, h, high, low) {
        (false, false, 0..=9, 0..=9) => 0x00,
        (false, true, 0..=9, 0..=9) => 0x06,
        (false, _, 0..=8, 10..) => 0x06,
        (false, false, 10.., 0..=9) => 0x60,
        (true, false, _, 0..=9) => 0x60,
        (true, true, _, 0..=9) => 0x66,
        (true, _, _, 10..) => 0x66,
        (false, _, 9.., 10..) => 0x66,
        (false, true, 10.., 0..=9) => 0x66,
    };
    let carry = c || (high >= 9 && low >= 10) || (high >= 10 && low <= 9);
    let half = if n { h && low <= 5 } else { low >= 10 };
    let r = if n {
        a.wrapping_sub(diff)
    } else {
        a.wrapping_add(diff)
    };
    let mut flags = sz53(r) | parity(r) | (f & SUBTRACT);
    if carry {
        flags |= CARRY;
    }
    if half {
        flags |= HALF_CARRY;
    }
    (r, flags)
}

/// The CB shifts: the result and the flags.
fn reference_shift(operation: u8, v: u8, carry_in: bool) -> (u8, u8) {
    let c = u8::from(carry_in);
    let (r, carry) = match operation {
        0 => (v.rotate_left(1), v & 0x80 != 0),
        1 => (v.rotate_right(1), v & 1 != 0),
        2 => ((v << 1) | c, v & 0x80 != 0),
        3 => ((v >> 1) | (c << 7), v & 1 != 0),
        4 => (v << 1, v & 0x80 != 0),
        5 => ((v >> 1) | (v & 0x80), v & 1 != 0),
        6 => ((v << 1) | 1, v & 0x80 != 0),
        _ => (v >> 1, v & 1 != 0),
    };
    (r, sz53(r) | parity(r) | u8::from(carry))
}

/// A step with AF and BC set, the instruction at `pc`: the new A and F.
pub(super) fn alu_step(cpu: &mut Cpu, bus: &mut TestBus, pc: u16, af: u16, bc: u16) -> (u8, u8) {
    cpu.set_pc(pc);
    cpu.set_af(af);
    cpu.set_bc(bc);
    cpu.step(bus);
    (cpu.a(), cpu.f())
}

// ---- arithmetic and logic against the references ----

#[test]
fn alu_on_registers_matches_the_reference() {
    let mut bus = TestBus::new();
    let mut cpu = Cpu::new();
    for operation in 0..8u8 {
        // ADD A,B ... CP B
        bus.memory[0] = 0x80 | (operation << 3);
        for a in 0..=255u8 {
            for v in 0..=255u8 {
                for f in [0x00, CARRY, 0xfe, 0xff] {
                    let af = u16::from_be_bytes([a, f]);
                    let got = alu_step(&mut cpu, &mut bus, 0, af, u16::from(v) << 8);
                    let want = reference_alu(operation, a, v, f & CARRY != 0);
                    assert_eq!(got, want, "op {operation} a {a:#04x} v {v:#04x} f {f:#04x}");
                }
            }
        }
    }
}

#[test]
fn alu_on_immediates_memory_and_a() {
    let mut bus = TestBus::new();
    let mut cpu = Cpu::new();
    let mut seed = 1u32;
    for operation in 0..8u8 {
        bus.memory[0] = 0xc6 | (operation << 3); // ADD A,n ...
        bus.memory[2] = 0x86 | (operation << 3); // ADD A,(HL) ...
        bus.memory[3] = 0x87 | (operation << 3); // ADD A,A ...
        for _ in 0..20_000 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let [a, v, f, _] = seed.to_be_bytes();
            let carry = f & CARRY != 0;
            let af = u16::from_be_bytes([a, f]);
            bus.memory[1] = v;
            let want = reference_alu(operation, a, v, carry);
            assert_eq!(alu_step(&mut cpu, &mut bus, 0, af, 0), want);
            cpu.set_hl(0x8000 | u16::from(v));
            bus.memory[0x8000 | usize::from(v)] = v;
            assert_eq!(alu_step(&mut cpu, &mut bus, 2, af, 0), want);
            let want = reference_alu(operation, a, a, carry);
            assert_eq!(alu_step(&mut cpu, &mut bus, 3, af, 0), want);
        }
    }
}

#[test]
fn inc_and_dec_match_the_reference() {
    let mut bus = TestBus::new();
    let mut cpu = Cpu::new();
    bus.load(0, &[0x04, 0x05]); // INC B; DEC B
    for v in 0..=255u8 {
        for f in [0x00, 0xff, CARRY, 0xfe] {
            let af = u16::from_be_bytes([0, f]);
            let bc = u16::from(v) << 8;
            alu_step(&mut cpu, &mut bus, 0, af, bc);
            let r = v.wrapping_add(1);
            let mut want = sz53(r) | (f & CARRY);
            if v & 15 == 15 {
                want |= HALF_CARRY;
            }
            if v == 0x7f {
                want |= PARITY;
            }
            assert_eq!((cpu.b(), cpu.f()), (r, want), "INC {v:#04x} f {f:#04x}");

            alu_step(&mut cpu, &mut bus, 1, af, bc);
            let r = v.wrapping_sub(1);
            let mut want = sz53(r) | (f & CARRY) | SUBTRACT;
            if v & 15 == 0 {
                want |= HALF_CARRY;
            }
            if v == 0x80 {
                want |= PARITY;
            }
            assert_eq!((cpu.b(), cpu.f()), (r, want), "DEC {v:#04x} f {f:#04x}");
        }
    }
    // INC (HL) twice, DEC (HL), INC A, INC IXL, DEC IYH
    let (mut cpu, mut bus) = machine(&[
        0x21, 0x00, 0x40, 0x34, 0x34, 0x35, 0x3c, 0xdd, 0x2c, 0xfd, 0x25,
    ]);
    cpu.set_ix(0x12ff);
    cpu.set_iy(0x8034);
    bus.memory[0x4000] = 0xff;
    run(&mut cpu, &mut bus, 7);
    assert_eq!(bus.memory[0x4000], 0x00);
    assert_eq!((cpu.a(), cpu.ix(), cpu.iy()), (1, 0x1200, 0x7f34));
    assert_eq!(cpu.f(), sz53(0x7f) | HALF_CARRY | PARITY | SUBTRACT);
}

#[test]
fn daa_matches_the_reference() {
    let mut bus = TestBus::new();
    let mut cpu = Cpu::new();
    bus.memory[0] = 0x27;
    for a in 0..=255u8 {
        for flags in 0..8u8 {
            // N, H and C in every combination, the other flags set or not.
            let f =
                ((flags & 1) * CARRY) | ((flags >> 1 & 1) * HALF_CARRY) | ((flags >> 2) * SUBTRACT);
            for junk in [0, SIGN | ZERO | FLAG_Y | FLAG_X | PARITY] {
                let af = u16::from_be_bytes([a, f | junk]);
                let got = alu_step(&mut cpu, &mut bus, 0, af, 0);
                assert_eq!(got, reference_daa(a, f), "DAA {a:#04x} f {f:#04x}");
            }
        }
    }
}

#[test]
fn decimal_arithmetic_with_daa() {
    let mut bus = TestBus::new();
    let mut cpu = Cpu::new();
    bus.load(0, &[0x80, 0x27, 0x90, 0x27]); // ADD A,B; DAA; SUB B; DAA
    let bcd = |n: u32| (n / 10 * 16 + n % 10) as u8;
    for x in 0..100 {
        for y in 0..100 {
            cpu.set_pc(0);
            cpu.set_af(u16::from(bcd(x)) << 8);
            cpu.set_bc(u16::from(bcd(y)) << 8);
            run(&mut cpu, &mut bus, 2);
            assert_eq!(cpu.a(), bcd((x + y) % 100));
            assert_eq!(cpu.f() & CARRY != 0, x + y >= 100);
            cpu.set_af(u16::from(bcd(x)) << 8);
            run(&mut cpu, &mut bus, 2);
            assert_eq!(cpu.a(), bcd((x + 100 - y) % 100), "{x} - {y}");
            assert_eq!(cpu.f() & CARRY != 0, x < y);
        }
    }
}

#[test]
fn accumulator_rotations_match_the_reference() {
    let mut bus = TestBus::new();
    let mut cpu = Cpu::new();
    bus.load(0, &[0x07, 0x0f, 0x17, 0x1f]); // RLCA, RRCA, RLA, RRA
    for a in 0..=255u8 {
        for f in [0x00, 0xff, CARRY, 0xfe, PARITY | ZERO] {
            let af = u16::from_be_bytes([a, f]);
            for operation in 0..4u8 {
                let (r, flags) = reference_shift(operation, a, f & CARRY != 0);
                let want = (f & (SIGN | ZERO | PARITY)) | (r & (FLAG_X | FLAG_Y)) | (flags & CARRY);
                let got = alu_step(&mut cpu, &mut bus, u16::from(operation), af, 0);
                assert_eq!(got, (r, want));
            }
        }
    }
}

#[test]
fn shifts_and_rotations_match_the_reference() {
    let mut bus = TestBus::new();
    let mut cpu = Cpu::new();
    cpu.set_hl(0x4000);
    cpu.set_ix(0x4100);
    for operation in 0..8u8 {
        // RLC C ... SRL C; RLC (HL) ...; RLC (IX+5),E ...
        bus.load(0, &[0xcb, operation << 3 | 1]);
        bus.load(2, &[0xcb, operation << 3 | 6]);
        bus.load(4, &[0xdd, 0xcb, 0x05, operation << 3 | 3]);
        for v in 0..=255u8 {
            for f in [0x00, 0xff] {
                let af = u16::from_be_bytes([0x11, f]);
                let want = reference_shift(operation, v, f & CARRY != 0);
                alu_step(&mut cpu, &mut bus, 0, af, u16::from(v));
                assert_eq!((cpu.c(), cpu.f()), want, "op {operation} v {v:#04x}");
                bus.memory[0x4000] = v;
                alu_step(&mut cpu, &mut bus, 2, af, 0);
                assert_eq!((bus.memory[0x4000], cpu.f()), want);
                bus.memory[0x4105] = v;
                alu_step(&mut cpu, &mut bus, 4, af, 0);
                assert_eq!(
                    (bus.memory[0x4105], cpu.f(), cpu.e()),
                    (want.0, want.1, want.0)
                );
            }
        }
    }
}

#[test]
fn bit_res_and_set() {
    let mut bus = TestBus::new();
    let mut cpu = Cpu::new();
    for n in 0..8u8 {
        bus.load(0, &[0xcb, 0x40 | n << 3]); // BIT n,B
        bus.load(2, &[0xcb, 0x80 | n << 3 | 7]); // RES n,A
        bus.load(4, &[0xcb, 0xc0 | n << 3 | 2]); // SET n,D
        for v in 0..=255u8 {
            for f in [0x00, 0xff] {
                let af = u16::from_be_bytes([v, f]);
                alu_step(&mut cpu, &mut bus, 0, af, u16::from(v) << 8);
                let set = v & (1 << n) != 0;
                let mut want = HALF_CARRY | (f & CARRY) | (v & (FLAG_X | FLAG_Y));
                if !set {
                    want |= ZERO | PARITY;
                }
                if set && n == 7 {
                    want |= SIGN;
                }
                assert_eq!(cpu.f(), want, "BIT {n},{v:#04x}");
                let got = alu_step(&mut cpu, &mut bus, 2, af, 0);
                assert_eq!(got, (v & !(1 << n), f), "RES leaves the flags");
                cpu.set_de(u16::from(v) << 8);
                alu_step(&mut cpu, &mut bus, 4, af, 0);
                assert_eq!((cpu.d(), cpu.f()), (v | (1 << n), f));
            }
        }
    }
    // On (HL), on (IX+d) with a register copy, on (IY-d).
    let (mut cpu, mut bus) = machine(&[
        0x21, 0x00, 0x40, // LD HL,0x4000
        0xcb, 0xfe, // SET 7,(HL)
        0xcb, 0x86, // RES 0,(HL)
        0xdd, 0xcb, 0x02, 0xd0, // SET 2,(IX+2),B
        0xfd, 0xcb, 0xfe, 0xa6, // RES 4,(IY-2)
        0xfd, 0xcb, 0xfe, 0x66, // BIT 4,(IY-2)
    ]);
    cpu.set_ix(0x3ffe);
    cpu.set_iy(0x4002);
    bus.memory[0x4000] = 0x31;
    run(&mut cpu, &mut bus, 6);
    assert_eq!((bus.memory[0x4000], cpu.b()), (0xa4, 0xb4));
    assert_eq!(cpu.f() & (ZERO | PARITY), ZERO | PARITY);
    assert_eq!(cpu.f() & (FLAG_X | FLAG_Y), 0, "from 0x4000 >> 8");
}

#[test]
fn sixteen_bit_arithmetic_matches_the_reference() {
    let mut bus = TestBus::new();
    let mut cpu = Cpu::new();
    // ADD HL,BC; ADC HL,BC; SBC HL,BC
    bus.load(0, &[0x09, 0xed, 0x4a, 0xed, 0x42]);
    let mut seed = 7u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        // The edges more often than by chance.
        match seed >> 28 {
            0 => 0,
            1 => 0x7fff,
            2 => 0x8000,
            3 => 0xffff,
            _ => (seed >> 8) as u16,
        }
    };
    let high = |r: i32| (r >> 8) as u8 & (FLAG_X | FLAG_Y);
    for _ in 0..100_000 {
        let (hl, bc, f) = (next(), next(), next() as u8);
        let c = i32::from(f & CARRY);

        cpu.set_hl(hl);
        alu_step(&mut cpu, &mut bus, 0, u16::from(f), bc);
        let r = i32::from(hl) + i32::from(bc);
        let mut want = (f & (SIGN | ZERO | PARITY)) | high(r);
        if (hl & 0xfff) + (bc & 0xfff) > 0xfff {
            want |= HALF_CARRY;
        }
        if r > 0xffff {
            want |= CARRY;
        }
        assert_eq!(
            (cpu.hl(), cpu.f()),
            (r as u16, want),
            "ADD {hl:#06x},{bc:#06x}"
        );
        assert_eq!(cpu.wz(), hl.wrapping_add(1));

        for (pc, subtract) in [(1, false), (3, true)] {
            cpu.set_hl(hl);
            alu_step(&mut cpu, &mut bus, pc, u16::from(f), bc);
            let (r, signed, half) = if subtract {
                (
                    i32::from(hl) - i32::from(bc) - c,
                    i32::from(hl as i16) - i32::from(bc as i16) - c,
                    i32::from(hl & 0xfff) - i32::from(bc & 0xfff) - c < 0,
                )
            } else {
                (
                    i32::from(hl) + i32::from(bc) + c,
                    i32::from(hl as i16) + i32::from(bc as i16) + c,
                    i32::from(hl & 0xfff) + i32::from(bc & 0xfff) + c > 0xfff,
                )
            };
            let mut want = high(r) | ((r >> 8) as u8 & SIGN);
            if r as u16 == 0 {
                want |= ZERO;
            }
            if half {
                want |= HALF_CARRY;
            }
            if !(-32768..=32767).contains(&signed) {
                want |= PARITY;
            }
            if subtract {
                want |= SUBTRACT;
            }
            if !(0..=0xffff).contains(&r) {
                want |= CARRY;
            }
            assert_eq!(
                (cpu.hl(), cpu.f()),
                (r as u16, want),
                "{} {hl:#06x},{bc:#06x} c {c}",
                if subtract { "SBC" } else { "ADC" }
            );
        }
    }
    // ADD IX,IX; ADD IY,SP; then INC and DEC of the pairs leave the flags.
    let (mut cpu, mut bus) = machine(&[
        0xdd, 0x29, 0xfd, 0x39, 0x03, 0x1b, 0x23, 0x33, 0xdd, 0x23, 0xfd, 0x2b, 0x3b,
    ]);
    cpu.set_ix(0x8801);
    cpu.set_iy(0x1000);
    cpu.set_af(0x00ff);
    run(&mut cpu, &mut bus, 2);
    assert_eq!((cpu.ix(), cpu.iy()), (0x1002, 0x0000));
    // ADD IY,SP: 0x1000 + 0xf000 carries out; bit 11 does not carry.
    assert_eq!(cpu.f(), SIGN | ZERO | PARITY | CARRY);
    let f = cpu.f();
    run(&mut cpu, &mut bus, 7);
    assert_eq!(
        (cpu.bc(), cpu.de(), cpu.hl(), cpu.sp()),
        (1, 0xffff, 1, 0xf000)
    );
    assert_eq!((cpu.ix(), cpu.iy(), cpu.f()), (0x1003, 0xffff, f));
}

#[test]
fn neg_and_cpl() {
    let mut bus = TestBus::new();
    let mut cpu = Cpu::new();
    bus.load(0, &[0xed, 0x44, 0xed, 0x7c, 0x2f]); // NEG; NEG (a mirror); CPL
    for a in 0..=255u8 {
        for f in [0x00, 0xff] {
            let af = u16::from_be_bytes([a, f]);
            let want = reference_alu(2, 0, a, false);
            assert_eq!(alu_step(&mut cpu, &mut bus, 0, af, 0), want);
            assert_eq!(alu_step(&mut cpu, &mut bus, 2, af, 0), want);
            let want = (f & (SIGN | ZERO | PARITY | CARRY))
                | (!a & (FLAG_X | FLAG_Y))
                | HALF_CARRY
                | SUBTRACT;
            assert_eq!(alu_step(&mut cpu, &mut bus, 4, af, 0), (!a, want));
        }
    }
}

#[test]
fn scf_and_ccf_read_q() {
    // CP 0x28 with A = 0: X and Y from the operand. SCF right after takes them from A
    // alone; after a NOP, from A ORed with F.
    let (mut cpu, mut bus) = machine(&[
        0xfe, 0x28, 0x37, // CP 0x28; SCF
        0xfe, 0x28, 0x00, 0x37, // CP 0x28; NOP; SCF
        0xfe, 0x28, 0x3f, // CP 0x28; CCF
        0xfe, 0x28, 0xdd, 0x3f, // CP 0x28; DD CCF: the prefix leaves the flags
        0x37, 0x37, // SCF; SCF: the first changed the flags
        0xf1, 0x37, // POP AF; SCF: POP AF is no change (as in MAME)
    ]);
    cpu.set_af(0x0000);
    run(&mut cpu, &mut bus, 2);
    // S kept from CP (0 − 0x28 = 0xd8).
    assert_eq!(cpu.f(), SIGN | CARRY);
    run(&mut cpu, &mut bus, 3);
    assert_eq!(cpu.f(), SIGN | FLAG_X | FLAG_Y | CARRY);
    run(&mut cpu, &mut bus, 2);
    // CCF: H takes the old carry (CP 0x28 from 0 borrows), C its complement.
    assert_eq!(cpu.f(), SIGN | HALF_CARRY);
    // CP, then DD CCF in one step.
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.pc(), 14);
    assert_eq!(cpu.f(), SIGN | FLAG_X | FLAG_Y | HALF_CARRY);
    // After CCF and after SCF, which change the flags: X and Y from A (0x08) alone, not
    // ORed with F's (0x28).
    cpu.set_af(0x0828);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.f(), FLAG_X | CARRY);
    bus.load(0xf000, &[0x28, 0x00]);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.f(), FLAG_X | FLAG_Y | CARRY);
}
