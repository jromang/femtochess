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
        0x7013 if rd == rs && (8..16).contains(&rd) && (-32..32).contains(&imm) => {
            0x8801 | (rd - 8) << 7 | (imm as u32 & 31) << 2 | (imm as u32 & 32) << 7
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
        0x4033 | 0x6033 | 0x7033
            if rd == rs && (8..16).contains(&rd) && (8..16).contains(&rt) && w >> 25 == 0 =>
        {
            let fun = match w >> 12 & 7 {
                4 => 1,
                6 => 2,
                _ => 3,
            };
            0x8c01 | (rd - 8) << 7 | fun << 5 | (rt - 8) << 2
        }
        0x33 if rd == rs && (8..16).contains(&rd) && (8..16).contains(&rt) && w >> 25 == 32 => {
            0x8c01 | (rd - 8) << 7 | (rt - 8) << 2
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

pub(crate) fn branch(w: u32, d: u32) -> u32 {
    w & 0x01ff_f07f | (d & 0x1000) << 19 | (d & 0x800) >> 4 | (d & 0x7e0) << 20 | (d & 30) << 7
}

pub(super) fn jump_offset(w: u32) -> u32 {
    ((w as i32 >> 31) << 20) as u32 | (w & 0xff000) | (w >> 9 & 0x800) | (w >> 20 & 0x7fe)
}
pub(super) fn branch_offset(w: u32) -> u32 {
    ((w as i32 >> 31) << 12) as u32 | (w & 128) << 4 | (w >> 20 & 0x7e0) | (w >> 7 & 30)
}
// Choose widths using the original distances. Re-encode the immediate
// after relocation without shortening any additional transfers.
fn transfer(w: u32) -> Option<u16> {
    let rs = w >> 15 & 31;
    if w & 0xfff == 0x6f {
        let d = jump_offset(w);
        if !(-2048..2048).contains(&(d as i32)) {
            return None;
        }
        return Some(
            (0xa001
                | (d & 0x800) << 1
                | (d & 16) << 7
                | (d & 0x300) << 1
                | (d & 0x400) >> 2
                | (d & 64) << 1
                | (d & 128) >> 1
                | (d & 14) << 2
                | (d & 32) >> 3) as u16,
        );
    }
    if w & 0x01f0607f == 0x63 && (8..16).contains(&rs) {
        let d = branch_offset(w);
        if !(-256..256).contains(&(d as i32)) {
            return None;
        }
        return Some(
            (0xc001
                | (w & 0x1000) << 1
                | (d & 256) << 4
                | (d & 24) << 7
                | (rs - 8) << 7
                | (d & 192) >> 1
                | (d & 6) << 2
                | (d & 32) >> 3) as u16,
        );
    }
    None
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
            let old = branch_offset(w);
            let d = displacement(old as i32)?;
            Some(branch(w, d))
        }
        0x6f => {
            let old = jump_offset(w);
            Some(jal(displacement(old as i32)? as i32) | (w & 0xf80))
        }
        _ => Some(w),
    }
}

// The 68k starts with JAL and offsets relative to the table. The
// other emitters start with AUIPC + JAL and use image-relative offsets.
#[cfg(any(test, feature = "m68k-jit"))]
pub(crate) fn relax(code: &mut Vec<u32>, table: usize) -> Option<()> {
    pack(code, table, 1, table as u32 * 4)
}
#[cfg(any(feature = "h8-jit", feature = "sparc-jit"))]
pub(crate) fn linked(code: &mut Vec<u32>, table: usize) -> Option<()> {
    // A long AUIPC/JALR pair needs two coordinated relocations.
    // Keep the original layout if the emitter needed such a pair.
    if cfg!(target_feature = "c") && !code[2 + table..].iter().any(|w| w & 127 == 0x17) {
        pack(code, table, 2, (table as u32 + 2) * 4)?;
    }
    Some(())
}
fn pack(code: &mut Vec<u32>, table: usize, prefix: usize, base: u32) -> Option<()> {
    let (header, body) = code.split_at_mut(prefix + table);
    super::optimize::linked(body, &header[prefix..], base)?;
    let mut offsets = Vec::new();
    if offsets.try_reserve_exact(body.len() + 1).is_err() {
        return Some(()); // The original linked code is still usable.
    }
    let mut bytes = 0;
    for &w in &*body {
        offsets.push(bytes);
        bytes += if w == 0x13 {
            0
        } else if short(w).is_some() || transfer(w).is_some() {
            2
        } else {
            4
        };
    }
    offsets.push(bytes); // Final jump around the last group of cold exits.
    for slot in &mut header[prefix..] {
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
            let fixed = relocate(w, i, &offsets)?;
            if offsets[i + 1] - offsets[i] == 2 {
                (u32::from(transfer(fixed)?), 1)
            } else {
                (fixed, 2)
            }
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
    code.truncate(prefix + table + dst.div_ceil(2));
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
        let back = u32::from(transfer(jal(-6)).unwrap());
        assert_eq!(code, [jal(12), 8, 18, 0x317, 0x0263_557d, back << 16]);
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
