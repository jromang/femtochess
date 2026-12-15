//! Shifts and rotates: ASL/ASR, LSL/LSR, ROXL/ROXR, ROL/ROR, on a data register (count 1-8 or Dn modulo 64) or
//! a memory word (count 1). Flags per PRM 4 (each instruction's condition-code table). UM Table 8-8: register
//! forms take 6 + 2n (byte, word) or 8 + 2n (long) clocks; memory forms 8 + EA.

use crate::bus::Bus;
use crate::m68000::Timing;
use crate::m68000::cpu::{Cpu, Fault};
use crate::m68000::opcodes::{Shift, Sz};
use crate::m68000::ops::move_::src_field;

impl<T: Timing> Cpu<T> {
    /// Shifts `v` (at `sz`) `count` (0-63) times; returns the result and sets X, N, Z, V, C. The closed forms of
    /// `shift_bit_by_bit` (rc-m68k 0.4.2's loop), which ROXL and ROXR keep.
    #[inline(always)]
    fn shift(&mut self, kind: Shift, left: bool, v: u32, count: u32, sz: Sz) -> u32 {
        let n = count;
        let mask = sz.mask();
        let bits = sz.sign_bit() + 1;
        let v = v & mask;
        // The result, the carry (the last bit out, 0 when nothing shifts), overflow, and whether X follows the carry.
        let (r, c, overflow, sets_x) = match (kind, left) {
            (Shift::Rox, _) => return self.shift_bit_by_bit(kind, left, v, count, sz),
            _ if n == 0 => (v, 0, 0, false),
            (Shift::Ls | Shift::As, true) => {
                let r = if n >= bits { 0 } else { (v << n) & mask };
                let c = if n > bits { 0 } else { (v >> (bits - n)) & 1 };
                // ASL: the sign changed at some step, that is the top n + 1 bits (all of them and the zeros after)
                // are not all equal.
                let overflow = if kind == Shift::Ls {
                    0
                } else if n >= bits {
                    (v != 0) as u32
                } else {
                    let top = v >> (bits - 1 - n);
                    let ones = if n + 1 >= 32 {
                        u32::MAX
                    } else {
                        (1 << (n + 1)) - 1
                    };
                    (top != 0 && top != ones) as u32
                };
                (r, c, overflow, true)
            }
            (Shift::Ls, false) => {
                let r = if n >= bits { 0 } else { v >> n };
                let c = if n > bits { 0 } else { (v >> (n - 1)) & 1 };
                (r, c, 0, true)
            }
            (Shift::As, false) => {
                let signed = ((v << (32 - bits)) as i32) >> (32 - bits);
                let r = (signed >> n.min(31)) as u32 & mask;
                let c = if n > bits {
                    v >> (bits - 1)
                } else {
                    (v >> (n - 1)) & 1
                };
                (r, c, 0, true)
            }
            (Shift::Ro, true) => {
                let k = n % bits;
                let r = if k == 0 {
                    v
                } else {
                    ((v << k) | (v >> (bits - k))) & mask
                };
                (r, r & 1, 0, false)
            }
            (Shift::Ro, false) => {
                let k = n % bits;
                let r = if k == 0 {
                    v
                } else {
                    ((v >> k) | (v << (bits - k))) & mask
                };
                (r, r >> (bits - 1), 0, false)
            }
        };
        let x = if sets_x {
            (c as u16) << 4
        } else {
            self.sr() & 0x10
        };
        let n_flag = (r >> (bits - 1)) as u16;
        let z = (r == 0) as u16;
        self.set_ccr(x | n_flag << 3 | z << 2 | (overflow as u16) << 1 | c as u16);
        r
    }

    /// Shifts `v` (at `sz`) `count` times one bit at a time; returns the result and sets X, N, Z, V, C.
    #[inline(never)]
    fn shift_bit_by_bit(&mut self, kind: Shift, left: bool, v: u32, count: u32, sz: Sz) -> u32 {
        let msb = sz.msb();
        let mask = sz.mask();
        let mut v = v & mask;
        let old = self.sr() & 0x1F;
        let mut x = old & 0x10 != 0;
        let mut c = false;
        let mut overflow = false;
        for _ in 0..count {
            let out = if left { v & msb != 0 } else { v & 1 != 0 };
            v = match (kind, left) {
                (Shift::As | Shift::Ls, true) => (v << 1) & mask,
                (Shift::As, false) => (v >> 1) | (v & msb),
                (Shift::Ls, false) => v >> 1,
                (Shift::Ro, true) => ((v << 1) & mask) | out as u32,
                (Shift::Ro, false) => (v >> 1) | if out { msb } else { 0 },
                (Shift::Rox, true) => ((v << 1) & mask) | x as u32,
                (Shift::Rox, false) => (v >> 1) | if x { msb } else { 0 },
            };
            if kind == Shift::As && left && (v & msb != 0) != out {
                overflow = true;
            }
            c = out;
            if kind != Shift::Ro {
                x = out;
            }
        }
        if count == 0 && kind == Shift::Rox {
            c = x;
        }
        let mut ccr = if x { 0x10 } else { 0 };
        if v & msb != 0 {
            ccr |= 0x08;
        }
        if v == 0 {
            ccr |= 0x04;
        }
        if overflow {
            ccr |= 0x02;
        }
        if c {
            ccr |= 0x01;
        }
        self.set_sr((self.sr() & 0xFF00) | ccr);
        v
    }

    /// Register form: `1110 ccc d ss i tt rrr`.
    pub(crate) fn op_shift<B: Bus>(
        &mut self,
        bus: &mut B,
        op: u16,
        kind: Shift,
        sz: Sz,
    ) -> Result<(), Fault> {
        let left = op & 0x100 != 0;
        let field = ((op >> 9) & 7) as u32;
        let count = if op & 0x20 != 0 {
            self.d[field as usize] & 63
        } else if field == 0 {
            8
        } else {
            field
        };
        let r = (op & 7) as usize;
        let v = self.shift(kind, left, self.d[r], count, sz);
        self.d[r] = (self.d[r] & !sz.mask()) | v;
        self.prefetch_then_idle(bus, 2 * count + if sz == Sz::L { 4 } else { 2 })
    }

    /// Memory form: one bit of a word.
    pub(crate) fn op_shift_mem<B: Bus>(
        &mut self,
        bus: &mut B,
        op: u16,
        kind: Shift,
    ) -> Result<(), Fault> {
        let (m, r) = src_field(op);
        let dst = self.ea(bus, m, r, Sz::W, false)?;
        let d = self.read_loc(bus, dst, Sz::W)?;
        let v = self.shift(kind, op & 0x100 != 0, d, 1, Sz::W);
        self.prefetch_next(bus)?;
        self.write_loc(bus, dst, Sz::W, v)
    }
}
