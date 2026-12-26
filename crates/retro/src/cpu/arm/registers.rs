//! The registers: R15 apart from the program counter, and the banks of each mode.

use super::{C, N, PC, V, Z};

#[derive(Clone, Default, Debug)]
pub(super) struct Registers {
    // Slots 0..15 and the PSR are shared with the RV32 frame. The
    // remaining slots are scratch, excluded from architectural equality.
    pub(super) r: [u32; 23],
    pub(super) pc: u32,
    pub(super) banks: [[u32; 7]; 4],
}

impl PartialEq for Registers {
    fn eq(&self, other: &Self) -> bool {
        self.pc == other.pc && self.r[..16] == other.r[..16] && self.banks == other.banks
    }
}
impl Eq for Registers {}

impl Registers {
    pub(super) fn status(&mut self, value: u32) {
        let old = self.r[15];
        // User code can change only NZCV via R15.
        self.set_psr(if old & 3 == 0 {
            value & 0xf000_0000 | old & 0x0fff_ffff
        } else {
            value & !PC
        });
    }
    pub(super) fn set_psr(&mut self, new: u32) {
        let mode = self.r[15] as usize & 3;
        let next = new as usize & 3;
        if mode != next {
            for i in 8..15 {
                let bank = |m| if i < 13 && m != 1 { 0 } else { m };
                self.banks[bank(mode)][i - 8] = self.r[i];
                self.r[i] = self.banks[bank(next)][i - 8];
            }
        }
        self.r[15] = new;
    }
    pub(super) fn exception(&mut self, vector: u32, mask: u32) {
        let link = self.r[15] | (self.pc + 4) & PC;
        self.set_psr((self.r[15] & !3) | mask);
        self.r[14] = link;
        self.pc = vector;
    }
    pub(super) fn reg(&self, i: usize, pipeline: u32) -> u32 {
        if i == 15 {
            self.r[15] | (self.pc + pipeline) & PC
        } else {
            self.r[i]
        }
    }
    pub(super) fn condition(&self, c: u32) -> bool {
        let psr = self.r[15];
        let (n, z, carry, v) = (psr & N != 0, psr & Z != 0, psr & C != 0, psr & V != 0);
        let yes = match c >> 1 {
            0 => z,
            1 => carry,
            2 => n,
            3 => v,
            4 => carry && !z,
            5 => n == v,
            6 => !z && n == v,
            _ => true,
        };
        yes == (c & 1 == 0)
    }
    pub(super) fn operand(&self, w: u32) -> (u32, bool) {
        let carry = self.r[15] & C != 0;
        if w & (1 << 25) != 0 {
            let rotate = w >> 7 & 30;
            let x = (w & 255).rotate_right(rotate);
            return (x, if rotate == 0 { carry } else { x & N != 0 });
        }
        let register = w & 16 != 0;
        let x = self.reg((w & 15) as usize, if register { 12 } else { 8 });
        let shift = if register {
            self.reg((w >> 8 & 15) as usize, 8) & 255
        } else {
            w >> 7 & 31
        };
        if shift == 0 && register {
            return (x, carry);
        }
        match (w >> 5 & 3, shift) {
            (0, 0) => (x, carry),
            (0, n) => (
                x.checked_shl(n).unwrap_or(0),
                n <= 32 && x >> (32 - n) & 1 != 0,
            ),
            (1, 0 | 32) => (0, x & N != 0),
            (1, n) => (
                x.checked_shr(n).unwrap_or(0),
                n < 32 && x >> (n - 1) & 1 != 0,
            ),
            (2, 0 | 32..) => (((x as i32) >> 31) as u32, x & N != 0),
            (2, n) => (((x as i32) >> n) as u32, x >> (n - 1) & 1 != 0),
            (_, 0) => (x >> 1 | (u32::from(carry) << 31), x & 1 != 0),
            (_, n) => {
                let r = x.rotate_right(n);
                (r, r & N != 0)
            }
        }
    }
}
