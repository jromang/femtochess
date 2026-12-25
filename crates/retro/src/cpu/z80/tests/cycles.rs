//! The clock cycles of every opcode.

use super::*;

// ---- clock cycles ----

/// The main opcodes' T-states, conditions false (Zilog's tables); 0 for the prefixes.
const MAIN_CYCLES: [u8; 256] = [
    4, 10, 7, 6, 4, 4, 7, 4, 4, 11, 7, 6, 4, 4, 7, 4, // 0x
    8, 10, 7, 6, 4, 4, 7, 4, 12, 11, 7, 6, 4, 4, 7, 4, // 1x
    7, 10, 16, 6, 4, 4, 7, 4, 7, 11, 16, 6, 4, 4, 7, 4, // 2x
    7, 10, 13, 6, 11, 11, 10, 4, 7, 11, 13, 6, 4, 4, 7, 4, // 3x
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // 4x
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // 5x
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // 6x
    7, 7, 7, 7, 7, 7, 4, 7, 4, 4, 4, 4, 4, 4, 7, 4, // 7x
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // 8x
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // 9x
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // Ax
    4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // Bx
    5, 10, 10, 10, 10, 11, 7, 11, 5, 10, 10, 0, 10, 17, 7, 11, // Cx
    5, 10, 10, 11, 10, 11, 7, 11, 5, 4, 10, 11, 10, 0, 7, 11, // Dx
    5, 10, 10, 19, 10, 11, 7, 11, 5, 4, 10, 4, 10, 0, 7, 11, // Ex
    5, 10, 10, 4, 10, 11, 7, 11, 5, 6, 10, 4, 10, 0, 7, 11, // Fx
];

/// The T-states a taken condition adds: JR cc and DJNZ 5, RET cc 6, CALL cc 7.
fn taken_extra(op: u8) -> u32 {
    match op {
        0x10 | 0x20 | 0x28 | 0x30 | 0x38 => 5,
        _ if op & 0xc7 == 0xc0 => 6,
        _ if op & 0xc7 == 0xc4 => 7,
        _ => 0,
    }
}

/// Whether the condition of a conditional opcode holds with flags `f` (B = 1 for DJNZ).
fn holds(op: u8, f: u8) -> bool {
    if op == 0x10 {
        return false;
    }
    let cc = if op & 0xe7 == 0x20 {
        (op >> 3) & 3
    } else {
        (op >> 3) & 7
    };
    let flag = [ZERO, CARRY, PARITY, SIGN][usize::from(cc >> 1)];
    (f & flag != 0) == (cc & 1 != 0)
}

/// The ED opcodes' T-states (the block repeats not repeating), 8 for the NOPs.
fn ed_cycles(op: u8) -> u32 {
    const ROWS: [[u8; 16]; 4] = [
        [12, 12, 15, 20, 8, 14, 8, 9, 12, 12, 15, 20, 8, 14, 8, 9],
        [12, 12, 15, 20, 8, 14, 8, 9, 12, 12, 15, 20, 8, 14, 8, 9],
        [12, 12, 15, 20, 8, 14, 8, 18, 12, 12, 15, 20, 8, 14, 8, 18],
        [12, 12, 15, 20, 8, 14, 8, 8, 12, 12, 15, 20, 8, 14, 8, 8],
    ];
    match op {
        0x40..=0x7f => u32::from(ROWS[usize::from(op >> 4) - 4][usize::from(op & 15)]),
        0xa0..=0xa3 | 0xa8..=0xab | 0xb0..=0xb3 | 0xb8..=0xbb => 16,
        _ => 8,
    }
}

/// The DD- and FD-prefixed opcodes that use the index register, with their T-states; the
/// others take 4 more than without the prefix.
fn index_cycles(op: u8) -> Option<u32> {
    Some(match op {
        0x09 | 0x19 | 0x29 | 0x39 => 15,
        0x21 => 14,
        0x22 | 0x2a => 20,
        0x23 | 0x2b => 10,
        0x24 | 0x25 | 0x2c | 0x2d => 8,
        0x26 | 0x2e => 11,
        0x34 | 0x35 => 23,
        0x36 => 19,
        0x44 | 0x45 | 0x4c | 0x4d | 0x54 | 0x55 | 0x5c | 0x5d | 0x7c | 0x7d => 8,
        0x60..=0x65 | 0x67..=0x6d | 0x6f => 8,
        0x46 | 0x4e | 0x56 | 0x5e | 0x66 | 0x6e | 0x7e => 19,
        0x70..=0x75 | 0x77 => 19,
        0x84 | 0x85 | 0x8c | 0x8d | 0x94 | 0x95 | 0x9c | 0x9d => 8,
        0xa4 | 0xa5 | 0xac | 0xad | 0xb4 | 0xb5 | 0xbc | 0xbd => 8,
        0x86 | 0x8e | 0x96 | 0x9e | 0xa6 | 0xae | 0xb6 | 0xbe => 19,
        0xe1 => 14,
        0xe3 => 23,
        0xe5 => 15,
        0xe9 => 8,
        0xf9 => 10,
        _ => return None,
    })
}

/// One step of `code` at 0x1000 (BC = 0x0101, flags `f`): its clock cycles.
fn cycles_of(code: &[u8], f: u8) -> u32 {
    cycles_with(code, f, 0x0101)
}

/// One step of `code` at 0x1000 with BC and the flags set: its clock cycles.
fn cycles_with(code: &[u8], f: u8, bc: u16) -> u32 {
    let mut bus = TestBus::new();
    bus.load(0x1000, code);
    let mut cpu = Cpu::new();
    cpu.set_pc(0x1000);
    cpu.set_sp(0x8000);
    cpu.set_af(u16::from(f));
    cpu.set_bc(bc);
    cpu.set_hl(0x4000);
    let clocks = cpu.step(&mut bus);
    assert_eq!(cpu.cycles(), u64::from(clocks));
    clocks
}

#[test]
fn main_opcode_cycles() {
    for op in 0..=255u8 {
        if matches!(op, 0xcb | 0xdd | 0xed | 0xfd) {
            continue;
        }
        for f in [0x00, 0xff] {
            let mut want = u32::from(MAIN_CYCLES[usize::from(op)]);
            if holds(op, f) {
                want += taken_extra(op);
            }
            assert_eq!(cycles_of(&[op, 0, 0], f), want, "{op:#04x} f {f:#04x}");
        }
    }
    // DJNZ taken (B = 2), conditions taken.
    let (mut cpu, mut bus) = machine(&[0x10, 0x00]);
    cpu.set_bc(0x0200);
    assert_eq!(cpu.step(&mut bus), 13);
    for (op, f) in [(0x20u8, 0x00u8), (0x38, CARRY), (0xc0, 0x00), (0xfc, SIGN)] {
        assert_eq!(
            cycles_of(&[op, 0, 0], f),
            u32::from(MAIN_CYCLES[usize::from(op)]) + taken_extra(op)
        );
    }
}

#[test]
fn prefixed_opcode_cycles() {
    for op in 0..=255u8 {
        let want = match op >> 6 {
            1 if op & 7 == 6 => 12,
            _ if op & 7 == 6 => 15,
            _ => 8,
        };
        assert_eq!(cycles_of(&[0xcb, op], 0), want, "CB {op:#04x}");
        // LDIR and LDDR stop with BC = 1, INIR and the like with B = 1, CPIR on a match.
        let bc = if op & 0xf7 == 0xb0 { 0x0001 } else { 0x0101 };
        assert_eq!(
            cycles_with(&[0xed, op, 0, 0], 0, bc),
            ed_cycles(op),
            "ED {op:#04x}"
        );
        // DDCB and FDCB: BIT 20, the others 23.
        let want = if op >> 6 == 1 { 20 } else { 23 };
        assert_eq!(
            cycles_of(&[0xdd, 0xcb, 0x01, op], 0),
            want,
            "DDCB {op:#04x}"
        );
        assert_eq!(
            cycles_of(&[0xfd, 0xcb, 0xff, op], 0),
            want,
            "FDCB {op:#04x}"
        );
        for prefix in [0xdd, 0xfd] {
            for f in [0x00, 0xff] {
                let want = match op {
                    0xcb => 23,
                    0xdd | 0xfd => 4,
                    0xed => 4 + 8,
                    _ => index_cycles(op).unwrap_or_else(|| {
                        let mut base = 4 + u32::from(MAIN_CYCLES[usize::from(op)]);
                        if holds(op, f) {
                            base += taken_extra(op);
                        }
                        base
                    }),
                };
                assert_eq!(
                    cycles_of(&[prefix, op, 0, 0, 0], f),
                    want,
                    "{prefix:#04x} {op:#04x} f {f:#04x}"
                );
            }
        }
    }
    // The block instructions going round again take 21.
    for op in [0xb0, 0xb1, 0xb2, 0xb3, 0xb8, 0xb9, 0xba, 0xbb] {
        let (mut cpu, mut bus) = machine(&[0xed, op]);
        cpu.set_bc(0x0505);
        cpu.set_af(0xff00);
        assert_eq!(cpu.step(&mut bus), 21, "ED {op:#04x}");
        assert_eq!(cpu.pc(), 0);
    }
}
