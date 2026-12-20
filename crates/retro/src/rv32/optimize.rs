//! Post-link optimizations shared by linked JITs. Keep instruction indices
//! stable until RV32C relaxation, which removes the resulting NOPs.
use super::compact::{branch, branch_offset, jump_offset};

const NOP: u32 = 0x13;

/// Consume a sign extension in the instruction producing its input.
/// SRLI 16 followed by SEXT.H occurs after REV8 on big-endian reads.
fn signed_result(prev: u32, op: u32) -> Option<u32> {
    let signed = match (prev & 0x707f, op & 0xfff0707f) {
        (0x4003, 0x60401013) | (0x5003, 0x60501013) => prev & !0x4000, // LB / LH
        (0x5013, 0x60501013) if prev >> 20 == 16 => prev | 1 << 30,    // SRAI
        _ => return None,
    };
    Some((signed & !0xf80) | (op & 0xf80))
}

fn target(at: usize, delta: u32) -> Option<usize> {
    (delta & 3 == 0).then_some(())?;
    at.checked_add_signed((delta as i32 / 4) as isize)
}

/// Shorten direct chains before marking entry points. Other callers can
/// still enter an intermediate label. Stop at calls, guards and indirect
/// transfers. Bound the work even for cycles and pathological guest ROMs.
pub(super) fn thread_edges(code: &mut [u32]) -> u32 {
    let mut fused = 0;
    for i in 0..code.len() {
        let w = code[i];
        let (offset, reach) = match w & 127 {
            0x63 => (branch_offset(w), 4096),
            0x6f if w & 0xf80 == 0 => (jump_offset(w), 1 << 20),
            _ => continue,
        };
        let Some(mut j) = target(i, offset) else {
            continue;
        };
        for _ in 0..8 {
            let Some(&next) = code.get(j) else { break };
            if next & 0xfff != 0x6f {
                break;
            }
            let Some(k) = target(j, jump_offset(next)) else {
                break;
            };
            if k == i || k == j || k >= code.len() {
                break;
            }
            let delta = (k as i32 - i as i32) * 4;
            if !(-reach..reach).contains(&delta) {
                break;
            }
            j = k;
        }
        let delta = (j as i32 - i as i32) * 4;
        if delta as u32 != offset {
            code[i] = if w & 127 == 0x63 {
                branch(w, delta as u32)
            } else {
                super::jal(delta)
            };
            fused += 1;
        }
    }
    fused
}

/// Mark every possible independent entry, including guest instructions
/// reached by indirect dispatch and the return addresses of helper calls.
pub(super) fn linked(code: &mut [u32], table: &[u32], base: u32, entry: &mut [u32]) -> Option<()> {
    // Reuse the relocation buffer. Unvisited labels observe all registers.
    // Once visited in reverse order a label holds its actual live-in mask.
    entry[code.len()] = u32::MAX;
    thread_edges(code);
    for &offset in table {
        *entry.get_mut((offset.checked_sub(base)? / 4) as usize)? = u32::MAX;
    }
    for (i, &w) in code.iter().enumerate() {
        let d = match w & 127 {
            0x63 => branch_offset(w),
            0x6f => {
                if w & 0xf80 != 0 {
                    entry[i + 1] = u32::MAX;
                }
                jump_offset(w)
            }
            _ => continue,
        };
        *entry.get_mut(target(i, d)?)? = u32::MAX;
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
        } else if entry[i] == 0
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
        let label = entry[i] != 0;
        let mut w = code[i];
        let op = w & 127;
        let rd = (w >> 7) & 31;
        if matches!(op, 0x13 | 0x33 | 0x37 | 0x03) {
            if live & (1 << rd) == 0 && rd != 0 && op != 0x03 {
                code[i] = NOP;
                if label {
                    entry[i] = live;
                }
                continue;
            }
            live &= !(1 << rd);
        } else if op == 0x63 {
            // Both successors, including any out-of-line guard recovery,
            // can observe the incoming values. Keep both branch operands.
            live |= entry[target(i, branch_offset(w))?] | 1 << (w >> 15 & 31) | 1 << (w >> 20 & 31);
            entry[i] = live;
            continue;
        } else if op != 0x23 {
            // Calls and indirect jumps retain the full register contract.
            live = if op == 0x6f && rd == 0 {
                entry[target(i, jump_offset(w))?]
            } else {
                u32::MAX
            };
            entry[i] = live;
            continue;
        }
        let src = w >> 15 & 31;
        if op != 0x37 && src != 0 && live & (1 << src) == 0 && i != 0 && entry[i] == 0 {
            let prev = code[i - 1];
            if prev >> 7 & 31 == src
                && let Some(signed) = signed_result(prev, w)
            {
                code[i - 1] = signed;
                code[i] = NOP;
                // The next reverse iteration visits the new definition.
                live |= 1 << rd;
                continue;
            }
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
        if label {
            entry[i] = live;
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rv32::jal;

    fn linked(code: &mut [u32], table: &[u32], base: u32) -> Option<()> {
        super::linked(code, table, base, &mut vec![0; code.len() + 1])
    }

    #[test]
    fn both_edges_must_replace_a_value_before_it_can_be_discarded() {
        let set = 0x00100293; // li x5,1
        let clear = 0x00000293;
        let store = 0x00532023; // sw x5,0(x6)
        let mut code = [set, branch(0x63, 12), clear, jal(8), clear, 0x8067];
        for i in [2, 4] {
            let mut observed = code;
            observed[i] = store;
            linked(&mut observed, &[0], 0).unwrap();
            assert_eq!(observed[0], set);
            assert_eq!(observed[i], store);
        }
        let mut tested = code;
        tested[1] = branch(0x28063, 12); // beq x5,x0
        linked(&mut tested, &[0], 0).unwrap();
        assert_eq!(tested[0], set);
        linked(&mut code, &[0], 0).unwrap();
        assert_eq!(code[0], NOP);
    }

    #[test]
    fn unresolved_edges_and_helpers_keep_the_full_register_state() {
        for edge in [jal(-4), jal(8) | 1 << 7, 0x8067] {
            let mut code = [0x00100293, edge, 0x00000293, 0x00000293];
            linked(&mut code, &[0], 0).unwrap();
            assert_eq!(code[0], 0x00100293);
        }
    }

    #[test]
    fn signed_loads_and_shifts_keep_the_original_width_and_base() {
        // Produce x5 from x6. Sign-extend into x7, then overwrite x5.
        for (producer, extend, expected) in [
            (0xfff34283, 0x60429393, 0xfff30383), // LBU -1 -> LB
            (0x00235283, 0x60529393, 0x00231383), // LHU 2 -> LH
            (0x01035293, 0x60529393, 0x41035393), // SRLI 16 -> SRAI 16
        ] {
            let mut code = [producer, extend, 0x00000293];
            let mut split = code;
            let mut live = [producer, extend];
            linked(&mut code, &[0], 0).unwrap();
            linked(&mut split, &[0, 4], 0).unwrap();
            linked(&mut live, &[0], 0).unwrap();
            assert_eq!(code, [expected, NOP, 0x00000293]);
            assert_eq!(split, [producer, extend, 0x00000293]);
            assert_eq!(live, [producer, extend]);
        }
        let mut inplace = [0x00034283, 0x60429293];
        linked(&mut inplace, &[0], 0).unwrap();
        assert_eq!(inplace, [0x00030283, NOP]);
        assert_eq!(signed_result(0x00034283, 0x60529293), None);
        assert_eq!(signed_result(0x00f35293, 0x60529293), None);
    }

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
    fn chains_stop_before_calls_cycles_and_out_of_range_targets() {
        let call = jal(8) | 1 << 7;
        let mut code = [branch(0x1063, 8), call, jal(4), jal(4), 0x8067, jal(-16)];
        thread_edges(&mut code);
        assert_eq!(
            code,
            [branch(0x1063, 16), call, jal(8), jal(4), 0x8067, jal(-16)]
        );
        let mut cycle = [jal(4), jal(-4)];
        assert_eq!(thread_edges(&mut cycle), 0);
        let mut far = vec![0x8067; 1025];
        far[0] = branch(0x63, 4);
        far[1] = jal(4092);
        assert_eq!(thread_edges(&mut far), 0);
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
