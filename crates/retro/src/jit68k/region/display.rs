//! A display scan shifts one byte out through alternate bus addresses.
//! Recognize instructions and a device capability, never a firmware PC.
use super::Bus68k;

#[derive(Clone, Copy)]
pub(super) enum Timing {
    Classic,
    Flat,
}

#[derive(Debug)]
pub(super) struct Run {
    pub cost: u32,
    pub steps: u32,
    pub advance: u32,
    pub ccr: u16,
}

pub(super) fn flat(
    code: &[u8],
    cpu: &mut m68k::Cpu,
    bus: &mut Bus68k<'_>,
    elapsed: u32,
    deadline: u32,
) -> Option<Run> {
    let left = deadline.checked_sub(elapsed)?;
    match code {
        // Eight CLR.W (An)+ followed by CLR.W (An). Preserve X.
        [0x42, post @ 0x58..=0x5f, ..] if left > 64 => {
            let addr = &mut cpu.a[(post & 7) as usize];
            if code.get(16..18)? != [0x42, post - 8]
                || !code[..16]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .all(|&op| op == [0x42, *post])
            {
                return None;
            }
            bus.display_clear(*addr, elapsed)?;
            *addr += 16;
            Some(Run {
                cost: 72,
                steps: 9,
                advance: 18,
                ccr: cpu.sr() & 16 | 4,
            })
        }
        // MOVE.B Ds,(An) then three LSR.B #1,Ds / MOVE.B Ds,d16(An).
        [hi, lo, 0xe2, _, _, _, 0, 2, ..]
            if hi & 0xf1 == 0x10 && lo & 0xf8 == 0x80 && left > 44 =>
        {
            let src = lo & 7;
            let addr = cpu.a[(hi >> 1 & 7) as usize];
            for (i, &pair) in code.get(2..20)?.as_chunks::<6>().0.iter().enumerate() {
                if pair != [0xe2, 8 | src, hi + 1, 0x40 | src, 0, 2 * (i as u8 + 1)] {
                    return None;
                }
            }
            let reg = &mut cpu.d[src as usize];
            let bits = *reg as u8;
            bus.display_select(addr, bits, elapsed)?;
            let result = bits >> 3;
            *reg = *reg & !255 | u32::from(result);
            // The final MOVE clears C but leaves X from the third shift.
            Some(Run {
                cost: 56,
                steps: 7,
                advance: 20,
                ccr: u16::from(bits & 4) << 2 | u16::from(result == 0) << 2,
            })
        }
        _ => shift(
            code,
            &mut cpu.d,
            &mut cpu.a,
            bus,
            elapsed,
            deadline,
            Timing::Flat,
        ),
    }
}

pub(super) fn shift(
    code: &[u8],
    d: &mut [u32],
    a: &mut [u32],
    bus: &mut Bus68k<'_>,
    elapsed: u32,
    deadline: u32,
    timing: Timing,
) -> Option<Run> {
    // MOVE.B Ds,(An) / LSR.B #1,Ds / ADDQ.W #2,An / DBRA Dc,-8.
    let &[hi, lo, 0xe2, shift, 0x54, add, 0x51, db, 0xff, 0xf8, ..] = code else {
        return None;
    };
    let src = lo & 7;
    let addr = hi >> 1 & 7;
    let counter = db & 7;
    if hi & 0xf1 != 0x10
        || lo & 0xf8 != 0x80
        || shift != 8 | src
        || add != 0x48 | addr
        || db & 0xf8 != 0xc8
        || counter == src
        || addr == 7
    {
        return None;
    }
    // A DBRA may finish past the deadline only if it started before it.
    let (period, before_branch, terminal) = match timing {
        Timing::Classic => (34, 24, 4),
        Timing::Flat => (24, 16, 0),
    };
    let left = deadline.checked_sub(elapsed)?.checked_sub(before_branch)?;
    let total = (d[counter as usize] & 0xffff) + 1;
    let n = total.min(left.div_ceil(period));
    let bits = d[src as usize] as u8;
    let target = &mut a[addr as usize];
    bus.display_bits(*target, bits, n, elapsed, period)?;
    *target += 2 * n;
    let result = u32::from(bits) >> n;
    let carry = u16::from(bits >> (n - 1) & 1);
    d[src as usize] = d[src as usize] & !255 | result;
    let remaining = &mut d[counter as usize];
    *remaining = *remaining & !65535 | (total - n).wrapping_sub(1) & 65535;
    Some(Run {
        cost: n * period + if n == total { terminal } else { 0 },
        steps: 4 * n,
        advance: if n == total { 10 } else { 0 },
        ccr: (carry * 17) | (u16::from(result == 0) << 2),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus68k::{Io68k, Pins};
    use m68k::{Cpu, Model, Size};

    const MUX: u32 = 0x400000;
    const BASE: u32 = 0x300000;
    const CODE: [u8; 14] = [
        0x12, 0x82, 0xe2, 0x0a, 0x54, 0x49, 0x51, 0xcb, 0xff, 0xf8, 0x4e, 0x71, 0x4e, 0x71,
    ];
    #[derive(Default)]
    struct Display(Vec<(u32, u32, Size, u32)>);

    impl Io68k for Display {
        fn display_ports(&self) -> Option<(u32, u32)> {
            Some((BASE, MUX))
        }
        fn read(&mut self, _: &mut Pins, _: u32, _: Size) -> u32 {
            unreachable!()
        }
        fn write(&mut self, pins: &mut Pins, address: u32, size: Size, value: u32) {
            self.0
                .push((pins.elapsed, address, size, value & size.mask()));
        }
    }

    #[test]
    fn unrolled_outputs_match_interpreter_at_deadlines() {
        let clear = [
            0x42, 0x59, 0x42, 0x59, 0x42, 0x59, 0x42, 0x59, 0x42, 0x59, 0x42, 0x59, 0x42, 0x59,
            0x42, 0x59, 0x42, 0x51,
        ];
        let select = [
            0x12, 0x82, 0xe2, 0x0a, 0x13, 0x42, 0, 2, 0xe2, 0x0a, 0x13, 0x42, 0, 4, 0xe2, 0x0a,
            0x13, 0x42, 0, 6,
        ];
        for (code, addr, last) in [(&clear[..], BASE, 64), (&select[..], MUX + 1, 44)] {
            for bits in 0..=255 {
                for (offset, mutate, left) in [
                    (0, false, last),
                    (0, false, last + 1),
                    (2, false, 100),
                    (0, true, 100),
                ] {
                    let mut code = code.to_vec();
                    if mutate {
                        *code.last_mut().unwrap() ^= 1;
                    }
                    let mut pins = Pins::default();
                    let mut io = Display::default();
                    let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io).rom(0, &code, 0);
                    let mut cpu = Cpu::new(Model::M68040);
                    cpu.a[1] = addr + offset;
                    cpu.d[2] = 0x12345600 | bits;
                    cpu.set_ccr(if bits & 1 == 0 { 31 } else { 0 });
                    let mut reference = cpu.clone();
                    let result = flat(&code, &mut cpu, &mut bus, 7, 7 + left);
                    if offset != 0 || mutate || left <= last {
                        assert!(result.is_none() && io.0.is_empty());
                        assert_eq!((cpu.d, cpu.a), (reference.d, reference.a));
                        continue;
                    }
                    let run = result.unwrap();
                    let writes = std::mem::take(&mut bus.device::<Display>().0);
                    let mut clocks = 0;
                    for _ in 0..run.steps {
                        assert!(clocks < left);
                        bus.pins.elapsed = 7 + clocks;
                        clocks += reference.step(&mut bus);
                    }
                    assert_eq!(writes, io.0);
                    assert_eq!(
                        (run.cost, run.advance, run.ccr, cpu.a, cpu.d),
                        (
                            clocks,
                            reference.pc,
                            reference.sr() & 31,
                            reference.a,
                            reference.d
                        )
                    );
                }
            }
        }
    }

    #[test]
    fn reject_aliasing_wrong_branch_and_partial_output_range_without_writes() {
        let mut pins = Pins::default();
        let mut io = Display::default();
        let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io);
        for (index, value, offset) in [(7, 0xca, 0), (9, 0xfa, 0), (3, 0x0b, 0), (0, 0x12, 2)] {
            let mut code = CODE;
            code[index] = value;
            let mut a = [0; 7];
            a[1] = BASE + offset;
            let mut d = [0; 8];
            d[2] = 0xff;
            d[3] = 7;
            let before = (d, a);
            assert!(shift(&code, &mut d, &mut a, &mut bus, 0, 400, Timing::Flat).is_none());
            assert_eq!(before, (d, a));
        }
        assert!(io.0.is_empty());
    }

    #[test]
    fn shifted_bytes_match_interpreted_writes_flags_and_clocks() {
        for timing in [Timing::Flat, Timing::Classic] {
            for bits in [0u32, 1, 0x80, 0x55, 0xff] {
                for budget in 0..=300 {
                    let mut io = Display::default();
                    let mut pins = Pins::default();
                    let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io).rom(0, &CODE, 0);
                    let mut a = [0; 7];
                    let mut d = [0; 8];
                    a[1] = BASE + (bits & 1);
                    d[2] = 0xab00 | bits;
                    d[3] = 0x4567_0007;
                    let mut old = m68k::m68000::Cpu::new();
                    old.set_prefetch([0x1282, 0xe20a]);
                    old.a = a;
                    old.d = d;
                    let mut new = Cpu::new(Model::M68040);
                    new.a[..7].copy_from_slice(&a);
                    new.d = d;
                    let Some(run) = shift(&CODE, &mut d, &mut a, &mut bus, 7, budget + 7, timing)
                    else {
                        assert!(io.0.is_empty());
                        assert!(
                            budget
                                <= if matches!(timing, Timing::Classic) {
                                    24
                                } else {
                                    16
                                }
                        );
                        continue;
                    };
                    let writes = std::mem::take(&mut bus.device::<Display>().0);
                    let mut clocks = 0;
                    for _ in 0..run.steps {
                        assert!(clocks < budget);
                        bus.pins.elapsed = 7 + clocks;
                        clocks += match timing {
                            Timing::Flat => new.step(&mut bus),
                            Timing::Classic => old.step(&mut bus),
                        };
                    }
                    assert_eq!(run.cost, clocks, "{run:?} with budget {budget}");
                    assert_eq!(writes, io.0);
                    let (pc, data, address, sr) = match timing {
                        Timing::Flat => (new.pc, new.d, &new.a[..7], new.sr()),
                        Timing::Classic => (old.pc, old.d, &old.a[..], old.sr()),
                    };
                    assert_eq!(
                        (run.advance, d, &a[..], run.ccr),
                        (pc, data, address, sr & 31)
                    );
                }
            }
        }
    }
}
