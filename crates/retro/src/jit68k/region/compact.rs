//! Relax a linked RV32 image to RV32C in place. Keep the table and
//! its AUIPC at fixed addresses. All other PC-relative references are
//! branches and jumps, whose distances can only shrink.
use crate::rv32::jal;

fn short(w: u32) -> Option<u16> {
    let rd = w >> 7 & 31;
    let rs = w >> 15 & 31;
    let rt = w >> 20 & 31;
    let imm = (w as i32) >> 20;
    let ci = |op, n: u32| op | rd << 7 | (n & 31) << 2 | (n & 32) << 7;
    let bits = match w & 0x707f {
        0x13 if rd != 0 && rs != 0 && imm == 0 => 0x8002 | rd << 7 | rs << 2, // mv
        0x13 if rd != 0 && (-32..32).contains(&imm) => {
            if rs == 0 {
                ci(0x4001, imm as u32) // li
            } else if rd == rs {
                ci(0x0001, imm as u32) // addi
            } else {
                return None;
            }
        }
        0x1013 if rd == rs && rd != 0 && (1..32).contains(&imm) => ci(0x0002, rt),
        0x5013 if rd == rs && (8..16).contains(&rd) && rt != 0 && matches!(w >> 25, 0 | 32) => {
            0x8001 | (w >> 30 & 1) << 10 | (rd - 8) << 7 | rt << 2
        }
        0x33 if rd != 0 && w >> 25 == 0 && rs != 0 && rt != 0 => {
            let other = if rd == rs {
                rt
            } else if rd == rt {
                rs
            } else {
                return None;
            };
            0x9002 | rd << 7 | other << 2 // add
        }
        0x2003 if rs == 2 && rd != 0 && (0..256).contains(&imm) && imm & 3 == 0 => {
            let n = imm as u32;
            0x4002 | rd << 7 | (n & 32) << 7 | (n & 28) << 2 | (n & 192) >> 4
        }
        0x2023 if rs == 2 && w >> 28 == 0 && rd & 3 == 0 => {
            let n = rd | (w >> 25) << 5;
            0xc002 | rt << 2 | (n & 60) << 7 | (n & 192) << 1
        }
        _ => return None,
    };
    Some(bits as u16)
}

pub(super) fn branch(w: u32, d: u32) -> u32 {
    w & 0x01ff_f07f | (d & 0x1000) << 19 | (d & 0x800) >> 4 | (d & 0x7e0) << 20 | (d & 30) << 7
}

fn relocate(w: u32, at: usize, offsets: &[u32]) -> Option<u32> {
    let displacement = |old: i32| {
        if old & 3 != 0 {
            return None;
        }
        let target = at.checked_add_signed((old / 4) as isize)?;
        Some(offsets.get(target)?.wrapping_sub(offsets[at]))
    };
    match w & 127 {
        0x63 => {
            let old = ((w as i32 >> 31) << 12) as u32
                | (w & 128) << 4
                | (w >> 20 & 0x7e0)
                | (w >> 7 & 30);
            let d = displacement(old as i32)?;
            Some(branch(w, d))
        }
        0x6f => {
            let old = ((w as i32 >> 31) << 20) as u32
                | (w & 0xff000)
                | (w >> 9 & 0x800)
                | (w >> 20 & 0x7fe);
            Some(jal(displacement(old as i32)? as i32) | (w & 0xf80))
        }
        _ => Some(w),
    }
}

pub(super) fn relax(code: &mut Vec<u32>, table: usize) -> Option<()> {
    let (header, body) = code.split_at_mut(1 + table);
    let mut offsets = Vec::new();
    if offsets.try_reserve_exact(body.len() + 1).is_err() {
        return Some(()); // The original linked code is still usable.
    }
    let mut bytes = 0;
    for &w in &*body {
        offsets.push(bytes);
        bytes += if w == 0x13 {
            0
        } else if short(w).is_some() {
            2
        } else {
            4
        };
    }
    offsets.push(bytes); // Final jump around the last group of cold exits.
    let base = table as u32 * 4;
    for slot in &mut header[1..] {
        let old = slot.checked_sub(base)?;
        *slot = base + offsets.get(old as usize / 4)?;
    }
    let mut dst = 0;
    for i in 0..body.len() {
        let w = body[i];
        if w == 0x13 {
            continue;
        }
        let (bits, halves) = if let Some(bits) = short(w) {
            (u32::from(bits), 1)
        } else {
            (relocate(w, i, &offsets)?, 2)
        };
        if dst & 1 == 0 {
            body[dst / 2] = bits;
        } else {
            body[dst / 2] |= bits << 16;
            if halves == 2 {
                body[dst / 2 + 1] = bits >> 16;
            }
        }
        dst += halves;
    }
    code.truncate(1 + table + dst.div_ceil(2));
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_table_labels_and_both_jump_directions() {
        // The table points to AUIPC and a backwards JAL. The branch
        // originally skipped a NOP left after shortening another jump.
        let mut code = vec![jal(12), 8, 24, 0x317, 0xfff00513, 0x463, 0x13, jal(-12)];
        relax(&mut code, 2).expect("valid linked image");
        let back = jal(-6);
        assert_eq!(
            code,
            [jal(12), 8, 18, 0x317, 0x0263_557d, back << 16, back >> 16]
        );
    }

    #[test]
    fn signed_displacements_keep_registers_and_condition() {
        let offsets: Vec<_> = (0..=2048).map(|i| 2 * i).collect();
        for d in [-4096i32, -2052, -4, 4, 2048, 4092] {
            let w = branch(0x01ff_7063, d as u32);
            assert_eq!(
                relocate(w, 1024, &offsets),
                Some(branch(0x01ff_7063, (d / 2) as u32))
            );
            assert_eq!(relocate(jal(d), 1024, &offsets), Some(jal(d / 2)));
        }
        assert_eq!(relocate(jal(-4), 0, &offsets), None);
        assert_eq!(relocate(jal(2), 0, &offsets), None);
    }
}
