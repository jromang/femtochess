//! Post-link optimizations shared by linked JITs. Keep instruction indices
//! stable until RV32C relaxation, which removes the resulting NOPs.
use super::compact::{branch, branch_offset, jump_offset};

const NOP: u32 = 0x13;

fn target(at: usize, delta: u32) -> Option<usize> {
    (delta & 3 == 0).then_some(())?;
    at.checked_add_signed((delta as i32 / 4) as isize)
}

/// Mark every possible independent entry, including guest instructions
/// reached by indirect dispatch and the return addresses of helper calls.
pub(super) fn linked(code: &mut [u32], table: &[u32], base: u32) -> Option<()> {
    let mut entry = Vec::new();
    if entry.try_reserve_exact(code.len() + 1).is_err() {
        return Some(());
    }
    entry.resize(code.len() + 1, false);
    for &offset in table {
        *entry.get_mut((offset.checked_sub(base)? / 4) as usize)? = true;
    }
    for (i, &w) in code.iter().enumerate() {
        let d = match w & 127 {
            0x63 => branch_offset(w),
            0x6f => {
                if w & 0xf80 != 0 {
                    entry[i + 1] = true;
                }
                jump_offset(w)
            }
            _ => continue,
        };
        *entry.get_mut(target(i, d)?)? = true;
    }
    // A skip over a nearby jump can branch directly with reversed sense.
    // A jump over a second jump may be the target of an annulled branch.
    for i in 1..code.len() {
        let w = code[i];
        if w & 0xfff != 0x6f {
            continue;
        }
        let delta = jump_offset(w) as i32;
        let prev = code[i - 1];
        if delta == 4 {
            code[i] = NOP;
        } else if !entry[i]
            && prev & 127 == 0x63
            && branch_offset(prev) == 8
            && (-4096..4096).contains(&(delta + 4))
        {
            code[i - 1] = branch(prev ^ 0x1000, (delta + 4) as u32);
            code[i] = NOP;
        }
    }
    // Fold a temporary into its sole use. The original source must be
    // dead, and the consumer must never be reached independently.
    let mut live = u32::MAX;
    for i in (0..code.len()).rev() {
        let mut w = code[i];
        let op = w & 127;
        let rd = (w >> 7) & 31;
        if matches!(op, 0x13 | 0x33 | 0x37 | 0x03) {
            if live & (1 << rd) == 0 && rd != 0 && op != 0x03 {
                code[i] = NOP;
                if entry[i] {
                    live = u32::MAX;
                }
                continue;
            }
            live &= !(1 << rd);
        } else if op != 0x23 {
            live = u32::MAX;
            continue;
        }
        let src = w >> 15 & 31;
        if op != 0x37 && src != 0 && live & (1 << src) == 0 && i != 0 && !entry[i] {
            let prev = code[i - 1];
            if prev & 0x7fff == (src << 7 | 0x13) && (prev >> 15 & 31) != src {
                let imm = (prev as i32) >> 20;
                let input = prev >> 15 & 31;
                // Keep the addition when folding a copy would change
                // another operand (e.g. ADD t0,t0,t0).
                if imm == 0 {
                    w = w & !(31 << 15) | input << 15;
                } else if op == 0x03 || w & 0x707f == 0x13 {
                    let sum = imm + ((w as i32) >> 20);
                    if (-2048..2048).contains(&sum) {
                        w = w & 0x7fff | input << 15 | (sum as u32) << 20;
                    }
                }
                code[i] = w;
            }
        }
        if op != 0x37 {
            live |= 1 << (w >> 15 & 31);
        }
        if matches!(op, 0x33 | 0x23) {
            live |= 1 << (w >> 20 & 31);
        }
        // All dispatch targets see their original input state.
        if entry[i] {
            live = u32::MAX;
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rv32::jal;

    #[test]
    fn in_place_address_updates_are_counted_once() {
        // ADDI x5,x5,1 / LBU x5,0(x5)
        let mut code = [0x00128293, 0x0002c283];
        let before = code;
        linked(&mut code, &[0], 0).unwrap();
        assert_eq!(code, before);
    }

    #[test]
    fn independent_entry_keeps_the_original_base() {
        // ADDI x5,x6,1 / LBU x5,0(x5)
        let mut code = [0x00130293, 0x0002c283];
        let mut split = code;
        linked(&mut code, &[0], 0).unwrap();
        linked(&mut split, &[0, 4], 0).unwrap();
        assert_eq!(code, [NOP, 0x00134283]);
        assert_eq!(split, [0x00130293, 0x0002c283]);
    }

    #[test]
    fn only_a_private_jump_can_be_folded() {
        let mut code = [branch(0x63, 8), jal(8), 0x8067, 0x8067];
        let mut shared = code;
        linked(&mut code, &[0], 0).unwrap();
        linked(&mut shared, &[0, 4], 0).unwrap();
        assert_eq!(code[..2], [branch(0x1063, 12), NOP]);
        assert_eq!(shared[..2], [branch(0x63, 8), jal(8)]);
    }
}
