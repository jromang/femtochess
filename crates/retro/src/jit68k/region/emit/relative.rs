//! Represent selected address registers as wrapping offsets from BASE
//! between the ABI save and restore. Translate all paths together, including
//! cold copies, ROM retries and the exits that store absolute guest state.
use super::{A, BASE, EA, MAX_WORDS, TraceMode, jal};
use crate::rv32::compact::{branch, branch_offset, jump_offset};

pub(super) fn registers(mode: TraceMode) -> Option<u32> {
    let board = 1 << (A + 4);
    let stack = 1 << (A + 7);
    match mode {
        TraceMode::RelBoard => Some(board),
        TraceMode::RelStack => Some(stack),
        TraceMode::RelSet => Some(board | stack | 1 << (A + 1)),
        _ => None,
    }
}

fn base_op(d: u32, a: u32, subtract: bool) -> u32 {
    0x33 | d << 7 | a << 15 | BASE << 20 | u32::from(subtract) << 30
}

fn adjust(out: &mut Vec<u32>, mut mask: u32, subtract: bool) {
    while mask != 0 {
        let reg = mask.trailing_zeros();
        out.push(base_op(reg, reg, subtract));
        mask &= mask - 1;
    }
}

fn target(i: usize, w: u32) -> Option<usize> {
    let d = if w & 127 == 0x63 {
        branch_offset(w)
    } else {
        jump_offset(w)
    };
    (d & 3 == 0).then_some(())?;
    i.checked_add_signed((d as i32 / 4) as isize)
}

// Through an indexed addition and optional signed displacement there is
// exactly one copy of BASE to cancel. No independent entry can bypass it.
fn relative_span(code: &[u32], labels: &[u32]) -> Option<usize> {
    let mut n = 1;
    if code
        .get(n)
        .is_some_and(|w| w & 0xfffff == 0x13 | EA << 7 | EA << 15)
    {
        n += 1;
    }
    (code.get(n) == Some(&base_op(EA, EA, true)) && labels[1..=n].iter().all(|&x| x == 0))
        .then_some(n)
}

// Keep the original linked image intact until every new displacement fits.
// Reuse each label marker for its new word index once it has been visited.
pub(super) fn rewrite(
    code: &mut Vec<u32>,
    table: usize,
    start: usize,
    restore: std::ops::Range<usize>,
    mask: u32,
) -> Option<Vec<u32>> {
    let mut map = Vec::new();
    map.try_reserve_exact(code.len() + 1).ok()?;
    map.resize(code.len() + 1, 0);
    for slot in &code[1..=table] {
        let index = 1 + (*slot / 4) as usize;
        if index < start || slot & 3 != 0 {
            return None;
        }
        *map.get_mut(index)? = 1;
    }
    for (i, &w) in code.iter().enumerate().skip(start) {
        if matches!(w & 127, 0x63 | 0x6f) {
            let index = target(i, w)?;
            if index < start {
                return None;
            }
            *map.get_mut(index)? = 1;
        }
    }

    let mut out = Vec::new();
    out.try_reserve_exact(code.len() + code.len() / 32).ok()?;
    out.extend_from_slice(&code[..start]);
    let mut i = start;
    while i < code.len() {
        let w = code[i];
        let op = w & 127;
        let (d, a, b) = (w >> 7 & 31, w >> 15 & 31, w >> 20 & 31);
        map[i] = out.len() as u32;
        // The ABI restore loads the caller's s registers, including s9
        // (also used for guest A1). It is outside the guest register map.
        if restore.contains(&i) {
            out.try_reserve(1).ok()?;
            out.push(w);
            i += 1;
            continue;
        }
        let (read, write) = match op {
            0x03 | 0x13 => (1 << a, 1 << d),
            0x33 => (1 << a | 1 << b, 1 << d),
            0x37 | 0x6f => (0, 1 << d),
            0x23 | 0x63 => (1 << a | 1 << b, 0),
            0x67 => (1 << a, 1 << d),
            // Xespv copies use EA and V only.
            0x1f => (0, 0),
            _ => return None,
        };
        let (src, dst) = (read & mask, write & mask);
        out.try_reserve(6).ok()?;
        if src | dst == 0 {
            out.push(w);
        } else if matches!(op, 0x63 | 0x67 | 0x6f) {
            return None;
        } else if w & 0xfff0_707f == 0x13 && src == 0 {
            out.push(base_op(d, a, true));
        } else if w == base_op(d, a, true) && dst == 0 {
            out.push(0x13 | d << 7 | a << 15);
        } else {
            let one_base = w & 0x707f == 0x13
                || w & 0xfe00_707f == 0x33 && a != b && src.count_ones() == 1
                || w & 0xfe00_707f == 0x4000_0033 && mask & (1 << b) == 0;
            if one_base && src != 0 && dst != 0 {
                out.push(w);
            } else if one_base
                && d == EA
                && let Some(n) = relative_span(&code[i..], &map[i..])
            {
                out.extend_from_slice(&code[i..i + n]);
                i += n;
            } else if w == 0x13 | d << 7 | a << 15 && dst == 0 {
                out.push(base_op(d, a, false));
            } else {
                // A less common use such as MOVEM, comparison, or a long
                // index consumes the original bits. No branch can observe
                // these registers until the representation is restored.
                adjust(&mut out, src, false);
                out.push(w);
                adjust(&mut out, src | dst, true);
            }
        }
        i += 1;
    }
    if out.len() > MAX_WORDS {
        return None;
    }
    map[i] = out.len() as u32;
    for slot in &mut out[1..=table] {
        *slot = (map[1 + (*slot / 4) as usize] - 1) * 4;
    }
    for (i, &w) in code.iter().enumerate().skip(start) {
        if !matches!(w & 127, 0x63 | 0x6f) {
            continue;
        }
        let at = map[i];
        let delta = (map[target(i, w)?] as i32 - at as i32) * 4;
        out[at as usize] = if w & 127 == 0x63 {
            if !(-4096..4096).contains(&delta) {
                return None;
            }
            branch(w, delta as u32)
        } else {
            jal(delta) | w & 0xf80
        };
    }
    *code = out;
    Some(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    const R: u32 = A + 4;
    const INDEX: u32 = 0x33 | EA << 7 | R << 15 | 8 << 20;
    const STEP: u32 = 0xffc0_0013 | EA << 7 | EA << 15;
    const SAVE: u32 = 0x2023 | 8 << 15 | R << 20;
    const RET: u32 = 0x8067;

    #[test]
    fn guest_a1_is_relative_but_the_callers_saved_s9_stays_absolute() {
        let s9 = A + 1;
        let load = 0x2003 | s9 << 7 | 2 << 15 | 40 << 20;
        let mut code = vec![jal(8), 4, load, load, RET];
        let map = rewrite(&mut code, 1, 2, 3..5, 1 << s9).unwrap();
        assert_eq!(map[3], 4);
        assert_eq!(code[2..], [load, base_op(s9, s9, true), load, RET]);
    }

    #[test]
    fn folds_one_base_and_relocates_both_edges() {
        let sub = base_op(EA, EA, true);
        let mut code = vec![
            jal(12),
            8,
            28,
            branch(0x63, 20),
            INDEX,
            STEP,
            sub,
            SAVE,
            jal(-20),
        ];
        let map = rewrite(&mut code, 2, 3, 0..0, 1 << R).unwrap();
        assert_eq!(map[8], 9);
        assert_eq!(
            code,
            [
                jal(12),
                8,
                32,
                branch(0x63, 24),
                INDEX,
                STEP,
                base_op(R, R, false),
                SAVE,
                base_op(R, R, true),
                jal(-24)
            ]
        );
    }

    #[test]
    fn never_skips_a_dispatch_or_branch_entry() {
        let sub = base_op(EA, EA, true);
        for (entry, tail) in [
            (12, RET),
            (16, RET),
            (8, jal(-8)),
            (8, branch(0x63, (-4i32) as u32)),
        ] {
            let mut code = vec![jal(12), 8, entry, INDEX, STEP, sub, tail];
            let map = rewrite(&mut code, 2, 3, 0..0, 1 << R).unwrap();
            assert_eq!(
                code[3..8],
                [base_op(R, R, false), INDEX, base_op(R, R, true), STEP, sub]
            );
            assert_eq!(map[5], 7);
        }
    }

    #[test]
    fn a_second_relative_operand_still_needs_both_absolute_inputs() {
        let sub = base_op(EA, EA, true);
        for b in [R, A + 1] {
            let add = 0x33 | EA << 7 | R << 15 | b << 20;
            let mut code = vec![jal(8), 4, add, sub, RET];
            let map = rewrite(&mut code, 1, 2, 0..0, 1 << R | 1 << b).unwrap();
            assert_eq!(code[map[3] as usize], sub);
            assert_eq!(map[3], if b == R { 5 } else { 7 });
        }
    }

    #[test]
    fn leave_original_intact_on_a_long_branch_or_unsupported_transfer() {
        let mut distant = vec![jal(8), 4, branch(0x63, 4092)];
        distant.resize(1025, SAVE);
        distant.push(RET);
        for mut code in [distant, vec![jal(8), 4, SAVE, 0x63 | R << 15, RET]] {
            let original = code.clone();
            assert!(rewrite(&mut code, 1, 2, 0..0, 1 << R).is_none());
            assert_eq!(code, original);
        }
    }
}
