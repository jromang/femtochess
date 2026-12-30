use super::{
    AUX, AX, Byte, CARRY, DX, Halt, Long, OVERFLOW, PARITY, PARITY_TABLE, SIGN, Size, Wide, Word,
    ZERO,
};
impl Wide {
    pub(super) fn flag(&self, bit: u16) -> bool {
        self.flags & bit != 0
    }
    pub(super) fn mark(&mut self, bit: u16, value: bool) {
        if value {
            self.flags |= bit;
        } else {
            self.flags &= !bit;
        }
    }
    pub(super) fn condition(&self, cc: u8) -> bool {
        let test = match cc >> 1 & 7 {
            0 => self.flag(OVERFLOW),
            1 => self.flag(CARRY),
            2 => self.flag(ZERO),
            3 => self.flag(CARRY | ZERO),
            4 => self.flag(SIGN),
            5 => self.flag(PARITY),
            6 => self.flag(SIGN) != self.flag(OVERFLOW),
            _ => self.flag(ZERO) || self.flag(SIGN) != self.flag(OVERFLOW),
        };
        test ^ (cc & 1 != 0)
    }
    pub(super) fn szp(&mut self, size: Size, x: u32) {
        self.mark(ZERO, x & size.mask() == 0);
        self.mark(SIGN, x & size.sign() != 0);
        self.mark(PARITY, PARITY_TABLE[usize::from(x as u8)]);
    }
    pub(super) fn alu(&mut self, op: usize, size: Size, a: u32, b: u32) -> u32 {
        let carry = matches!(op, 2 | 3) && self.flag(CARRY);
        let v = match op {
            0 | 2 => a.wrapping_add(b).wrapping_add(u32::from(carry)),
            1 => a | b,
            4 => a & b,
            6 => a ^ b,
            _ => a.wrapping_sub(b).wrapping_sub(u32::from(carry)),
        } & size.mask();
        self.flags &= !(CARRY | AUX | OVERFLOW);
        self.szp(size, v);
        if !matches!(op, 1 | 4 | 6) {
            let sub = op >= 3;
            self.mark(AUX, (a ^ b ^ v) & 16 != 0);
            self.mark(
                CARRY,
                if sub {
                    a < b || carry && a == b
                } else {
                    v < a || carry && v == a
                },
            );
            self.mark(
                OVERFLOW,
                (a ^ v) & (a ^ b ^ if sub { 0 } else { u32::MAX }) & size.sign() != 0,
            );
        }
        v
    }
    pub(super) fn inc(&mut self, size: Size, x: u32, dec: bool) -> u32 {
        let cf = self.flag(CARRY);
        let v = self.alu(if dec { 5 } else { 0 }, size, x, 1);
        self.mark(CARRY, cf);
        v
    }
    pub(super) fn shift(&mut self, op: usize, size: Size, mut x: u32, count: u32) -> u32 {
        if count & 31 == 0 {
            return x;
        }
        let sign = size.sign();
        let orig = x;
        for _ in 0..(count & 31) {
            let cf = self.flag(CARRY);
            if op & 1 == 0 {
                let bit = x & sign != 0;
                self.mark(CARRY, bit);
                let low = match op {
                    0 => bit,
                    2 => cf,
                    _ => false,
                };
                x = ((x << 1) | u32::from(low)) & size.mask();
            } else {
                let bit = x & 1 != 0;
                self.mark(CARRY, bit);
                let high = match op {
                    1 => bit,
                    3 => cf,
                    7 => x & sign != 0,
                    _ => false,
                };
                x = (x >> 1) | if high { sign } else { 0 };
            }
        }
        if op >= 4 {
            self.szp(size, x);
        }
        self.mark(OVERFLOW, (orig ^ x) & sign != 0);
        x
    }
    pub(super) fn product(&mut self, size: Size, a: u32, b: u32, signed: bool) -> u64 {
        let p = if signed {
            (i64::from(size.signed(a)) * i64::from(size.signed(b))) as u64
        } else {
            u64::from(a) * u64::from(b)
        };
        let fits = if signed {
            i64::from(size.signed(p as u32)) == p as i64
        } else {
            p <= u64::from(size.mask())
        };
        self.mark(OVERFLOW | CARRY, !fits);
        p
    }
    pub(super) fn multiply(&mut self, size: Size, x: u32, signed: bool) {
        let p = self.product(size, self.reg(AX, size), x, signed);
        if size == Byte {
            self.set(AX, Word, p as u32);
        } else {
            self.set(AX, size, p as u32);
            self.set(DX, size, (p >> (8 * size.bytes())) as u32);
        }
    }
    pub(super) fn divide(&mut self, size: Size, x: u32, signed: bool) -> Result<(), Halt> {
        if x == 0 {
            return Err(Halt::Crashed);
        }
        let n = if size == Byte {
            u64::from(self.reg(AX, Word))
        } else {
            u64::from(self.reg(AX, size)) | (u64::from(self.reg(DX, size)) << (8 * size.bytes()))
        };
        let (q, r) = if signed {
            let a = match size {
                Byte => i64::from(n as i16),
                Word => i64::from(n as i32),
                Long => n as i64,
            };
            let b = i64::from(size.signed(x));
            let v = a.checked_div(b).ok_or(Halt::Crashed)?;
            if v != i64::from(size.signed(v as u32)) {
                return Err(Halt::Crashed);
            }
            (v as u32, (a % b) as u32)
        } else {
            let v = n / u64::from(x);
            if v > u64::from(size.mask()) {
                return Err(Halt::Crashed);
            }
            (v as u32, (n % u64::from(x)) as u32)
        };
        self.set(AX, size, q);
        self.set(if size == Byte { 4 } else { DX }, size, r);
        Ok(())
    }
}
