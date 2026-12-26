//! The translated blocks against the interpreter.
use super::super::{C, Registers, V};
use super::{Arc, Board, Core, N, PAGE, Port};

#[derive(Clone)]
struct Pins;
impl Port for Pins {
    fn read(&mut self, _: u32) -> u32 {
        0
    }
    fn write(&mut self, _: u32, _: u32, _: u32) {}
}

/// A processor with `code` at zero, translated on its first entry without a ROM or a warmup.
fn published(code: &[u32]) -> Core<Pins> {
    let mut cpu = Core::new(Board::Saitek, Arc::from([]), Pins);
    cpu.overlay = false;
    for (i, w) in code.iter().enumerate() {
        cpu.write(i as u32 * 4, *w, false);
    }
    // Force publication on the first entry without a ROM warmup.
    let region = &mut cpu.native.code.regions[0];
    region.pages = vec![1];
    region.precise = vec![false];
    region.countdown = 1;
    cpu.native.code.protected.resize(cpu.ram.len() >> PAGE, 0);
    cpu.native(256);
    assert!(cpu.native.code.regions[0].native.is_some());
    cpu
}

/// Enter every suffix of a linked block on RV32, including with a
/// one-clock budget and on both sides of the aligned RAM guard.
pub fn check_blocks() -> usize {
    let code = [
        0xe250_1001, // SUBS r1,r0,#1
        0x2281_2001, // ADDCS r2,r1,#1
        0xe313_0101, // TST r3,#0x40000000
        0xe584_1000, // STR r1,[r4]
        0xe594_5000, // LDR r5,[r4]
        0xe355_0000, // CMP r5,#0
        0x1285_5001, // ADDNE r5,r5,#1
        0xe290_6001, // ADDS r6,r0,#1
        0xef00_0000, // SWI exits to the interpreter
    ];
    let mut cpu = published(&code);
    let mut cases = 0;
    for r0 in [0, 1, N - 1, N, u32::MAX] {
        for addr in [0x100, 0x101, 0x80] {
            for i in 0..code.len() - 1 {
                for budget in 1..=16 {
                    cpu.regs = Registers::default();
                    cpu.regs.pc = i as u32 * 4;
                    cpu.regs.r[0] = r0;
                    cpu.regs.r[3] = r0;
                    cpu.regs.r[4] = addr;
                    cpu.regs.r[15] = C | V;
                    cpu.write(0x100, 0x1122_3344, false);
                    let mut reference = cpu.clone();
                    let spent = cpu.native(budget);
                    let mut clocks = 0;
                    while clocks < spent {
                        assert!(clocks < budget);
                        clocks += reference
                            .step()
                            .expect("the reference should run what the block ran");
                    }
                    assert_eq!(spent, clocks);
                    assert_eq!(cpu.regs, reference.regs);
                    let is_same = cpu.ram == reference.ram;
                    assert!(is_same, "another RAM");
                    if addr == 0x100 && budget == 16 {
                        assert_eq!(cpu.regs.pc, 32);
                    }
                    cases += 1;
                }
            }
        }
    }
    cases
}

/// Each form of access at both ends of the RAM. One that is not wholly inside goes to the
/// interpreter with nothing changed.
#[cfg(all(test, feature = "jit-check"))]
pub(crate) fn check_bounds() {
    const EXIT: u32 = 0xef00_0000; // SWI
    // The bytes from r4 on, and whether the address must be a word's.
    let accesses = [
        (0xe584_1000, 4, true),  // STR r1,[r4]
        (0xe594_5000, 4, true),  // LDR r5,[r4]
        (0xe5c4_1000, 1, false), // STRB r1,[r4]
        (0xe5d4_5000, 1, false), // LDRB r5,[r4]
        (0xe884_000e, 12, true), // STMIA r4,{r1-r3}
        (0xe894_000e, 12, true), // LDMIA r4,{r1-r3}
    ];
    let code: Vec<u32> = accesses.iter().flat_map(|&(w, ..)| [w, EXIT]).collect();
    let mut cpu = published(&code);
    let end = cpu.ram.len() as u32;
    for (i, (word, bytes, aligned)) in accesses.into_iter().enumerate() {
        // Below zero, and past the end by up to the size of the RAM, where one bit too few in a
        // guard would let it through.
        for address in [
            0u32.wrapping_sub(4),
            end / 2,
            end - 12,
            end - 8,
            end - 4,
            end - 2,
            end - 1,
            end,
            end + 4,
            2 * end - 12,
            2 * end,
        ] {
            cpu.regs = Registers::default();
            cpu.regs.pc = i as u32 * 8;
            cpu.regs.r[1..5].copy_from_slice(&[1, 2, 3, address]);
            let mut reference = cpu.clone();
            let inside = address < end && address + bytes <= end;
            let fits = inside && (!aligned || address & 3 == 0);
            let spent = cpu.native(16);
            assert_eq!(spent != 0, fits, "{word:08x} at {address:#x}");
            if fits {
                assert_eq!(
                    reference
                        .step()
                        .expect("the reference should run what the block ran"),
                    spent
                );
            }
            assert_eq!(cpu.regs, reference.regs);
            let is_same = cpu.ram == reference.ram;
            assert!(is_same, "another RAM");
        }
    }
}
