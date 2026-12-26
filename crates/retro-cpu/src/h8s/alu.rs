use super::{Byte, C, Cpu, H, Halt, Long, N, V, Width, Word, Z};

impl Cpu {
    #[inline(always)]
    pub(super) fn nz(&mut self, w: Width, x: u32) {
        self.ccr = (self.ccr & !(N | Z | V))
            | ((x >> (w.bits() - 4)) as u8 & N)
            | if x == 0 { Z } else { 0 };
    }

    #[inline(always)]
    pub(super) fn logical(&mut self, w: Width, d: u8, y: u32, op: u8) {
        let x = self.reg(w, d);
        let v = match op {
            4 => x | y,
            5 => x ^ y,
            6 => x & y,
            _ => y,
        };
        self.nz(w, v);
        self.put(w, d, v);
    }

    // Half carry is at bit 4, 12 or 28. Compare and NEG share subtraction.
    #[inline(always)]
    fn sum(&mut self, w: Width, x: u32, y: u32, sub: bool, extend: bool) -> u32 {
        let c = u32::from(extend && self.ccr & C != 0);
        let sticky = extend && self.ccr & Z == 0;
        let (raw, carry) = if sub {
            (
                x.wrapping_sub(y).wrapping_sub(c),
                x < y || (x == y && c != 0),
            )
        } else {
            (
                x.wrapping_add(y).wrapping_add(c),
                x > w.mask() - y || (x == w.mask() - y && c != 0),
            )
        };
        let v = raw & w.mask();
        let overflow = (x ^ v) & if sub { x ^ y } else { !(x ^ y) };
        self.nz(w, v);
        self.ccr = self.ccr & !(C | H)
            | u8::from(carry)
            | ((overflow >> (w.bits() - 2)) as u8 & V)
            | (((x ^ y ^ v) >> (w.bits() - 4)) as u8 & 1) << 5;
        if sticky {
            self.ccr &= !Z;
        }
        v
    }

    #[inline(always)]
    pub(super) fn arithmetic(
        &mut self,
        w: Width,
        d: u8,
        y: u32,
        sub: bool,
        extend: bool,
        store: bool,
    ) {
        let v = self.sum(w, self.reg(w, d), y, sub, extend);
        if store {
            self.put(w, d, v);
        }
    }

    pub(super) fn inc(&mut self, w: Width, d: u8, step: u32, sub: bool) {
        let keep = self.ccr & (H | C);
        self.arithmetic(w, d, step, sub, false, true);
        self.ccr = (self.ccr & !(H | C)) | keep;
    }

    pub(super) fn decimal(&mut self, d: u8, sub: bool) {
        let x = self.reg(Byte, d);
        let lo = if self.ccr & H != 0 || (!sub && x & 15 > 9) {
            6
        } else {
            0
        };
        let hi = if self.ccr & C != 0 || (!sub && x + lo > 0x9f) {
            0x60
        } else {
            0
        };
        let adj = if sub { (256 - lo - hi) & 255 } else { lo + hi };
        self.arithmetic(Byte, d, adj, false, false, true);
    }

    pub(super) fn unary(&mut self, op: u8, n: u8) -> Result<(), Halt> {
        let w = match n >> 4 & 3 {
            0 => Byte,
            1 => Word,
            3 if n & 8 == 0 => Long,
            _ => return Err(Halt::Crashed),
        };
        let x = self.reg(w, n);
        if op == 0x17 {
            let v = match n >> 6 {
                0 => !x & w.mask(),
                1 if w == Word => x & 255,
                1 if w == Long => x & 65535,
                2 => {
                    let v = self.sum(w, 0, x, true, false);
                    self.put(w, n, v);
                    return Ok(());
                }
                3 if w == Word => Byte.signed(x) as u32 & 65535,
                3 if w == Long => Word.signed(x) as u32,
                _ => return Err(Halt::Crashed),
            };
            self.put(w, n, v);
            self.nz(w, v);
            return Ok(());
        }
        let sign = 1 << (w.bits() - 1);
        let mut v = x;
        let mut carry = self.ccr & C != 0;
        let mut overflow = false;
        for _ in 0..=u8::from(n & 64 != 0) {
            let left = op & 1 == 0;
            let out = v & if left { sign } else { 1 } != 0;
            let bit = match (op, n & 128 != 0) {
                (0x10, _) | (0x11, false) => false,
                (0x11, true) => v & sign != 0,
                (_, true) => out,
                (_, false) => carry,
            };
            carry = out;
            v = if left {
                (v << 1 | u32::from(bit)) & w.mask()
            } else {
                v >> 1 | if bit { sign } else { 0 }
            };
            overflow |= op == 0x10 && n & 128 != 0 && out != (v & sign != 0);
        }
        self.nz(w, v);
        self.ccr = self.ccr & !C | u8::from(carry) | u8::from(overflow) << 1;
        self.put(w, n, v);
        Ok(())
    }

    pub(super) fn multiply(&mut self, op: u8, n: u8, signed: bool) -> u32 {
        let (src, dst) = if op & 2 == 0 {
            (Byte, Word)
        } else {
            (Word, Long)
        };
        let x = self.reg(dst, n);
        let y = self.reg(src, n >> 4);
        let long = dst == Long;
        let ticks = if long && (signed || op & 1 == 0) {
            20
        } else {
            12
        };
        let v = if op & 1 == 0 {
            if signed {
                let v = (src.signed(x) * src.signed(y)) as u32 & dst.mask();
                let keep = self.ccr & V;
                self.nz(dst, v);
                self.ccr |= keep;
                v
            } else {
                (x & src.mask()) * y
            }
        } else {
            self.ccr &= !(N | Z);
            if y == 0 {
                self.ccr |= Z;
                return ticks;
            }
            let (q, r) = if signed {
                let (x, y) = (dst.signed(x), src.signed(y));
                let q = x.wrapping_div(y);
                if q < 0 {
                    self.ccr |= N;
                }
                (q as u32, x.wrapping_rem(y) as u32)
            } else {
                if src.signed(y) < 0 {
                    self.ccr |= N;
                }
                (x / y, x % y)
            };
            (r << src.bits()) | (q & src.mask())
        };
        self.put(dst, n, v);
        ticks
    }
}
