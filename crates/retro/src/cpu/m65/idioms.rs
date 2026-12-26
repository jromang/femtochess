//! Loops of the machines' programs, run whole iterations at a time.

use super::{Cpu, model::Model};

impl<M: Model> Cpu<M> {
    /// LDA abs,X / EOR abs,X / BNE exit / DEX / BPL loop. The caller
    /// supplies side-effect-free ROM at PC and linear RAM at address zero.
    /// Leave mismatches, page crossings and partial iterations to step.
    #[inline(never)]
    pub(crate) fn compare_ram(&mut self, code: &[u8], ram: &[u8], left: u32) -> Option<(u32, u32)> {
        let &[0xbd, al, ah, 0x5d, bl, bh, 0xd0, _, 0xca, 0x10, 0xf5, ..] = code else {
            return None;
        };
        if self.attention
            || self.pc as u8 > 244
            || self.x > 128
            || al.max(bl).checked_add(self.x).is_none()
        {
            return None;
        }
        // 4 + 4 + 2 + 2 + 3 clocks, one less on the last BPL.
        let n = (left / 15).min(u32::from(self.x) + 1) as usize;
        let window = |lo, hi| {
            let end = usize::from(u16::from_le_bytes([lo, hi])) + usize::from(self.x) + 1;
            ram.get(end - n..end)
        };
        let a = window(al, ah)?;
        let b = window(bl, bh)?;
        let matched = a.iter().zip(b).rev().take_while(|(a, b)| a == b).count();
        if matched == 0 {
            return None;
        }
        self.a = 0;
        self.x = self.x.wrapping_sub(matched as u8);
        self.nz(self.x);
        let done = self.x == 0xff;
        if done {
            self.pc += 11;
        }
        Some((15 * matched as u32 - u32::from(done), 5 * matched as u32))
    }

    /// Whole iterations of two read-only loops on a board with periodic NMI.
    /// PC stays at the loop head. The ordinary interpreter handles exits,
    /// partial iterations, pending interrupts and reads outside linear RAM.
    #[inline(never)]
    pub(crate) fn scan_ram(&mut self, code: &[u8], ram: &[u8], left: u32) -> Option<(u32, u32)> {
        // The opcode fetch already advanced PC by one.
        let head = self.pc.wrapping_sub(1);
        match *code {
            // LDA zp / BMI exit / LDA zp / BMI loop.
            [0xa5, a, 0x30, _, 0xa5, b, 0x30, 0xf8, ..] => {
                let value = *ram.get(b as usize)?;
                if *ram.get(a as usize)? >= 0x80 || value < 0x80 {
                    return None;
                }
                let cost = 11 + u32::from(head as u8 >= 248);
                let count = left / cost;
                if count == 0 {
                    return None;
                }
                self.lda(value);
                Some((count * cost, count * 4))
            }
            // INY / LDA (zp),Y / BMI exit / CMP zp / BMI loop.
            [0xc8, 0xb1, zp, 0x30, _, 0xc5, bound, 0x30, 0xf7, ..] => {
                let base = u16::from_le_bytes([
                    *ram.get(zp as usize)?,
                    *ram.get(zp.wrapping_add(1) as usize)?,
                ]);
                let bound = *ram.get(bound as usize)?;
                let cost = 15 + u32::from(head as u8 >= 247);
                let mut elapsed = 0;
                let mut count = 0;
                loop {
                    let y = self.y.wrapping_add(1);
                    let addr = base.wrapping_add(u16::from(y));
                    let next = elapsed + cost + u32::from((addr ^ base) >> 8 != 0);
                    if next > left {
                        break;
                    }
                    let Some(&v) = ram.get(addr as usize) else {
                        break;
                    };
                    if v >= 0x80 || v.wrapping_sub(bound) < 0x80 {
                        break;
                    }
                    self.y = y;
                    self.a = v;
                    self.cmp(bound);
                    elapsed = next;
                    count += 5;
                }
                (count != 0).then_some((elapsed, count))
            }
            _ => None,
        }
    }
}
