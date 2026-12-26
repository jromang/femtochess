//! The translated blocks against the interpreter.
use super::{BASE, START, TEXT};
use crate::cpu::sparclite::{Core, Port, RAM, ROM, SIZE};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Pins;
impl Port for Pins {
    fn input(&self) -> u32 {
        0
    }
    fn output(&mut self, _: u32) {}
    fn pins(&self) -> (u32, u32) {
        (0, 0)
    }
    fn finish(&mut self, _: u32, _: u32, _: u32) {
        unreachable!()
    }
}
/// Where each kind of case is in the program.
struct Places {
    branches: usize,
    windows: usize,
    slot: usize,
}

fn program() -> (Vec<u32>, Places) {
    let mut words = Vec::new();
    for op in [10, 11, 26, 27, 40, 44, 48] {
        for d in [0, 3, 7, 8, 21, 22] {
            for (a, b) in [(7, 8), (21, 22), (8, 8), (0, 21), (21, 0x3fff)] {
                words.push(0x80000000 | d << 25 | op << 19 | a << 14 | b);
            }
        }
    }
    let branches = words.len();
    for k in [-2048i32, -2047, -1, 0, 1, 2047, 2048] {
        for cond in [1, 3, 5, 7, 9, 11, 13, 15] {
            for (annul, slot) in [
                (0, 0x01000000),
                (1, 0x01000000),
                (1, 0x90a2_2001),
                (0, 0x9002_2001),
            ] {
                // SUBcc %o0, k, %o0. The branch skips a cold exit.
                words.extend([
                    0x90a2_2000 | (k as u32 & 0x1fff),
                    annul << 29 | cond << 25 | 0x0080_0003,
                    slot,
                    0,
                    0,
                ]);
            }
        }
    }
    let windows = words.len();
    // Update %g6 inside the chain, then touch both ends of the window.
    for op in [0, 1, 2, 4, 5, 6, 9, 10] {
        let size = match op & 3 {
            0 => 4,
            1 => 1,
            _ => 2,
        };
        for displacement in [-4096i32, -size] {
            words.extend([
                0x8c01_a004, // add %g6, 4, %g6
                0xc000_2000 | 8 << 25 | op << 19 | 6 << 14 | (displacement as u32 & 8191),
                0,
            ]);
        }
    }
    let slot = words.len();
    // The target stays live across the first LDUB. The second LDUB
    // executes at the indirect destination with the RAM tag restored.
    words.extend([0x81c2_0000, 0xd208_6000, 0, 0xd408_6001, 0]);
    let places = Places {
        branches,
        windows,
        slot,
    };
    (words, places)
}

/// Check aliased and spilled operands and all three multiplier timings.
/// Check fused branches, annulled slots and record window boundaries.
pub fn check_arithmetic() -> usize {
    let (words, places) = program();
    let mut core = Core::new(&vec![0; ROM], Pins);
    let offset = 0x28000 / 4;
    std::sync::Arc::make_mut(&mut core.rom)[offset..offset + words.len()].copy_from_slice(&words);
    core.ram[START..START + words.len()].copy_from_slice(&words);
    check_operands(&mut core, &words[..places.branches])
        + check_branches(&mut core, places.branches..places.windows)
        + check_windows(&mut core, places.windows..places.slot)
        + check_slot(&mut core, places.slot)
}

/// The program's address of a word.
fn address(word: usize) -> u32 {
    BASE + word as u32 * 4
}

fn check_operands(core: &mut Core<Pins>, words: &[u32]) -> usize {
    let mut checked = 0;
    for (i, word) in words.iter().enumerate() {
        for value in [0u32, 1, 255, 256, 65535, 65536, 0x80000000, u32::MAX] {
            let c = &mut core.cpu;
            c.pc = address(i);
            c.npc = c.pc + 4;
            c.psr = 0x02b000c0;
            c.y = !value;
            c.regs[7] = 0x80000001;
            c.regs[8] = value;
            c.regs[21] = value.rotate_left(13);
            c.regs[22] = value;
            let mut left = 1;
            core.native(&mut left)
                .expect("the arithmetic block should be compiled");
            assert!(left <= 0, "unsupported {word:08x}");
            checked += 1;
        }
    }
    checked
}

fn check_branches(core: &mut Core<Pins>, places: std::ops::Range<usize>) -> usize {
    let mut checked = 0;
    for i in places.step_by(5) {
        for value in [0, 1, 0x7fff_ffff, 0x8000_0000, u32::MAX] {
            // One clock retires the producer. With one more clock the
            // interpreter may need to take over at the branch, since
            // its delay slot would cross the deadline.
            for (start, budget, expected) in [(i, 1, 0), (i, 2, 1), (i, 3, 0), (i + 1, 2, 0)] {
                let c = &mut core.cpu;
                c.pc = address(start);
                c.npc = c.pc + 4;
                c.psr = 0x02b000c0;
                c.regs[8] = value;
                let mut left = budget;
                core.native(&mut left)
                    .expect("the branch block should be compiled");
                if budget == 2 && start == i && left == 0 {
                    // Untaken, non-annulled Bicc can retire by itself.
                    assert_eq!(core.cpu.pc, address(i + 2));
                } else if budget == 2 && start == i && left < 0 {
                    // An untaken annulled branch consumes two clocks in
                    // one step, without executing the delay instruction.
                    assert_eq!(left, -1);
                } else {
                    assert_eq!(left, expected);
                }
                checked += 1;
            }
        }
    }
    checked
}

fn check_windows(core: &mut Core<Pins>, places: std::ops::Range<usize>) -> usize {
    let mut checked = 0;
    for i in places.step_by(3) {
        for (g, valid) in [
            (RAM + 4092, false),
            (RAM + 4096, true),
            (RAM + 4097, false),
            (BASE, true),
            (BASE + 4, false),
            (BASE + TEXT + 4092, false),
            (BASE + TEXT + 4096, true),
            (RAM + SIZE as u32, true),
            (RAM + SIZE as u32 + 4, false),
            (0, false),
        ] {
            let c = &mut core.cpu;
            c.pc = address(i);
            c.npc = c.pc + 4;
            c.regs[6] = g.wrapping_sub(4);
            c.regs[8] = 0x1234_5678;
            let mut left = 2;
            core.native(&mut left)
                .expect("the block at the window should be compiled");
            assert_eq!(left <= 0, valid, "window ending at {g:x}");
            checked += 1;
        }
    }
    checked
}

/// A load in the slot of an indirect jump.
fn check_slot(core: &mut Core<Pins>, jump: usize) -> usize {
    let mut checked = 0;
    for (addr, budget, expected) in [(RAM, 2, 2), (RAM, 3, -1), (RAM, 6, 0), (RAM - 1, 6, 6)] {
        let c = &mut core.cpu;
        c.pc = address(jump);
        c.npc = c.pc + 4;
        c.regs[8] = c.pc + 12;
        c.regs[1] = addr;
        let mut left = budget;
        core.native(&mut left)
            .expect("the block with the memory slot should be compiled");
        assert_eq!(left, expected);
        checked += 1;
    }
    checked
}
