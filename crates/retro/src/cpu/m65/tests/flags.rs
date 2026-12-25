//! The flags, against MAME's own code for them.

use super::*;

// ---- Flags ----

/// MAME's arithmetic on a packed status byte (`m6502.cpp`'s `do_adc_d`, `do_adc_nd`,
/// `do_sbc_d`, `do_sbc_nd`, `do_arr_*`, `do_cmp`, `do_bit`, the shifts; `w65c02.cpp`'s
/// `do_sbc_cd`; the CMOS's N and Z set again after a decimal ADC or SBC): the reference for
/// the sweeps, written apart from the core's unpacked flags.
mod mame {
    pub(super) const N: u8 = 0x80;
    pub(super) const V: u8 = 0x40;
    pub(super) const D: u8 = 0x08;
    pub(super) const Z: u8 = 0x02;
    pub(super) const C: u8 = 0x01;

    pub(super) fn set_nz(p: u8, v: u8) -> u8 {
        let mut p = p & !(Z | N);
        if v & 0x80 != 0 {
            p |= N;
        }
        if v == 0 {
            p |= Z;
        }
        p
    }

    pub(super) fn adc(a: u8, p: u8, val: u8, cmos: bool) -> (u8, u8) {
        let c = u8::from(p & C != 0);
        let mut p = p & !(N | V | Z | C);
        if p & D == 0 {
            let sum = u16::from(a) + u16::from(val) + u16::from(c);
            if sum as u8 == 0 {
                p |= Z;
            } else if sum & 0x80 != 0 {
                p |= N;
            }
            if !(a ^ val) & (a ^ sum as u8) & 0x80 != 0 {
                p |= V;
            }
            if sum & 0xff00 != 0 {
                p |= C;
            }
            return (sum as u8, p);
        }
        let mut al = (a & 15) + (val & 15) + c;
        if al > 9 {
            al += 6;
        }
        let mut ah = (a >> 4) + (val >> 4) + u8::from(al > 15);
        if a.wrapping_add(val).wrapping_add(c) == 0 {
            p |= Z;
        } else if ah & 8 != 0 {
            p |= N;
        }
        if !(a ^ val) & (a ^ (ah << 4)) & 0x80 != 0 {
            p |= V;
        }
        if ah > 9 {
            ah += 6;
        }
        if ah > 15 {
            p |= C;
        }
        let a = (ah << 4) | (al & 15);
        (a, if cmos { set_nz(p, a) } else { p })
    }

    pub(super) fn sbc(a: u8, p: u8, val: u8, cmos: bool) -> (u8, u8) {
        let c = u8::from(p & C == 0);
        let mut p = p & !(N | V | Z | C);
        let diff = u16::from(a)
            .wrapping_sub(u16::from(val))
            .wrapping_sub(u16::from(c));
        if (a ^ val) & (a ^ diff as u8) & 0x80 != 0 {
            p |= V;
        }
        if diff & 0xff00 == 0 {
            p |= C;
        }
        if p & D == 0 || !cmos {
            if diff as u8 == 0 {
                p |= Z;
            } else if diff & 0x80 != 0 {
                p |= N;
            }
        }
        if p & D == 0 {
            return (diff as u8, p);
        }
        let mut al = (a & 15).wrapping_sub(val & 15).wrapping_sub(c);
        let mut ah = (a >> 4)
            .wrapping_sub(val >> 4)
            .wrapping_sub(u8::from((al as i8) < 0));
        if cmos {
            let mut a = (ah << 4) | (al & 15);
            if (al as i8) < 0 {
                a = a.wrapping_sub(6);
            }
            if (ah as i8) < 0 {
                a = a.wrapping_sub(0x60);
            }
            return (a, set_nz(p, a));
        }
        if (al as i8) < 0 {
            al = al.wrapping_sub(6);
        }
        if (ah as i8) < 0 {
            ah = ah.wrapping_sub(6);
        }
        ((ah << 4) | (al & 15), p)
    }

    /// ARR: `a` already ANDed with the operand.
    pub(super) fn arr(a: u8, p: u8) -> (u8, u8) {
        let c = p & C != 0;
        let mut p = p & !(N | Z | C | V);
        if p & D == 0 {
            let mut a = a >> 1;
            if c {
                a |= 0x80;
            }
            p = set_nz(p, a);
            if a & 0x40 != 0 {
                p |= V | C;
            }
            if a & 0x20 != 0 {
                p ^= V;
            }
            return (a, p);
        }
        let mut r = a >> 1;
        if c {
            r |= 0x80;
        }
        p = set_nz(p, r);
        if (r ^ a) & 0x40 != 0 {
            p |= V;
        }
        if (a & 0x0f) >= 0x05 {
            r = (r.wrapping_add(6) & 0x0f) | (r & 0xf0);
        }
        if (a & 0xf0) >= 0x50 {
            r = r.wrapping_add(0x60);
            p |= C;
        }
        (r, p)
    }

    pub(super) fn cmp(p: u8, register: u8, val: u8) -> u8 {
        let mut p = p & !(N | Z | C);
        let r = u16::from(register).wrapping_sub(u16::from(val));
        if r == 0 {
            p |= Z;
        } else if r & 0x80 != 0 {
            p |= N;
        }
        if r & 0xff00 == 0 {
            p |= C;
        }
        p
    }

    pub(super) fn bit(p: u8, a: u8, val: u8) -> u8 {
        let mut p = p & !(N | Z | V);
        if a & val == 0 {
            p |= Z;
        }
        p | (val & (N | V))
    }

    /// ASL, LSR, ROL, ROR (`kind` 0 to 3).
    pub(super) fn shift(p: u8, v: u8, kind: usize) -> (u8, u8) {
        let c = u8::from(p & C != 0);
        let (r, out) = match kind {
            0 => (v << 1, v >> 7),
            1 => (v >> 1, v & 1),
            2 => ((v << 1) | c, v >> 7),
            _ => ((v >> 1) | (c << 7), v & 1),
        };
        let p = set_nz(p & !C, r) | out;
        (r, p)
    }
}

/// Runs the one instruction `program` at [`START`] with A and the flags given; its cycles.
fn one<M: Model>(cpu: &mut Cpu<M>, bus: &mut TestBus, a: u8, p: u8) -> u32 {
    cpu.pc = START;
    cpu.a = a;
    cpu.set_p(p);
    cpu.step(bus)
}

fn sweep_arithmetic<M: Model>() {
    let mut bus = TestBus::new();
    bus.logging = false;
    let mut cpu = Cpu::<M>::new();
    for decimal in [false, true] {
        for carry in [false, true] {
            let p = 0x30 | if decimal { mame::D } else { 0 } | u8::from(carry);
            for m in 0..=255u8 {
                for (op, name) in [(0x69, "ADC"), (0xe9, "SBC")] {
                    bus.load(START, &[op, m]);
                    for a in 0..=255u8 {
                        let cycles = one(&mut cpu, &mut bus, a, p);
                        let (ea, ep) = if op == 0x69 {
                            mame::adc(a, p, m, M::CMOS)
                        } else {
                            mame::sbc(a, p, m, M::CMOS)
                        };
                        assert_eq!(
                            (cpu.a, cpu.p()),
                            (ea, ep | 0x30),
                            "{} {name} #{m:02x} with A {a:02x} P {p:02x}",
                            M::NAME
                        );
                        assert_eq!(cycles, 2 + u32::from(M::CMOS && decimal));
                    }
                }
            }
        }
    }
}

#[test]
fn adc_and_sbc_flags_match_mame_in_binary_and_decimal_mode() {
    sweep_arithmetic::<M6502>();
    sweep_arithmetic::<M6504>();
    sweep_arithmetic::<G65sc02>();
    sweep_arithmetic::<W65c02>();
    sweep_arithmetic::<R65c02>();
    sweep_arithmetic::<W65c02s>();
}

#[test]
fn the_nmos_undocumented_arithmetic_matches_mame() {
    let mut bus = TestBus::new();
    bus.logging = false;
    let mut cpu = Cpu::<M6502>::new();
    for p in [0x30, 0x31, 0x38, 0x39] {
        for m in 0..=255u8 {
            for a in 0..=255u8 {
                // ARR #m
                bus.load(START, &[0x6b, m]);
                one(&mut cpu, &mut bus, a, p);
                assert_eq!((cpu.a, cpu.p()), {
                    let (ea, ep) = mame::arr(a & m, p);
                    (ea, ep | 0x30)
                });
                // SBX #m: X = (A AND X) - m, C as a compare.
                bus.load(START, &[0xcb, m]);
                cpu.x = a ^ 0x5a;
                one(&mut cpu, &mut bus, a, p);
                let x = a & (a ^ 0x5a);
                assert_eq!(cpu.x, x.wrapping_sub(m));
                assert_eq!(cpu.p(), mame::set_nz(mame::cmp(p, x, m), x.wrapping_sub(m)));
                // ISB $40: INC then SBC (decimal mode as the NMOS has it).
                bus.load(START, &[0xe7, 0x40]);
                bus.mem[0x40] = m;
                one(&mut cpu, &mut bus, a, p);
                assert_eq!(bus.mem[0x40], m.wrapping_add(1));
                let (ea, ep) = mame::sbc(a, p, m.wrapping_add(1), false);
                assert_eq!((cpu.a, cpu.p()), (ea, ep | 0x30));
                // RRA $40: ROR then ADC.
                bus.load(START, &[0x67, 0x40]);
                bus.mem[0x40] = m;
                one(&mut cpu, &mut bus, a, p);
                let (r, p1) = mame::shift(p, m, 3);
                assert_eq!(bus.mem[0x40], r);
                let (ea, ep) = mame::adc(a, p1, r, false);
                assert_eq!((cpu.a, cpu.p()), (ea, ep | 0x30));
            }
        }
    }
}

fn sweep_logic<M: Model>() {
    let mut bus = TestBus::new();
    bus.logging = false;
    let mut cpu = Cpu::<M>::new();
    for p in [0x30, 0xf3] {
        for r in 0..=255u8 {
            for m in 0..=255u8 {
                // CMP, CPX, CPY.
                for op in [0xc9, 0xe0, 0xc0] {
                    bus.load(START, &[op, m]);
                    cpu.x = r;
                    cpu.y = r;
                    one(&mut cpu, &mut bus, r, p);
                    assert_eq!(cpu.p(), mame::cmp(p, r, m) | 0x30, "{op:02x}");
                }
                // BIT zp.
                bus.load(START, &[0x24, 0x40]);
                bus.mem[0x40] = m;
                one(&mut cpu, &mut bus, r, p);
                assert_eq!(cpu.p(), mame::bit(p, r, m) | 0x30);
                if M::CMOS {
                    // BIT #imm: Z only.
                    bus.load(START, &[0x89, m]);
                    one(&mut cpu, &mut bus, r, p);
                    assert_eq!(cpu.p(), (mame::bit(p, r, m) & mame::Z) | (p & !mame::Z));
                }
            }
            // ASL, LSR, ROL, ROR A.
            for (kind, op) in [0x0a, 0x4a, 0x2a, 0x6a].into_iter().enumerate() {
                bus.load(START, &[op]);
                one(&mut cpu, &mut bus, r, p);
                let (er, ep) = mame::shift(p, r, kind);
                assert_eq!((cpu.a, cpu.p()), (er, ep | 0x30), "{op:02x}");
            }
            // INC, DEC zp.
            for (op, result) in [(0xe6, r.wrapping_add(1)), (0xc6, r.wrapping_sub(1))] {
                bus.load(START, &[op, 0x40]);
                bus.mem[0x40] = r;
                one(&mut cpu, &mut bus, 0, p);
                assert_eq!(bus.mem[0x40], result);
                assert_eq!(cpu.p(), mame::set_nz(p, result) | 0x30);
            }
            if M::CMOS {
                // INC A, DEC A.
                for (op, result) in [(0x1a, r.wrapping_add(1)), (0x3a, r.wrapping_sub(1))] {
                    bus.load(START, &[op]);
                    one(&mut cpu, &mut bus, r, p);
                    assert_eq!((cpu.a, cpu.p()), (result, mame::set_nz(p, result) | 0x30));
                }
            }
        }
    }
}

#[test]
fn compares_shifts_bit_inc_and_dec_set_mames_flags() {
    sweep_logic::<M6502>();
    sweep_logic::<G65sc02>();
    sweep_logic::<R65c02>();
    sweep_logic::<W65c02s>();
}
