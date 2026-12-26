//! The arithmetic and the logic, against references written from the documented formulas.

use super::*;

/// ADD, OR, ADC, SBB, AND, SUB, XOR, CMP by the book (the logic ones clear AF, as MAME's
/// do): the result and the flags.
fn reference_alu(operation: u8, a: u32, b: u32, carry_in: bool, bits: u32) -> (u32, u16) {
    let mask = (1u32 << bits) - 1;
    let sign = 1u32 << (bits - 1);
    let c = u32::from(carry_in);
    match operation {
        0 | 2 => {
            let c = if operation == 2 { c } else { 0 };
            let r = a + b + c;
            let f = flags_of(
                r,
                bits,
                r > mask,
                (a ^ b ^ r) & 0x10 != 0,
                (a ^ r) & (b ^ r) & sign != 0,
            );
            (r & mask, f)
        }
        3 | 5 | 7 => {
            let c = if operation == 3 { c } else { 0 };
            let r = i64::from(a) - i64::from(b) - i64::from(c);
            let ru = r as u32;
            let f = flags_of(
                ru,
                bits,
                r < 0,
                (a ^ b ^ ru) & 0x10 != 0,
                (a ^ b) & (a ^ ru) & sign != 0,
            );
            (if operation == 7 { a } else { ru & mask }, f)
        }
        _ => {
            let r = match operation {
                1 => a | b,
                4 => a & b,
                _ => a ^ b,
            };
            (r, flags_of(r, bits, false, false, false))
        }
    }
}

fn alu_matches<const NEC: bool>() {
    let values = [
        0u32, 1, 0x0f, 0x10, 0x7f, 0x80, 0x81, 0xfe, 0xff, 0x7fff, 0x8000, 0x8001, 0xfffe, 0xffff,
        0x1234, 0x0f0f, 0x5a5a,
    ];
    for operation in 0..8u8 {
        for &a in &values {
            for &b in &values {
                for carry in [false, true] {
                    // ALU AL,BL then ALU AX,BX.
                    let (mut cpu, mut bus) =
                        machine::<NEC>(&[operation << 3, 0xd8, operation << 3 | 1, 0xd8]);
                    cpu.set_flags(if carry { CARRY } else { 0 });
                    cpu.set_reg(AX, (a & 0xff) as u16);
                    cpu.set_reg(BX, (b & 0xff) as u16);
                    cpu.step(&mut bus);
                    let (r, f) = reference_alu(operation, a & 0xff, b & 0xff, carry, 8);
                    assert_eq!(u32::from(cpu.reg(AX)), r, "op {operation} {a:x} {b:x}");
                    assert_eq!(cpu.flags() & ARITH, f, "op {operation} {a:x} {b:x}");
                    cpu.set_flags(if carry { CARRY } else { 0 });
                    cpu.set_reg(AX, a as u16);
                    cpu.set_reg(BX, b as u16);
                    cpu.step(&mut bus);
                    let (r, f) = reference_alu(operation, a, b, carry, 16);
                    assert_eq!(u32::from(cpu.reg(AX)), r, "op {operation} {a:x} {b:x}");
                    assert_eq!(cpu.flags() & ARITH, f, "op {operation} {a:x} {b:x}");
                }
            }
        }
    }
}

#[test]
fn alu_on_registers_matches_the_reference() {
    alu_matches::<false>();
    alu_matches::<true>();
}

#[test]
fn alu_forms_memory_and_immediates() {
    // ADD [BX],AX; SUB AX,[BX+2]; CMP AL,0x12; OR AX,0x0f00; AND BYTE [BX],0x0f;
    // ADC WORD [BX+4],-1 (sign-extended); XOR BL,[BX]
    let code = [
        0x01, 0x07, 0x2b, 0x47, 0x02, 0x3c, 0x12, 0x0d, 0x00, 0x0f, 0x80, 0x27, 0x0f, 0x83, 0x57,
        0x04, 0xff, 0x32, 0x1f,
    ];
    let (mut cpu, mut bus) = machine::<false>(&code);
    cpu.set_reg(BX, 0x10);
    cpu.set_reg(AX, 0x0102);
    bus.set_word(0x30010, 0x1111);
    bus.set_word(0x30012, 0x0003);
    bus.set_word(0x30014, 0x0005);
    cpu.step(&mut bus);
    assert_eq!(bus.word(0x30010), 0x1213);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0x00ff);
    cpu.step(&mut bus);
    assert_eq!(cpu.flags() & (ZERO | CARRY), 0);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0x0fff);
    cpu.step(&mut bus);
    assert_eq!(bus.memory[0x30010], 0x03);
    cpu.set_flags(CARRY);
    cpu.step(&mut bus);
    assert_eq!(bus.word(0x30014), 0x0005);
    assert_ne!(cpu.flags() & CARRY, 0);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(BX) & 0xff, 0x10 ^ 0x03);
}

#[test]
fn inc_and_dec_keep_the_carry() {
    for v in [0u16, 0x7f, 0x80, 0xff, 0x7fff, 0x8000, 0xffff] {
        // INC AX; DEC BX; INC CL (FE C1); DEC DL (FE CA)
        let (mut cpu, mut bus) = machine::<false>(&[0x40, 0x4b, 0xfe, 0xc1, 0xfe, 0xca]);
        cpu.set_flags(CARRY);
        cpu.set_reg(AX, v);
        cpu.set_reg(BX, v);
        cpu.set_reg(CX, v & 0xff);
        cpu.set_reg(DX, v & 0xff);
        let (r, f) = reference_alu(0, u32::from(v), 1, false, 16);
        cpu.step(&mut bus);
        assert_eq!(u32::from(cpu.reg(AX)), r);
        assert_eq!(cpu.flags() & ARITH, (f & !CARRY) | CARRY);
        let (r, f) = reference_alu(5, u32::from(v), 1, false, 16);
        cpu.step(&mut bus);
        assert_eq!(u32::from(cpu.reg(BX)), r);
        assert_eq!(cpu.flags() & ARITH, (f & !CARRY) | CARRY);
        let (r, f) = reference_alu(0, u32::from(v & 0xff), 1, false, 8);
        cpu.step(&mut bus);
        assert_eq!(u32::from(cpu.reg(CX)), r);
        assert_eq!(cpu.flags() & ARITH, (f & !CARRY) | CARRY);
        let (r, f) = reference_alu(5, u32::from(v & 0xff), 1, false, 8);
        cpu.step(&mut bus);
        assert_eq!(u32::from(cpu.reg(DX)), r);
        assert_eq!(cpu.flags() & ARITH, (f & !CARRY) | CARRY);
    }
}

/// DAA and DAS as MAME's `ADJ4`.
fn reference_daa(al: u8, flags: u16, add: bool) -> (u8, u16) {
    let (cf, af) = (flags & CARRY != 0, flags & AUX != 0);
    let low = af || al & 0x0f > 9;
    // What real chips do with 0x9A to 0x9F after a half carry (cpu::i86::tests::conformance).
    let high = cf || al > 0x9f || al > 0x99 && !af;
    let sign = if add { 1 } else { -1 };
    let correction = 6 * i16::from(low) + 0x60 * i16::from(high);
    let al = (i16::from(al) + sign * correction) as u8;
    let f = flags_of(u32::from(al), 8, high, low, flags & OVERFLOW != 0);
    (al, f)
}

#[test]
fn daa_and_das_match_the_reference() {
    for al in 0..=255u8 {
        for flags in [0, CARRY, AUX, CARRY | AUX] {
            for (op, add) in [(0x27u8, true), (0x2f, false)] {
                let (mut cpu, mut bus) = machine::<false>(&[op]);
                cpu.set_reg(AX, u16::from(al));
                cpu.set_flags(flags);
                cpu.step(&mut bus);
                let (r, f) = reference_daa(al, flags, add);
                assert_eq!(cpu.reg(AX) as u8, r);
                assert_eq!(cpu.flags() & ARITH, f, "{al:02x} {flags:x} {add}");
            }
        }
    }
}

#[test]
fn decimal_addition_with_daa() {
    // MOV AL,0x38; ADD AL,0x45; DAA; MOV BL,AL; MOV AL,0x99; ADD AL,0x01; DAA
    let (mut cpu, mut bus) = machine::<false>(&[
        0xb0, 0x38, 0x04, 0x45, 0x27, 0x88, 0xc3, 0xb0, 0x99, 0x04, 0x01, 0x27,
    ]);
    run(&mut cpu, &mut bus, 7);
    assert_eq!(cpu.reg(BX) & 0xff, 0x83);
    assert_eq!(cpu.reg(AX) & 0xff, 0x00);
    assert_ne!(cpu.flags() & CARRY, 0);
}

#[test]
fn aaa_and_aas_change_ah_by_one_whatever_al_is() {
    fn run<const NEC: bool>(op: u8, ax: u16, flags: u16) -> (u16, u16) {
        let (mut cpu, mut bus) = machine::<NEC>(&[op]);
        cpu.set_reg(AX, ax);
        cpu.set_flags(flags);
        cpu.step(&mut bus);
        (cpu.reg(AX), cpu.flags() & (CARRY | AUX))
    }
    for (op, ax, flags, expected) in [
        // AL overflows; no adjustment; AL below 6 with a borrow.
        (0x37, 0x00fa, 0, (0x0100, CARRY | AUX)),
        (0x37, 0x0035, CARRY, (0x0005, 0)),
        (0x3f, 0x0502, AUX, (0x040c, CARRY | AUX)),
    ] {
        assert_eq!(run::<false>(op, ax, flags), expected, "8086, {op:02x}");
        assert_eq!(run::<true>(op, ax, flags), expected, "V20, {op:02x}");
    }
}

#[test]
fn aam_and_aad() {
    // AAM 16, then AAD 16: the V20 uses the base for AAM only.
    let (mut cpu, mut bus) = machine::<false>(&[0xd4, 0x10, 0xd5, 0x10]);
    cpu.set_reg(AX, 0x0037);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0x0307);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0x0037);
    let (mut cpu, mut bus) = machine::<true>(&[0xd4, 0x10, 0xd5, 0x10]);
    cpu.set_reg(AX, 0x0037);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0x0307);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0x0025);
    assert_eq!(cpu.flags() & (ZERO | SIGN), 0);
    // AAM 0 on the 8086: a divide error.
    let (mut cpu, mut bus) = machine::<false>(&[0xd4, 0x00]);
    bus.set_vector(0, 0x0040, 0x0000);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x400);
    // On the V20, no error: AH all ones.
    let (mut cpu, mut bus) = machine::<true>(&[0xd4, 0x00]);
    cpu.set_reg(AX, 0x0037);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0xff37);
}

/// Runs one instruction with AX, BX, CX set and ZF and SF set first: AX, DX, the flags.
fn mul_case<const NEC: bool>(code: &[u8], ax: u16, bx: u16, cx: u16) -> (u16, u16, u16) {
    let (mut cpu, mut bus) = machine::<NEC>(code);
    cpu.set_reg(AX, ax);
    cpu.set_reg(BX, bx);
    cpu.set_reg(CX, cx);
    cpu.set_flags(ZERO | SIGN);
    cpu.step(&mut bus);
    (cpu.reg(AX), cpu.reg(DX), cpu.flags())
}

fn multiplication<const NEC: bool>() {
    // MUL BL: 0x10 × 0x20 = 0x200: CF and OF set; the 8086 clears ZF (AX not 0), the V20
    // leaves it.
    let (ax, _, f) = mul_case::<NEC>(&[0xf6, 0xe3], 0x0010, 0x0020, 0);
    assert_eq!(ax, 0x0200);
    assert_eq!(f & (CARRY | OVERFLOW), CARRY | OVERFLOW);
    assert_eq!(f & ZERO != 0, NEC);
    // IMUL CX: -2 × 3 = -6 in DX:AX. CF and OF say that the product does not fit AX.
    let (ax, dx, f) = mul_case::<NEC>(&[0xf7, 0xe9], 0xfffe, 0, 3);
    assert_eq!((ax, dx), (0xfffa, 0xffff));
    assert_eq!(f & (CARRY | OVERFLOW), 0);
    // IMUL BL (F6 EB): -1 × -1 = 1.
    let (ax, _, f) = mul_case::<NEC>(&[0xf6, 0xeb], 0x00ff, 0x00ff, 0);
    assert_eq!(ax, 1);
    assert_eq!(f & CARRY, 0);
    // MUL CX: 0x1234 × 0x100.
    let (ax, dx, f) = mul_case::<NEC>(&[0xf7, 0xe1], 0x1234, 0, 0x100);
    assert_eq!((ax, dx), (0x3400, 0x0012));
    assert_eq!(f & CARRY, CARRY);
}

#[test]
fn multiplication_flags_differ() {
    multiplication::<false>();
    multiplication::<true>();
}

#[test]
fn division_and_divide_errors() {
    // DIV BL (100 / 7); IDIV CX; DIV DL by zero
    let (mut cpu, mut bus) = machine::<false>(&[0xf6, 0xf3, 0xf7, 0xf9, 0xf6, 0xf2]);
    bus.set_vector(0, 0x0080, 0x0000);
    cpu.set_reg(AX, 100);
    cpu.set_reg(BX, 7);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0x020e);
    assert_eq!(cpu.flags() & ZERO, 0);
    // -1000 / 7 = -142 remainder -6.
    cpu.set_reg(DX, 0xffff);
    cpu.set_reg(AX, (-1000i16) as u16);
    cpu.set_reg(CX, 7);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), (-142i16) as u16);
    assert_eq!(cpu.reg(DX), (-6i16) as u16);
    cpu.set_reg(DX, 0);
    cpu.step(&mut bus);
    // The divide error pushes the address after the instruction.
    assert_eq!(cpu.pc(), 0x800);
    assert_eq!(bus.word(0xeffa), 0x106);
    // The V20: CF and OF set by a division that fits.
    let (mut cpu, mut bus) = machine::<true>(&[0xf6, 0xf3]);
    cpu.set_reg(AX, 100);
    cpu.set_reg(BX, 7);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0x020e);
    assert_eq!(cpu.flags() & (CARRY | OVERFLOW), CARRY | OVERFLOW);
    // A quotient too large: the registers kept.
    let (mut cpu, mut bus) = machine::<true>(&[0xf6, 0xf3]);
    bus.set_vector(0, 0x0080, 0x0000);
    cpu.set_reg(AX, 0x1000);
    cpu.set_reg(BX, 2);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0x1000);
    assert_eq!(cpu.pc(), 0x800);
}

#[test]
fn signed_division_bounds() {
    // IDIV CX: -2^31 / -1 does not fit: a divide error; -0x7fff fits, -0x8000 does not
    // (MAME's bound for the 8086 and the V20).
    for (dx, ax, cx, fits) in [
        (0x8000u16, 0x0000u16, 0xffffu16, false),
        (0xffff, 0x8001, 0x0001, true),
        (0xffff, 0x8000, 0x0001, false),
        (0x0000, 0x7fff, 0x0001, true),
    ] {
        let (mut cpu, mut bus) = machine::<false>(&[0xf7, 0xf9]);
        bus.set_vector(0, 0x0080, 0x0000);
        cpu.set_reg(DX, dx);
        cpu.set_reg(AX, ax);
        cpu.set_reg(CX, cx);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc() == 0x800, !fits, "{dx:04x}{ax:04x} / {cx:04x}");
    }
}

/// A shift or rotation of `bits`-wide `value` by one, by the book: result, CF, OF.
fn reference_shift(operation: u8, value: u32, carry: bool, bits: u32) -> (u32, bool, bool) {
    let mask = (1u32 << bits) - 1;
    let sign = 1u32 << (bits - 1);
    let c = u32::from(carry);
    let (r, cf) = match operation {
        0 => (
            ((value << 1) | (value >> (bits - 1))) & mask,
            value & sign != 0,
        ),
        1 => ((value >> 1) | ((value & 1) << (bits - 1)), value & 1 != 0),
        2 => (((value << 1) | c) & mask, value & sign != 0),
        3 => ((value >> 1) | (c << (bits - 1)), value & 1 != 0),
        4 | 6 => ((value << 1) & mask, value & sign != 0),
        5 => (value >> 1, value & 1 != 0),
        _ => ((value >> 1) | (value & sign), value & 1 != 0),
    };
    let of = if operation == 7 {
        false
    } else {
        (r ^ value) & sign != 0
    };
    (r, cf, of)
}

fn shifts_by_one<const NEC: bool>() {
    for operation in 0..8u8 {
        for value in [
            0u32, 1, 0x40, 0x80, 0x81, 0xc3, 0xff, 0x4000, 0x8000, 0xc001,
        ] {
            for carry in [false, true] {
                // D0 /op AL; D1 /op AX
                let modrm = 0xc0 | operation << 3;
                let (mut cpu, mut bus) = machine::<NEC>(&[0xd0, modrm, 0xd1, modrm]);
                cpu.set_flags(if carry { CARRY } else { 0 });
                cpu.set_reg(AX, (value & 0xff) as u16);
                cpu.step(&mut bus);
                let (r, cf, of) = reference_shift(operation, value & 0xff, carry, 8);
                assert_eq!(u32::from(cpu.reg(AX)), r, "op {operation} {value:x}");
                assert_eq!(cpu.flags() & CARRY != 0, cf);
                assert_eq!(cpu.flags() & OVERFLOW != 0, of);
                cpu.set_flags(if carry { CARRY } else { 0 });
                cpu.set_reg(AX, value as u16);
                cpu.step(&mut bus);
                let (r, cf, of) = reference_shift(operation, value & 0xffff, carry, 16);
                assert_eq!(u32::from(cpu.reg(AX)), r, "op {operation} {value:x}");
                assert_eq!(cpu.flags() & CARRY != 0, cf);
                assert_eq!(cpu.flags() & OVERFLOW != 0, of);
            }
        }
    }
}

#[test]
fn shifts_by_one_match_the_reference() {
    shifts_by_one::<false>();
    shifts_by_one::<true>();
}

#[test]
fn shifts_by_cl() {
    // SHL AL,CL (D2 E0); SAR BX,CL (D3 FB); ROL DX,CL (D3 C2)
    let (mut cpu, mut bus) = machine::<false>(&[0xd2, 0xe0, 0xd3, 0xfb, 0xd3, 0xc2]);
    cpu.set_reg(CX, 3);
    cpu.set_reg(AX, 0x00b1);
    cpu.set_reg(BX, 0x8010);
    cpu.set_reg(DX, 0x8001);
    cpu.set_flags(OVERFLOW);
    let cycles = cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0x0088);
    assert_ne!(cpu.flags() & CARRY, 0);
    // The 8086 leaves OF after a shift by CL.
    assert_ne!(cpu.flags() & OVERFLOW, 0);
    assert_eq!(cycles, 8 + 4 * 3);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(BX), 0xf002);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(DX), 0x000c);
    // A count of 0 changes nothing.
    let (mut cpu, mut bus) = machine::<false>(&[0xd2, 0xe0]);
    cpu.set_reg(AX, 0x0081);
    cpu.set_flags(CARRY);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0x0081);
    assert_ne!(cpu.flags() & CARRY, 0);
    // Counts past the width: SHL AL,9 clears it and its carry.
    let (mut cpu, mut bus) = machine::<false>(&[0xd2, 0xe0]);
    cpu.set_reg(AX, 0x00ff);
    cpu.set_reg(CX, 9);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0);
    assert_eq!(cpu.flags() & (CARRY | ZERO), ZERO);
    // /6 is SHL.
    let (mut cpu, mut bus) = machine::<false>(&[0xd0, 0xf0]);
    cpu.set_reg(AX, 0x0041);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0x0082);
    // The V20 shifts by an immediate (C0 /4 ib, C1 /5 ib).
    let (mut cpu, mut bus) = machine::<true>(&[0xc0, 0xe0, 0x04, 0xc1, 0xeb, 0x08]);
    cpu.set_reg(AX, 0x0013);
    cpu.set_reg(BX, 0xab00);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.reg(AX), 0x0030);
    assert_eq!(cpu.reg(BX), 0x00ab);
}
