//! The block instructions.

use super::arithmetic::{alu_step, parity, sz53};
use super::*;

// ---- block instructions ----

#[test]
fn block_loads() {
    // LDIR: 5 bytes from 0x4000 to 0x5000.
    let (mut cpu, mut bus) = machine(&[0xed, 0xb0, 0x00]);
    bus.load(0x4000, &[1, 2, 3, 4, 5]);
    cpu.set_hl(0x4000);
    cpu.set_de(0x5000);
    cpu.set_bc(5);
    cpu.set_af(0x00ff);
    let clocks = run_until(&mut cpu, &mut bus, 2);
    assert_eq!(clocks, 4 * 21 + 16);
    assert_eq!(bus.memory[0x5000..0x5005], [1, 2, 3, 4, 5]);
    assert_eq!((cpu.hl(), cpu.de(), cpu.bc()), (0x4005, 0x5005, 0));
    // The last: A + 5 = 5 (bits 3 and 1 clear); P/V clear; S, Z, C kept.
    assert_eq!(cpu.f(), SIGN | ZERO | CARRY);

    // LDDR backwards, then one LDI with BC = 2 (P/V set).
    let (mut cpu, mut bus) = machine(&[0xed, 0xb8, 0xed, 0xa0]);
    bus.load(0x4000, &[1, 2, 3, 4]);
    cpu.set_hl(0x4003);
    cpu.set_de(0x4005);
    cpu.set_bc(4);
    cpu.set_af(0x2200);
    run_until(&mut cpu, &mut bus, 2);
    assert_eq!(bus.memory[0x4002..0x4006], [1, 2, 3, 4]);
    // The last byte moved: 1 (from 0x4000); 0x22 + 1 = 0x23: bit 1 → Y.
    assert_eq!(cpu.f(), FLAG_Y);
    cpu.set_hl(0x4005);
    cpu.set_bc(2);
    cpu.step(&mut bus);
    // 0x22 + 4 = 0x26: bit 1 → Y, bit 3 clear; BC = 1: P/V.
    assert_eq!(cpu.f(), FLAG_Y | PARITY);
    assert_eq!(cpu.bc(), 1);
}

#[test]
fn block_repeat_flags_come_from_the_pc() {
    // Going round, X and Y come from the PC's high byte (0x28 here).
    let mut bus = TestBus::new();
    bus.load(0x2800, &[0xed, 0xb0]);
    let mut cpu = Cpu::new();
    cpu.set_pc(0x2800);
    cpu.set_hl(0x4000);
    cpu.set_de(0x5000);
    cpu.set_bc(3);
    cpu.set_af(0);
    cpu.step(&mut bus);
    assert_eq!((cpu.pc(), cpu.wz()), (0x2800, 0x2801));
    assert_eq!(cpu.f(), FLAG_X | FLAG_Y | PARITY);
    // CPIR the same way.
    bus.load(0x2800, &[0xed, 0xb1]);
    cpu.set_af(0xff00);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x2800);
    assert_eq!(cpu.f() & (FLAG_X | FLAG_Y), FLAG_X | FLAG_Y);
}

#[test]
fn block_compares() {
    // CPIR finds 3 in 1 2 3 4: stops with Z, BC = 2 left (P/V), HL past it.
    let (mut cpu, mut bus) = machine(&[0xed, 0xb1, 0x00]);
    bus.load(0x4000, &[1, 2, 3, 4]);
    cpu.set_hl(0x4000);
    cpu.set_bc(5);
    cpu.set_af(0x0301);
    let clocks = run_until(&mut cpu, &mut bus, 2);
    assert_eq!(clocks, 2 * 21 + 16);
    assert_eq!((cpu.hl(), cpu.bc()), (0x4003, 2));
    assert_eq!(cpu.f(), ZERO | PARITY | SUBTRACT | CARRY, "C kept");
    assert_eq!(cpu.wz(), 0x0002, "the PC + 1 of the last round, then + 1");

    // CPDR not finding: stops with BC = 0, P/V clear.
    let (mut cpu, mut bus) = machine(&[0xed, 0xb9, 0x00]);
    bus.load(0x4000, &[0x10, 0x20, 0x30]);
    cpu.set_hl(0x4002);
    cpu.set_bc(3);
    cpu.set_af(0x0800);
    run_until(&mut cpu, &mut bus, 2);
    assert_eq!((cpu.hl(), cpu.bc()), (0x3fff, 0));
    // The last: 0x08 − 0x10 = 0xf8, no half borrow (8 − 0): n = 0xf8, bit 3 → X.
    assert_eq!(cpu.f(), SIGN | FLAG_X | SUBTRACT);

    // CPI against the documented formula.
    let mut bus = TestBus::new();
    bus.load(0, &[0xed, 0xa1]);
    let mut cpu = Cpu::new();
    for a in 0..=255u8 {
        for v in 0..=255u8 {
            bus.memory[0x4000] = v;
            cpu.set_hl(0x4000);
            alu_step(&mut cpu, &mut bus, 0, u16::from_be_bytes([a, CARRY]), 1);
            let r = a.wrapping_sub(v);
            let half = (a & 15) < (v & 15);
            let n = r.wrapping_sub(u8::from(half));
            let mut want = (sz53(r) & (SIGN | ZERO)) | SUBTRACT | CARRY | (n & FLAG_X);
            if half {
                want |= HALF_CARRY;
            }
            if n & 2 != 0 {
                want |= FLAG_Y;
            }
            assert_eq!(cpu.f(), want, "CPI {a:#04x} {v:#04x}");
        }
    }
}

/// The documented flags of INI, IND, OUTI and OUTD: `k` the byte plus C ± 1 (or L).
fn block_io_reference(b: u8, value: u8, k: u16) -> u8 {
    let mut f = sz53(b) | parity((k as u8 & 7) ^ b);
    if value & 0x80 != 0 {
        f |= SUBTRACT;
    }
    if k > 255 {
        f |= HALF_CARRY | CARRY;
    }
    f
}

#[test]
fn block_inputs_and_outputs() {
    // INIR: 3 bytes from port C = 0x10, B on the high byte counting down 3, 2, 1.
    let (mut cpu, mut bus) = machine(&[0xed, 0xb2, 0x00]);
    bus.inputs.extend([0xa1, 0x02, 0x83]);
    cpu.set_bc(0x0310);
    cpu.set_hl(0x4000);
    let clocks = run_until(&mut cpu, &mut bus, 2);
    assert_eq!(clocks, 2 * 21 + 16);
    assert_eq!(bus.input_ports, [0x0310, 0x0210, 0x0110]);
    assert_eq!(bus.memory[0x4000..0x4003], [0xa1, 0x02, 0x83]);
    assert_eq!((cpu.bc(), cpu.hl()), (0x0010, 0x4003));
    assert_eq!(cpu.f(), block_io_reference(0, 0x83, 0x11 + 0x83));

    // OTDR: 2 bytes down from 0x4001, B decremented before its output.
    let (mut cpu, mut bus) = machine(&[0xed, 0xbb, 0x00]);
    bus.load(0x4000, &[0x55, 0xf0]);
    cpu.set_bc(0x0220);
    cpu.set_hl(0x4001);
    run_until(&mut cpu, &mut bus, 2);
    assert_eq!(bus.outputs, [(0x0120, 0xf0), (0x0020, 0x55)]);
    assert_eq!(cpu.hl(), 0x3fff);
    assert_eq!(cpu.f(), block_io_reference(0, 0x55, 0xff + 0x55));
    assert_eq!(cpu.wz(), 0x001f, "BC − 1 after the last");

    // INI, IND, OUTI, OUTD once each against the formula.
    let mut bus = TestBus::new();
    bus.load(0, &[0xed, 0xa2, 0xed, 0xaa, 0xed, 0xa3, 0xed, 0xab]);
    let mut cpu = Cpu::new();
    for b in [0u8, 1, 2, 0x10, 0x80, 0xff] {
        for c in [0u8, 1, 0x7f, 0xfe, 0xff] {
            for value in [0u8, 1, 0x7f, 0x80, 0xa5, 0xff] {
                let bc = u16::from_be_bytes([b, c]);
                let nb = b.wrapping_sub(1);
                for (pc, delta) in [(0u16, 1u8), (2, 0xff)] {
                    bus.inputs.push_back(value);
                    cpu.set_hl(0x4000);
                    alu_step(&mut cpu, &mut bus, pc, 0, bc);
                    let k = u16::from(c.wrapping_add(delta)) + u16::from(value);
                    assert_eq!(cpu.f(), block_io_reference(nb, value, k), "IN {b} {c}");
                }
                for (pc, delta) in [(4u16, 1u16), (6, 0xffff)] {
                    bus.memory[0x4000] = value;
                    cpu.set_hl(0x4000);
                    alu_step(&mut cpu, &mut bus, pc, 0, bc);
                    let l = 0x4000u16.wrapping_add(delta) as u8;
                    let k = u16::from(l) + u16::from(value);
                    assert_eq!(cpu.f(), block_io_reference(nb, value, k), "OUT {b} {c}");
                }
            }
        }
    }
}

#[test]
fn block_io_repeat_flags() {
    // INIR and OTIR going round: X and Y from the PC's high byte; with C set, H from B's
    // low nibble crossing, P/V XORed with the parity of (B ± 1) & 7 and 1; without C, with
    // B & 7's (D. Banks's findings, as in MAME).
    let mut bus = TestBus::new();
    bus.load(0x3000, &[0xed, 0xb2, 0xed, 0xb3]);
    let mut cpu = Cpu::new();
    for b in 2..=255u8 {
        for (c, value) in [(0x00u8, 0x10u8), (0xff, 0x05), (0xf0, 0x90), (0x00, 0x80)] {
            for pc in [0x3000u16, 0x3002] {
                bus.inputs.clear();
                bus.inputs.push_back(value);
                bus.memory[0x40ff] = value;
                cpu.set_pc(pc);
                cpu.set_hl(0x40ff);
                cpu.set_bc(u16::from_be_bytes([b, c]));
                cpu.set_af(0);
                assert_eq!(cpu.step(&mut bus), 21);
                assert_eq!(cpu.pc(), pc);
                let nb = b - 1;
                let k = if pc == 0x3000 {
                    u16::from(c.wrapping_add(1)) + u16::from(value)
                } else {
                    // L after the increment: 0x00.
                    u16::from(value)
                };
                let base = block_io_reference(nb, value, k);
                let mut want = (base & !(FLAG_X | FLAG_Y)) | (0x30 & (FLAG_X | FLAG_Y));
                let mut p = base & PARITY != 0;
                if base & CARRY != 0 {
                    want &= !HALF_CARRY;
                    if value & 0x80 != 0 {
                        p ^= parity(nb.wrapping_sub(1) & 7) != 0;
                        if nb & 0x0f == 0 {
                            want |= HALF_CARRY;
                        }
                    } else {
                        p ^= parity(nb.wrapping_add(1) & 7) != 0;
                        if nb & 0x0f == 0x0f {
                            want |= HALF_CARRY;
                        }
                    }
                } else {
                    p ^= parity(nb & 7) != 0;
                }
                p = !p;
                want = (want & !PARITY) | if p { PARITY } else { 0 };
                assert_eq!(
                    cpu.f(),
                    want,
                    "{pc:#06x} b {b} c {c:#04x} value {value:#04x}"
                );
            }
        }
    }
}
