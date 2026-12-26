//! One region of a 68040 board's RAM: its instructions, their flags and their exits.

use super::{ANCHOR, BASE, Board, LAST, compile, cpu};
use crate::jit68k::region::{BANK, TEXT};
use m68k::{Cpu, Model};

/// The number of the bit aliases its destination. Includes the wraparound modulo 32, bit 31 and the
/// overflow of NEG.L.
pub(super) fn bits_and_unary_operations() {
    let mut board = Board::new();
    let ops = [0x0100u16, 0x0140, 0x0180, 0x01c0, 0x08c0, 0x4480, 0x4680];
    for (entry, op) in board.ram.as_chunks_mut::<8>().0.iter_mut().zip(ops) {
        entry[..2].copy_from_slice(&op.to_be_bytes());
        if op == 0x08c0 {
            entry[2..4].copy_from_slice(&63u16.to_be_bytes());
        }
    }
    let mut bus = board.ram_only();
    let region = compile(&bus, None);
    for pc in (0..ops.len() as u32 * 8).step_by(8) {
        for input in [0, 1, 31, 32, 0x80000000, 0x8000001f, 0xffffffff] {
            let mut cpu = Cpu::new(Model::M68040);
            cpu.pc = BASE + pc;
            cpu.d[0] = input;
            cpu.set_ccr(0x1f);
            assert_eq!(region.enter(&mut cpu, &mut bus, pc, 1).1, 1);
        }
    }
}

/// A real ROM mapping also enables straight-line grouping: a deadline, and a write in the middle
/// of the block that the text guard rejects.
/// MOVEQ #1,D0 / ADDQ.L #1,D0 / MOVE.B D0,(A0) / unsupported.
pub(super) fn grouped_instructions() {
    let mut board = Board::new();
    let mut bus = board.bus();
    bus.ram[..6].copy_from_slice(&[0x70, 1, 0x52, 0x80, 0x10, 0x80]);
    let region = compile(&bus, None);
    for (left, offset, expected) in [(8, TEXT, (0, 0)), (9, 4, (8, 2)), (9, TEXT, (16, 3))] {
        let mut cpu = Cpu::new(Model::M68040);
        cpu.pc = BASE;
        cpu.a[0] = BASE + offset as u32;
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, left), expected);
    }
    assert_eq!(bus.ram[TEXT], 2);
}

/// MOVE.L 4(A6),8(A5) / MOVEA.L D0,A5. The latter must leave native code before it changes the
/// guarded base of the data.
pub(super) fn the_guarded_data_base() {
    let mut board = Board::new();
    let mut bus = board.bus();
    bus.ram[..8].copy_from_slice(&[0x2b, 0x6e, 0, 4, 0, 8, 0x2a, 0x40]);
    let region = compile(&bus, Some(ANCHOR));
    for (a5, a6, steps) in [
        (ANCHOR, BASE + 0x4000, 1),
        (ANCHOR + 4, BASE + 0x4000, 0),
        (ANCHOR, BASE + 0x2000, 0),
        (ANCHOR, BASE + 0x4002, 0),
        (ANCHOR, BASE + 0x6000, 0),
    ] {
        let mut cpu = Cpu::new(Model::M68040);
        cpu.pc = BASE;
        cpu.a[5] = a5;
        cpu.a[6] = a6;
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, 100).1, steps);
        assert_eq!(cpu.a[5], a5);
    }
}

/// MOVEQ #-1,D0 / MOVE.B (A1,D2.W),D1 / TST.B (A2,D2.W). Two probes must rejoin their own loads.
/// An unmapped byte refunds the remaining clocks and preserves the previous instruction's flags.
pub(super) fn indexed_probes() {
    let mut board = Board::new();
    let mut bus = board.bus();
    bus.ram[..10].copy_from_slice(&[0x70, 0xff, 0x12, 0x31, 0x20, 0, 0x4a, 0x32, 0x20, 0]);
    bus.ram[BANK - 1] = 0x80;
    let region = compile(&bus, Some(ANCHOR));
    for (a, b, steps, value, flags) in [
        (LAST, 0x1ffff, 3, 0x80, 4),
        (0, LAST, 3, 0, 8),
        (0x1ffff, LAST + 1, 2, 0, 4),
        (0x20000, LAST, 1, 0x55, 8),
    ] {
        let mut cpu = cpu(0);
        cpu.a[1] = a + 1;
        cpu.a[2] = b + 1;
        cpu.d[1] = 0x1234_5655;
        cpu.d[2] = 0xffff;
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, 100).1, steps);
        assert_eq!(cpu.d[1], 0x1234_5600 | value);
        assert_eq!(cpu.ccr() & 15, flags);
    }
}

/// MOVEQ #mask,D1 / AND D0,D1, whose independent entry at AND uses the actual D1, with both widths
/// of partial registers. Then ADD.W and SUB.B followed by a guarded load, or by a copy with two
/// guards whose failing store can see V after the load.
pub(super) fn masks_and_guarded_arithmetic() {
    let mut board = Board::new();
    let mut bus = board.bus();
    bus.ram[BANK - 1] = 0x80;
    let mut at = 0;
    for mask in [0, 0x10, 0x7f, 0x80, 0x88, 0xff] {
        for src in [0, 0x40, 0x80, 0x11] {
            bus.ram[at..at + 4].copy_from_slice(&[0x72, mask, 0xc2, src]);
            at += 6;
        }
    }
    let masks = at as u32;
    // ADD.W and SUB.B followed by a guarded load or a two-guard
    // memory copy. A failing store can see V after the source load.
    for op in [0xd240u16, 0x9200] {
        for next in [0x1411u16, 0x1491] {
            bus.ram[at..at + 2].copy_from_slice(&op.to_be_bytes());
            bus.ram[at + 2..at + 4].copy_from_slice(&next.to_be_bytes());
            at += 6;
        }
    }
    let region = compile(&bus, Some(ANCHOR));
    for pc in (0..at as u32).step_by(6) {
        for value in [0, 1, 0x7f, 0x80, 0x7fff, 0x8000, 0xffff] {
            for (load, store) in [
                (LAST, BASE + 0x4400),
                (LAST + 1, BASE + 0x4400),
                (LAST, BASE),
            ] {
                let mut cpu = cpu(pc);
                cpu.a[1] = load;
                cpu.a[2] = store;
                cpu.d[0] = if pc < masks { 0xabcd0000 | value } else { 1 };
                cpu.d[1] = 0x56780000 | value;
                cpu.set_ccr(0x1f);
                let reads = bus.ram[pc as usize + 3] & 63 == 0x11;
                let writes = bus.ram[pc as usize + 3] == 0x91;
                let miss = (reads && load > LAST) || (writes && store == BASE);
                let mut direct = cpu.clone();
                assert_eq!(
                    region.enter(&mut cpu, &mut bus, pc, 100).1,
                    if miss { 1 } else { 2 }
                );
                if pc < masks && !reads {
                    direct.pc += 2;
                    assert_eq!(region.enter(&mut direct, &mut bus, pc + 2, 100).1, 1);
                }
            }
        }
    }
}

/// Signed immediates on both sides of the limit of an RV32 encoding. Each entry ends at an
/// unsupported instruction, so that every flag is seen, with the original X after a compare.
pub(super) fn signed_literals() {
    let mut board = Board::new();
    let mut bus = board.bus();
    let mut at = 0;
    for op in [0x0400u16, 0x0600, 0x0c00, 0x0440, 0x0640, 0x0c40] {
        for value in [0x7fu16, 0x80, 0xff, 0x7ff, 0x800, 0xf800, 0xf801, 0xffff] {
            bus.ram[at..at + 2].copy_from_slice(&op.to_be_bytes());
            bus.ram[at + 2..at + 4].copy_from_slice(&value.to_be_bytes());
            bus.ram[at + 4..at + 6].fill(0xff);
            at += 6;
        }
    }
    let long_start = at;
    for op in [0x0480u16, 0x0680, 0x0c80] {
        for value in [-2049i32, -2048, -2047, -1, 0, 1, 2047, 2048, i32::MIN] {
            bus.ram[at..at + 2].copy_from_slice(&op.to_be_bytes());
            bus.ram[at + 2..at + 6].copy_from_slice(&value.to_be_bytes());
            bus.ram[at + 6..at + 8].fill(0xff);
            at += 8;
        }
    }
    let region = compile(&bus, Some(ANCHOR));
    for pc in (long_start as u32..at as u32).step_by(8) {
        for input in [0, 1, 0xffffffff, 0x7fffffff, 0x80000000] {
            let mut cpu = cpu(pc);
            cpu.d[0] = input;
            cpu.set_ccr(0x1f);
            assert_eq!(region.enter(&mut cpu, &mut bus, pc, 100), (12, 1));
        }
    }
    for pc in (0..long_start as u32).step_by(6) {
        for input in [0, 1, 0x7f, 0x80, 0xff, 0x7fff, 0x8000, 0xffff] {
            let mut cpu = cpu(pc);
            cpu.d[0] = 0xabcd0000 | input;
            cpu.set_ccr((input & 31) as u16);
            assert_eq!(region.enter(&mut cpu, &mut bus, pc, 100), (8, 1));
        }
    }
}

/// MOVE.W and MOVE.L (A0)+,(A1)+. A rejected destination must leave both address registers and the
/// condition codes untouched.
pub(super) fn moves_between_pointers() {
    let mut board = Board::new();
    let mut bus = board.bus();
    for op in [0x32u8, 0x22] {
        bus.ram[..2].copy_from_slice(&[op, 0xd8]);
        let region = compile(&bus, Some(ANCHOR));
        for value in [0u32, 0x80000001, 0x7fffffff, 0x00008000] {
            for dest in [4, 0x4400, 0x4404] {
                bus.ram[0x4400..0x4404].copy_from_slice(&value.to_be_bytes());
                let mut cpu = cpu(0);
                cpu.a[0] = BASE + 0x4400;
                cpu.a[1] = BASE + dest;
                cpu.set_ccr(0x1f);
                let expected = if dest == 4 { (0, 0) } else { (12, 1) };
                assert_eq!(region.enter(&mut cpu, &mut bus, 0, 100), expected);
            }
        }
    }
}

/// MOVE.W, ADD.W and SUB.W from both ends of the A5 data page: carry, borrow, the high half and the
/// independent entries.
pub(super) fn word_sums() {
    let mut board = Board::new();
    let mut bus = board.bus();
    bus.ram[..14].copy_from_slice(&[
        0x34, 0x2d, 0xff, 0, 0xd4, 0x6d, 0, 2, 0x94, 0x6d, 0x0e, 0xfe, 0xff, 0xff,
    ]);
    let region = compile(&bus, Some(ANCHOR));
    for (a, b, c) in [(0xffffu16, 1u16, 1u16), (0x7fff, 1, 0x8001), (0, 0, 0)] {
        for (off, value) in [(0x5000, a), (0x5102, b), (0x5ffe, c)] {
            bus.ram[off..off + 2].copy_from_slice(&value.to_be_bytes());
        }
        for (pc, left, steps) in [(0, 35, 0), (0, 36, 3), (4, 24, 2), (8, 12, 1)] {
            let mut cpu = cpu(pc);
            cpu.d[2] = 0xdead_beef;
            cpu.set_ccr(0x1f);
            assert_eq!(
                region.enter(&mut cpu, &mut bus, pc, left),
                (12 * steps, steps)
            );
            assert_eq!(cpu.d[2] >> 16, 0xdead);
        }
    }
}

/// MOVEQ #1,D2 / two MOVE.L (A0)+,(A1)+ / DBRA D2,back. Two laps cost 68 clocks, and the last DBRA
/// must start before the deadline. Includes a forward overlap, a write to the text and both ends
/// of the bank.
pub(super) fn a_counted_copy() {
    let mut board = Board::new();
    let mut bus = board.bus();
    bus.ram[..12].copy_from_slice(&[
        0x74, 1, 0x22, 0xd8, 0x22, 0xd8, 0x51, 0xca, 0xff, 0xfa, 0xff, 0xff,
    ]);
    let region = compile(&bus, Some(ANCHOR));
    for (src, dst, left, expected) in [
        (0x4400, 0x4404, 60, (0, 0)),
        (0x4400, 0x4404, 61, (68, 7)),
        (0x4404, 0x4400, 68, (68, 7)),
        (0x4400, 0x7ff0, 100, (68, 7)),
        (0x4400, 0x7ff4, 100, (0, 0)),
        (0x7ff4, 0x4400, 100, (0, 0)),
        (0x4402, 0x4400, 100, (0, 0)),
        (0x4400, 0x3ffc, 100, (0, 0)),
    ] {
        for (i, b) in bus.ram[0x4400..0x4420].iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(73);
        }
        let mut cpu = cpu(0);
        cpu.a[0] = BASE + src;
        cpu.a[1] = BASE + dst;
        cpu.d[2] = 0xdead_beef;
        cpu.set_ccr(0x1f);
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, left), expected);
    }
}

/// CMP, CMPA, CMPI and TST followed by every conditional branch. Both paths stop at an unsupported
/// instruction, so that the PC and every flag are compared. Also enters Bcc without its producer.
pub(super) fn compare_and_branch() {
    let mut board = Board::new();
    let mut bus = board.bus();
    let mut at = 0;
    for op in [
        0xb001u16, 0xb041, 0xb081, 0xb03c, 0xb0c1, 0x0c00, 0x0c40, 0x4a00, 0xb05e,
    ] {
        for cc in 2..16 {
            let slot = &mut bus.ram[at..at + 12];
            slot.fill(0xff);
            slot[..2].copy_from_slice(&op.to_be_bytes());
            let pos = if matches!(op, 0xb03c | 0x0c00 | 0x0c40) {
                slot[2..4].copy_from_slice(&[0, 0x80]);
                4
            } else {
                2
            };
            slot[pos..pos + 2].copy_from_slice(&[0x60 | cc, 2]);
            at += 12;
        }
    }
    let region = compile(&bus, Some(ANCHOR));
    for start in (0..at).step_by(12) {
        let bcc = if bus.ram[start + 2] == 0 { 4 } else { 2 };
        for (lhs, rhs) in [
            (0, 0),
            (0x80, 0x7f),
            (0x7fff, 0x8000),
            (0x80000000, 1),
            (0x7fffffff, u32::MAX),
            (u32::MAX, 0),
        ] {
            for offset in [0, bcc] {
                let pc = (start + offset) as u32;
                let mut cpu = cpu(pc);
                cpu.a[6] = BASE + 0x4000;
                cpu.a[0] = lhs;
                cpu.d[0] = lhs;
                cpu.d[1] = rhs;
                cpu.set_ccr(0x1f);
                let steps = region.enter(&mut cpu, &mut bus, pc, 100).1;
                assert_eq!(steps, if offset == 0 { 2 } else { 1 }, "pc={pc:x}");
            }
        }
    }
}

/// Several batches of cold exits: TST.B (A1) / BEQ.S back falls through on a nonzero byte, and every
/// 32nd slot jumps over data. A deadline at each slot, and on both sides of each jump.
pub(super) fn batches_of_guards() {
    let mut board = Board::new();
    let mut bus = board.bus();
    for (i, slot) in bus.ram[..1024]
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        *slot = if i % 32 == 31 {
            [0x60, 2, 0xff, 0xff]
        } else {
            [0x4a, 0x11, 0x67, 0xfc]
        };
    }
    bus.ram[TEXT] = 1;
    let region = compile(&bus, Some(ANCHOR));
    for count in 0..=256 {
        let mut cpu = Cpu::new(Model::M68040);
        cpu.pc = BASE;
        cpu.a[1] = BASE + TEXT as u32;
        cpu.a[5] = ANCHOR;
        let clocks = 12 * count - 8 * (count / 32);
        let steps = 2 * count - count / 32;
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, clocks), (clocks, steps));
        assert_eq!(cpu.pc, BASE + 4 * count);
    }
}

/// ADD.W or SUB.W D0,D1 followed by DBRA D2. Both sides of the end of a lap, with the high words and
/// the final X. The last two variants alias the counter or the source.
pub(super) fn counted_sums() {
    let mut board = Board::new();
    let mut bus = board.bus();
    for op in [0xd240_u16, 0x9240, 0xd242, 0xd241] {
        bus.ram[..2].copy_from_slice(&op.to_be_bytes());
        bus.ram[2..8].copy_from_slice(&[0x51, 0xca, 0xff, 0xfc, 0xff, 0xff]);
        let region = compile(&bus, Some(ANCHOR));
        for count in [0, 1, 7, 0xffff] {
            for left in [3, 4, 5, 12, 15, 16, 17, 100, 1024] {
                let mut cpu = cpu(0);
                cpu.d[..3].copy_from_slice(&[0xffff_8001, 0x1234_7ffe, 0xabcd_0000 | count]);
                let (_, steps) = region.enter(&mut cpu, &mut bus, 0, left);
                if left >= 12 {
                    assert!(steps >= 2);
                }
            }
        }
    }
}

/// MOVEA.L D0,A6 / MOVE.B 4(A6),D1 must check the new frame.
pub(super) fn a_frame_reload() {
    let mut board = Board::new();
    let mut bus = board.bus();
    bus.ram[..8].copy_from_slice(&[0x2c, 0x40, 0x12, 0x2e, 0, 4, 0xff, 0xff]);
    let region = compile(&bus, Some(ANCHOR));
    for (old, new, n) in [(0x4100, 0x100, 1), (0x100, 0x4100, 2)] {
        let mut cpu = cpu(0);
        cpu.a[6] = BASE + old;
        cpu.d[0] = BASE + new;
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, 100).1, n);
    }
}

/// BTST #31,D0 / BTST D2,D1 / BMI.S +2. The two tests replace Z and neither N, carry nor overflow.
pub(super) fn bit_test_flags() {
    let mut board = Board::new();
    let mut bus = board.bus();
    bus.ram[..12].copy_from_slice(&[
        0x08, 0x00, 0, 31, 0x05, 0x01, 0x6b, 0x02, 0xff, 0xff, 0xff, 0xff,
    ]);
    let region = compile(&bus, Some(ANCHOR));
    for flags in 0..32 {
        let mut cpu = cpu(0);
        cpu.d[0] = 0x8000_0000;
        cpu.d[1] = u32::from(flags & 1);
        cpu.d[2] = 0;
        cpu.set_ccr(flags);
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, 100).1, 3);
        assert_eq!(cpu.pc, BASE + if flags & 8 == 0 { 8 } else { 10 });
        assert_eq!(u16::from(cpu.ccr()), (flags & !4) | ((!flags & 1) << 2));
    }
}
