//! The code of the Fidelity 68040 search, which is laid out along the path that its profile
//! predicts. The layout goes by the addresses of that program, so that these cases sit there too.

use super::{Board, compile};
use crate::jit68k::TraceMode;
use crate::jit68k::region::{BANK, TEXT};
use m68k::{Cpu, Model};

/// Where that program copies its search, and the A5 that it runs with.
const CODE: u32 = 0x101_8000;
const A5: u32 = CODE + 0x4ce0;

/// The layouts whose blocks follow the profile, those that also pair their guards, and those that
/// also link their indirect jumps.
const FORMED: [TraceMode; 12] = [
    TraceMode::Budget,
    TraceMode::Reuse,
    TraceMode::WideBudget,
    TraceMode::Pairs,
    TraceMode::Mono,
    TraceMode::Multi,
    TraceMode::Split,
    TraceMode::Islands,
    TraceMode::Cluster,
    TraceMode::Fanout,
    TraceMode::Delayed,
    TraceMode::Fused,
];
const PAIRED: [TraceMode; 9] = [
    TraceMode::Pairs,
    TraceMode::Mono,
    TraceMode::Multi,
    TraceMode::Split,
    TraceMode::Islands,
    TraceMode::Cluster,
    TraceMode::Fanout,
    TraceMode::Delayed,
    TraceMode::Fused,
];
const LINKED: [TraceMode; 6] = [
    TraceMode::Mono,
    TraceMode::Multi,
    TraceMode::Split,
    TraceMode::Islands,
    TraceMode::Cluster,
    TraceMode::Fanout,
];

/// Whether the current layout is one of `modes`. A bench can choose an older one.
fn placed(modes: &[TraceMode]) -> bool {
    modes.contains(&TraceMode::current().placement())
}

fn cpu(pc: u32) -> Cpu {
    let mut cpu = Cpu::new(Model::M68040);
    cpu.pc = CODE + pc;
    cpu.a[5] = A5;
    cpu
}

/// At an entry of the profile: both directions of the prediction, a rejected read and every partial
/// budget. The replay also checks the deferred flags on each side exit.
pub(super) fn the_exits_of_a_trace() {
    let mut board = Board::at(CODE);
    let mut bus = board.bus();
    const START: usize = 0x18cc;
    bus.ram[START..START + 14].copy_from_slice(&[
        0x4a, 0, 0x66, 12, // TST.B D0 / BNE.S out
        0x4a, 1, 0x67, 4, // TST.B D1 / BEQ.S load
        0x74, 7, 0xff, 0xff, // MOVEQ #7,D2 / unsupported
        0x14, 0x11, // load: MOVE.B (A1),D2
    ]);
    let region = compile(&bus, Some(A5));
    let in_place = matches!(
        TraceMode::current(),
        TraceMode::Strict | TraceMode::Linear | TraceMode::InPlace
    );
    for (d0, d1, addr, cost, n) in [
        (0, 0, CODE + 0x4000, 24, 5),
        (0, 0, CODE + 0x8000, 16, 4),
        (1, 0, 0, 8, 2),
        (0, 1, 0, 20, 5),
    ] {
        for left in 0..=32 {
            let mut cpu = cpu(START as u32);
            cpu.a[1] = addr;
            cpu.d[0] = d0;
            cpu.d[1] = d1;
            cpu.set_ccr(0x1f);
            let got = region.enter(&mut cpu, &mut bus, START as u32, left);
            let expected = if left >= cost {
                (cost, n)
            } else if in_place && (12..16).contains(&left) {
                // The second TST is now an interior PC. The fallback
                // reaches its standalone entry, so four more clocks
                // execute TST alone and leave BEQ pending.
                assert_eq!(cpu.pc, CODE + START as u32 + 6);
                (12, 3)
            } else {
                (left / 8 * 8, left / 8 * 2)
            };
            assert_eq!(got, expected, "trace {d0} {d1} {addr:x} {left}");
        }
    }
}

/// The indexed scans at the heads of ordered blocks, with other masks, displacements and exits than
/// the profile's. The replay of every prefix checks X, the CCR and the high bytes.
pub(super) fn indexed_scans() {
    if !placed(&FORMED) {
        return;
    }
    let mut board = Board::at(CODE);
    let mut bus = board.bus();
    const SCAN: usize = 0x34f8;
    let words: [u16; 19] = [
        0x1818, 0x672c, 0xd604, 0x7a88, 0xca43, 0x66f4, 0x7ac0, 0xca35, 0x3000, 0x6602, 0x524a,
        0x1834, 0x30fc, 0x6704, 0xffff, 0xffff, 0x1834, 0x3004, 0x6704,
    ];
    for (dst, op) in bus.ram[SCAN..].as_chunks_mut::<2>().0.iter_mut().zip(words) {
        dst.copy_from_slice(&op.to_be_bytes());
    }
    let region = compile(&bus, Some(A5));
    for (index, delta, mask, first, second, cost, count) in [
        (0, 0, 0, 0, 0, 12, 2),           // end marker
        (0x77, 1, 0, 0, 0, 40, 8),        // invalid, then end marker
        (0x8000, 1, 0, 0, 0, 40, 8),      // nonzero upper byte of D3.W
        (0xff, 1, 0, 0x80, 0, 68, 12),    // carry and first probe hit
        (0x76, 1, 0x80, 0, 0x80, 80, 13), // largest index
        (0, 1, 0, 0, 0, 84, 14),          // both probes miss
    ] {
        bus.ram[0x4100] = delta;
        bus.ram[0x4101] = 0;
        let square = (index + u32::from(delta)) & 0x77;
        bus.ram[0x4ce0 + square as usize] = mask;
        bus.ram[0x5000 + square as usize] = first;
        bus.ram[0x5008 + square as usize] = second;
        for left in 0..=88 {
            let mut cpu = cpu(SCAN as u32);
            cpu.a[0] = CODE + 0x4100;
            cpu.a[2] = 0xffff;
            cpu.a[4] = CODE + 0x5004;
            cpu.d[3] = 0xbabe_0000 | index;
            cpu.d[4] = 0xabcd_1234;
            cpu.set_ccr(0x1f);
            let got = region.enter(&mut cpu, &mut bus, SCAN as u32, left);
            assert!(got.0 <= left);
            if left == 88 {
                assert_eq!(got, (cost, count));
            }
        }
    }
}

/// The second address of a probe is outside the RAM. Probe retries the first operation on its own and
/// takes the nonzero exit. The older paired check hands both instructions to the interpreter.
pub(super) fn a_probe_at_the_end_of_the_ram() {
    if !placed(&FORMED) {
        return;
    }
    let mut board = Board::at(CODE);
    let mut bus = board.bus();
    const SCAN: usize = 0x34f8;
    const PROBE: usize = SCAN + 22;
    let words: [u16; 19] = [
        0x1818, 0x672c, 0xd604, 0x7a88, 0xca43, 0x66f4, 0x7ac0, 0xca35, 0x3000, 0x6602, 0x524a,
        0x1834, 0x30fc, 0x6704, 0xffff, 0xffff, 0x1834, 0x3004, 0x6704,
    ];
    for (dst, op) in bus.ram[SCAN..].as_chunks_mut::<2>().0.iter_mut().zip(words) {
        dst.copy_from_slice(&op.to_be_bytes());
    }
    let region = compile(&bus, Some(A5));
    bus.ram[0x7fff] = 0x81;
    let mut cpu = cpu(PROBE as u32);
    cpu.a[4] = CODE + 0x8003;
    let got = region.enter(&mut cpu, &mut bus, PROBE as u32, 32);
    match TraceMode::current() {
        TraceMode::Walk | TraceMode::Probe => assert_eq!(got, (16, 2)),
        mode if mode.forward() => assert_eq!(got, (16, 2)),
        TraceMode::Sink | TraceMode::Scan => assert_eq!(got, (0, 0)),
        _ => assert!(matches!(got, (0, 0) | (16, 2))),
    }
}

/// A predicted fallthrough reaches DBRA, and the taken BEQ must refund all eight clocks. A direct
/// arrival can start a DBRA with a single clock left.
pub(super) fn counted_branches() {
    if !placed(&FORMED) {
        return;
    }
    let mut board = Board::at(CODE);
    let mut bus = board.bus();
    let start = 0x2e9c;
    bus.ram[start..start + 6].copy_from_slice(&[
        0x67, 6, 0x51, 0xce, 0xff, 0xfc, // BEQ out / DBRA D6,start
    ]);
    let solo = 0x1a9e;
    bus.ram[solo..solo + 4].copy_from_slice(&[0x51, 0xce, 0, 4]);
    // Five consecutive profiled blocks, 37 four-clock instructions.
    // Each branch can leave before the remaining debits apply.
    for word in bus.ram[0xa52..0xa9c].as_chunks_mut::<2>().0 {
        word.copy_from_slice(&[0x4a, 0]); // TST.B D0
    }
    for end in [0xa6e, 0xa86, 0xa90, 0xa96, 0xa9c] {
        bus.ram[end - 2..end].copy_from_slice(&[0x66, (0xaaa - end) as u8]);
    }
    let region = compile(&bus, Some(A5));
    for pc in [start, start + 2, solo] {
        for count in [0, 0x8000_0000, 0xffff_0001, 0x0123_ffff] {
            for zero in [false, true] {
                for left in 0..=32 {
                    let mut cpu = cpu(pc as u32);
                    cpu.d[6] = count;
                    cpu.set_ccr(if zero { 0x1f } else { 0x1b });
                    let got = region.enter(&mut cpu, &mut bus, pc as u32, left);
                    assert_eq!(cpu.d[6] >> 16, count >> 16);
                    if pc == start && zero && left >= 4 {
                        assert_eq!(got, (4, 1));
                    } else if (pc == solo && left != 0)
                        || (pc == start + 2 && (1..=8).contains(&left))
                    {
                        assert_eq!(got, (8, 1));
                    }
                }
            }
        }
    }
    for left in 0..=152 {
        for first in [0, 1] {
            let mut cpu = cpu(0xa52);
            cpu.d[0] = first;
            let got = region.enter(&mut cpu, &mut bus, 0xa52, left);
            assert!(got.0 <= left);
            if left >= 148 {
                assert_eq!(got, if first == 0 { (148, 37) } else { (56, 14) });
            }
        }
    }
}

/// The first two reads share an address. The postincrement must invalidate that proof before the
/// third.
pub(super) fn a_shared_budget() {
    if !placed(&FORMED) {
        return;
    }
    let mut board = Board::at(CODE);
    let mut bus = board.bus();
    let start = 0x3ba;
    bus.ram[start..start + 12].copy_from_slice(&[
        0x4a, 0x11, 0x66, 16, // TST.B (A1) / BNE.S out
        0x4a, 0x19, 0x66, 12, // TST.B (A1)+ / BNE.S out
        0x4a, 0x11, 0x66, 8, // TST.B (A1) / BNE.S out
    ]);
    let region = compile(&bus, Some(A5));
    for entry in 0..3 {
        let pc = start as u32 + 4 * entry;
        for (offset, value) in [(0x4000, 0), (0x4000, 1), (0x7fff, 0)] {
            bus.ram[0x4001] = 0;
            bus.ram[offset] = value;
            let available = if value != 0 {
                1
            } else if offset == 0x7fff && entry < 2 {
                2 - entry
            } else {
                3 - entry
            };
            for left in 0..=40 {
                let mut cpu = cpu(pc);
                cpu.a[1] = CODE + offset as u32;
                cpu.set_ccr(0x1f);
                let n = available.min(left / 12);
                let got = region.enter(&mut cpu, &mut bus, pc, left);
                assert_eq!(got, (12 * n, 2 * n), "{entry} {offset:x} {value} {left}");
                let dest = if value != 0 && n > 0 {
                    start as u32 + 20
                } else {
                    pc + 4 * n
                };
                assert_eq!(cpu.pc, CODE + dest);
            }
        }
    }
}

/// Both branches can observe the low byte of D3. The second read must never happen when the first
/// branch is taken.
pub(super) fn indexed_bytes() {
    if !placed(&PAIRED) {
        return;
    }
    let mut board = Board::at(CODE);
    let mut bus = board.bus();
    let at = 0xcb0;
    bus.ram[at..at + 12].copy_from_slice(&[
        0x16, 0x31, 0x10, 0, 0x66, 10, // MOVE.B (A1,D1.W),D3 / BNE.S out
        0x16, 0x31, 0x10, 8, 0x66, 4, // MOVE.B 8(A1,D1.W),D3 / BNE.S out
    ]);
    let region = compile(&bus, Some(A5));
    let paired = TraceMode::current() != TraceMode::Delayed;
    for (offset, value) in [(0x4100, 0x83), (0x7ff7, 0), (0x7ff8, 0)] {
        bus.ram[offset] = value;
        if offset + 8 < BANK {
            bus.ram[offset + 8] = 0x72;
        }
        for left in 0..=36 {
            let mut cpu = cpu(at as u32);
            cpu.a[1] = CODE + offset as u32 + 3;
            cpu.d[1] = 0x1234_fffd;
            cpu.d[3] = 0xdead_beef;
            cpu.set_ccr(0x1f);
            let got = region.enter(&mut cpu, &mut bus, at as u32, left);
            let (steps, byte) = if left < 16 || paired && left >= 32 && offset == 0x7ff8 {
                (0, 0xef)
            } else if left < 32 || value != 0 || offset == 0x7ff8 {
                (2, u32::from(value))
            } else {
                (4, 0x72)
            };
            assert_eq!(got, (8 * steps, steps), "at {offset:x}, left {left}");
            assert_eq!(cpu.d[3], 0xdead_be00 | byte);
        }
    }
}

/// Every destination ends with an unsupported opcode: each predicted edge, an ordinary miss and
/// rejected targets.
pub(super) fn indirect_links() {
    if !placed(&LINKED) {
        return;
    }
    let mut board = Board::at(CODE);
    let mut bus = board.bus();
    for entry in [0x0692, 0x108c] {
        bus.ram[entry..entry + 2].copy_from_slice(&[0x4e, 0x75]); // RTS
    }
    bus.ram[0x0f14..0x0f16].copy_from_slice(&[0x4e, 0xd1]); // JMP (A1)
    bus.ram[0x174c..0x174e].copy_from_slice(&[0x4e, 0xd1]); // JMP (A1)
    bus.ram[0x0d6a..0x0d6e].copy_from_slice(&[0x70, 1, 0x4e, 0x75]); // MOVEQ / RTS
    let region = compile(&bus, Some(A5));
    for (pc, targets) in [
        (0x0692, &[0x02c6][..]),
        (0x108c, &[0x0e90, 0x0ea0, 0x100e]),
        (0x174c, &[0x0292]),
        (0x0f14, &[0x1500, 0x15a8, 0x1294, 0x12c0, 0x1324, 0x130e]),
    ] {
        let pop = matches!(pc, 0x0692 | 0x108c);
        let cost = if pop { 8 } else { 4 };
        for &dest in targets
            .iter()
            .chain(&[0x1200, targets[0] + 1, targets[0] + 0x10000])
        {
            let target = CODE + dest;
            for sp in [0x4000, 0x4002, 0x7ffc, 0x8000] {
                if sp < BANK {
                    bus.ram[sp..sp + 4].copy_from_slice(&target.to_be_bytes());
                }
                for left in [cost - 1, cost, 100] {
                    let mut cpu = cpu(pc);
                    cpu.a[1] = target;
                    cpu.a[7] = CODE + sp as u32;
                    cpu.set_ccr(0x1f);
                    let valid =
                        dest < TEXT as u32 && dest & 1 == 0 && (!pop || sp < BANK && sp & 3 == 0);
                    let n = u32::from(valid && left >= cost);
                    let got = region.enter(&mut cpu, &mut bus, pc, left);
                    assert_eq!(got, (cost * n, n), "{pc:x} {target:x} {sp:x} {left}");
                    assert_eq!(cpu.pc, if n == 1 { target } else { CODE + pc });
                    assert_eq!(cpu.a[7], CODE + sp as u32 + 4 * n * u32::from(pop));
                    assert_eq!(u16::from(cpu.ccr()), 0x1f);
                }
            }
        }
    }
}

/// A cold retry at the RTS must preserve the MOVEQ before it, and refund the return alone if its
/// validation fails. MOVEQ / RTS.
pub(super) fn a_cold_return() {
    if !placed(&LINKED) {
        return;
    }
    let mut board = Board::at(CODE);
    let mut bus = board.bus();
    bus.ram[0x0d6a..0x0d6e].copy_from_slice(&[0x70, 1, 0x4e, 0x75]); // MOVEQ / RTS
    let region = compile(&bus, Some(A5));
    for dest in [0x02ca, 0x1200, 0x1201] {
        let target = CODE + dest;
        bus.ram[0x4000..0x4004].copy_from_slice(&target.to_be_bytes());
        let mut cpu = cpu(0x0d6a);
        cpu.a[7] = CODE + 0x4000;
        cpu.set_ccr(0x1f);
        let got = region.enter(&mut cpu, &mut bus, 0x0d6a, 12);
        let valid = dest & 1 == 0;
        assert_eq!(got, if valid { (12, 2) } else { (4, 1) });
        assert_eq!(cpu.d[0], 1);
        assert_eq!(u16::from(cpu.ccr()), 0x10);
        assert_eq!(cpu.pc, if valid { target } else { CODE + 0x0d6c });
        assert_eq!(cpu.a[7], CODE + 0x4000 + 4 * u32::from(valid));
    }
}
