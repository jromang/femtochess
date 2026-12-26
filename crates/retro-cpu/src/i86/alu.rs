//! The arithmetic and logic of both chips, with the flags they leave: the decimal adjustments, the
//! shifts, the multiplications and divisions.

use super::{AX, Bus, Cpu, DX, timing as t};

/// Even parity of each byte.
pub(super) static PARITY_TABLE: [bool; 256] = {
    let mut table = [false; 256];
    let mut i = 0;
    while i < 256 {
        table[i] = (i as u8).count_ones().is_multiple_of(2);
        i += 1;
    }
    table
};

/// A byte adjusted after an addition (`add`) or a subtraction of decimal digits, from its carry out
/// of the low digit and out of the byte: the result, and whether each digit was corrected.
pub(super) fn adjusted(value: u8, half: bool, carry: bool, add: bool) -> (u8, bool, bool) {
    let low = half || value & 0x0f > 9;
    let high = carry || value > if half { 0x9f } else { 0x99 };
    let correction = u8::from(low) * 6 + u8::from(high) * 0x60;
    let value = if add {
        value.wrapping_add(correction)
    } else {
        value.wrapping_sub(correction)
    };
    (value, low, high)
}

impl<const NEC: bool> Cpu<NEC> {
    #[inline(always)]
    pub(super) fn set_szp8(&mut self, value: u32) {
        self.sign = value as u8 as i8 as u16;
        self.zero = u16::from(value as u8);
        self.parity = value as u8;
    }

    #[inline(always)]
    fn set_szp16(&mut self, value: u32) {
        self.sign = value as u16;
        self.zero = value as u16;
        self.parity = value as u8;
    }

    // ---- Arithmetic, as MAME's macros ----

    #[inline(always)]
    fn add8(&mut self, dst: u32, src: u32, carry: u32) -> u8 {
        let res = dst + src + carry;
        self.overflow = (res ^ src) & (res ^ dst) & 0x80;
        self.aux = (res ^ src ^ dst) & 0x10;
        self.carry = res & 0x100;
        self.set_szp8(res);
        res as u8
    }

    #[inline(always)]
    fn add16(&mut self, dst: u32, src: u32, carry: u32) -> u16 {
        let res = dst + src + carry;
        self.overflow = (res ^ src) & (res ^ dst) & 0x8000;
        self.aux = (res ^ src ^ dst) & 0x10;
        self.carry = res & 0x10000;
        self.set_szp16(res);
        res as u16
    }

    #[inline(always)]
    pub(super) fn sub8(&mut self, dst: u32, src: u32, borrow: u32) -> u8 {
        let res = dst.wrapping_sub(src).wrapping_sub(borrow);
        self.overflow = (dst ^ src) & (dst ^ res) & 0x80;
        self.aux = (res ^ src ^ dst) & 0x10;
        self.carry = res & 0x100;
        self.set_szp8(res);
        res as u8
    }

    #[inline(always)]
    pub(super) fn sub16(&mut self, dst: u32, src: u32, borrow: u32) -> u16 {
        let res = dst.wrapping_sub(src).wrapping_sub(borrow);
        self.overflow = (dst ^ src) & (dst ^ res) & 0x8000;
        self.aux = (res ^ src ^ dst) & 0x10;
        self.carry = res & 0x10000;
        self.set_szp16(res);
        res as u16
    }

    #[inline(always)]
    pub(super) fn logic8(&mut self, res: u32) -> u8 {
        self.carry = 0;
        self.overflow = 0;
        self.aux = 0;
        self.set_szp8(res);
        res as u8
    }

    #[inline(always)]
    pub(super) fn logic16(&mut self, res: u32) -> u16 {
        self.carry = 0;
        self.overflow = 0;
        self.aux = 0;
        self.set_szp16(res);
        res as u16
    }

    /// The ALU operation of bits 3–5 of an opcode (ADD, OR, ADC, SBB, AND, SUB, XOR, CMP) on
    /// bytes; the result (CMP's is not stored).
    #[inline(always)]
    pub(super) fn alu8(&mut self, operation: u8, dst: u8, src: u8) -> u8 {
        let (d, s) = (u32::from(dst), u32::from(src));
        match operation & 7 {
            0 => self.add8(d, s, 0),
            1 => self.logic8(d | s),
            2 => {
                let c = u32::from(self.cf());
                self.add8(d, s, c)
            }
            3 => {
                let c = u32::from(self.cf());
                self.sub8(d, s, c)
            }
            4 => self.logic8(d & s),
            6 => self.logic8(d ^ s),
            _ => self.sub8(d, s, 0),
        }
    }

    /// The ALU operation of bits 3–5 of an opcode on words.
    #[inline(always)]
    pub(super) fn alu16(&mut self, operation: u8, dst: u16, src: u16) -> u16 {
        let (d, s) = (u32::from(dst), u32::from(src));
        match operation & 7 {
            0 => self.add16(d, s, 0),
            1 => self.logic16(d | s),
            2 => {
                let c = u32::from(self.cf());
                self.add16(d, s, c)
            }
            3 => {
                let c = u32::from(self.cf());
                self.sub16(d, s, c)
            }
            4 => self.logic16(d & s),
            6 => self.logic16(d ^ s),
            _ => self.sub16(d, s, 0),
        }
    }

    #[inline(always)]
    pub(super) fn inc8(&mut self, value: u8) -> u8 {
        let (tmp, res) = (u32::from(value), u32::from(value) + 1);
        self.overflow = u32::from(value == 0x7f);
        self.aux = (res ^ tmp ^ 1) & 0x10;
        self.set_szp8(res);
        res as u8
    }

    #[inline(always)]
    pub(super) fn dec8(&mut self, value: u8) -> u8 {
        let (tmp, res) = (u32::from(value), u32::from(value).wrapping_sub(1));
        self.overflow = u32::from(value == 0x80);
        self.aux = (res ^ tmp ^ 1) & 0x10;
        self.set_szp8(res);
        res as u8
    }

    #[inline(always)]
    pub(super) fn inc16(&mut self, value: u16) -> u16 {
        let (tmp, res) = (u32::from(value), u32::from(value) + 1);
        self.overflow = u32::from(value == 0x7fff);
        self.aux = (res ^ tmp ^ 1) & 0x10;
        self.set_szp16(res);
        res as u16
    }

    #[inline(always)]
    pub(super) fn dec16(&mut self, value: u16) -> u16 {
        let (tmp, res) = (u32::from(value), u32::from(value).wrapping_sub(1));
        self.overflow = u32::from(value == 0x8000);
        self.aux = (res ^ tmp ^ 1) & 0x10;
        self.set_szp16(res);
        res as u16
    }

    /// DAA (`add`) or DAS, as real 8086s and V20s do them (SingleStepTests): both digits' corrections
    /// follow from the value before either. MAME's `ADJ4` differs where no decimal digits lead.
    pub(super) fn decimal_adjust(&mut self, add: bool) {
        let (al, low, high) = adjusted(self.al(), self.af(), self.cf(), add);
        self.aux = low.into();
        self.carry = high.into();
        self.set_al(al);
        self.set_szp8(u32::from(al));
    }

    /// AAA (`add`) or AAS. MAME's `ADJB` has the 8086 change AH by 2 when AL overflows; real ones
    /// change it by 1 (SingleStepTests), as the V20 does.
    pub(super) fn ascii_adjust(&mut self, add: bool) {
        let (mut al, mut ah) = (self.al(), self.ah());
        let adjust = self.af() || al & 0x0f > 9;
        if adjust && add {
            al = al.wrapping_add(6);
            ah = ah.wrapping_add(1);
        } else if adjust {
            al = al.wrapping_sub(6);
            ah = ah.wrapping_sub(1);
        }
        self.aux = adjust.into();
        self.carry = adjust.into();
        self.set_al(al & 0x0f);
        self.set_ah(ah);
    }

    /// The 8086's shifts and rotations (0xD0 to 0xD3), MAME's way: by one, the overflow flag set
    /// (cleared by SAR); by CL, the count not masked, the overflow flag left.
    pub(super) fn i86_shift<B: Bus>(&mut self, bus: &mut B, value: u32, word: bool, by_cl: bool) {
        let (sign, mask, carry_bit) = if word {
            (0x8000u32, 0xffffu32, 0x10000u32)
        } else {
            (0x80, 0xff, 0x100)
        };
        let count = if by_cl {
            let c = self.r8(1);
            let mem_base = if word {
                t::ROT_M16_BASE
            } else {
                t::ROT_M8_BASE
            };
            self.ckm(t::ROT_REG_BASE, mem_base, 0, 0);
            self.clk(t::ROT_REG_BIT * u32::from(c));
            if c == 0 {
                return;
            }
            u32::from(c)
        } else {
            // MAME counts a word in memory as a byte.
            self.ckm(t::ROT_REG_1, t::ROT_M8_1, 0, 0);
            1
        };
        let operation = self.reg_field();
        let mut dst = value;
        match operation {
            0 => {
                for _ in 0..count {
                    self.carry = dst & sign;
                    dst = ((dst << 1) | u32::from(self.cf())) & mask;
                }
            }
            1 => {
                for _ in 0..count {
                    self.carry = dst & 1;
                    dst = (dst >> 1) | if self.cf() { sign } else { 0 };
                }
            }
            2 => {
                for _ in 0..count {
                    dst = (dst << 1) | u32::from(self.cf());
                    self.carry = dst & carry_bit;
                    dst &= mask;
                }
            }
            3 => {
                for _ in 0..count {
                    dst |= if self.cf() { carry_bit } else { 0 };
                    self.carry = dst & 1;
                    dst >>= 1;
                }
            }
            4 | 6 => {
                let shifted = if count >= 32 { 0 } else { dst << count };
                self.carry = shifted & carry_bit;
                dst = shifted & mask;
            }
            5 => {
                for _ in 0..count.min(32) {
                    self.carry = dst & 1;
                    dst >>= 1;
                }
            }
            _ => {
                for _ in 0..count.min(32) {
                    self.carry = dst & 1;
                    dst = (dst >> 1) | (dst & sign);
                }
            }
        }
        if operation >= 4 {
            if word {
                self.set_szp16(dst);
            } else {
                self.set_szp8(dst);
            }
        }
        if !by_cl {
            self.overflow = if operation == 7 {
                0
            } else {
                (value ^ dst) & sign
            };
        }
        if word {
            self.put_back_rm16(bus, dst as u16);
        } else {
            self.put_back_rm8(bus, dst as u8);
        }
    }

    /// The V20's shifts and rotations (MAME's `shift_rotate`): the overflow flag set by a
    /// shift by one only; each step of a rotation by more than one 1 cycle, a shift `count`
    /// cycles; the SAL encoding (/6) does nothing.
    pub(super) fn nec_shift<B: Bus>(
        &mut self,
        bus: &mut B,
        value: u32,
        count: u8,
        word: bool,
        one: bool,
    ) {
        // 6 is not documented, and does what 4 does.
        let operation = match self.reg_field() {
            6 => 4,
            operation => operation,
        };
        let (sign, mask) = if word {
            (0x8000u32, 0xffffu32)
        } else {
            (0x80, 0xff)
        };
        if operation >= 4 {
            self.clk(u32::from(count));
        }
        let mut value = value;
        for _ in 0..count {
            let before = value;
            let carry = u32::from(self.cf());
            match operation {
                0 => {
                    self.carry = value & sign;
                    value = (value << 1) | u32::from(self.cf());
                }
                1 => {
                    self.carry = value & 1;
                    value = (value >> 1) | if self.cf() { sign } else { 0 };
                }
                2 => {
                    self.carry = value & sign;
                    value = (value << 1) | carry;
                }
                3 => {
                    self.carry = value & 1;
                    value = (value >> 1) | if carry != 0 { sign } else { 0 };
                }
                4 => {
                    self.carry = value & sign;
                    value <<= 1;
                }
                5 => {
                    self.carry = value & 1;
                    value >>= 1;
                }
                _ => {
                    self.carry = value & 1;
                    value = (value >> 1) | (value & sign);
                }
            }
            value &= mask;
            if one {
                self.overflow = if operation == 7 {
                    0
                } else {
                    (before ^ value) & sign
                };
            }
            if operation < 4 && !one {
                self.clk(1);
            }
        }
        if count != 0 && operation >= 4 {
            if word {
                self.set_szp16(value);
            } else {
                self.set_szp8(value);
            }
        }
        if word {
            self.put_back_rm16(bus, value as u16);
        } else {
            self.put_back_rm8(bus, value as u8);
        }
    }

    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(super) fn group_f6<B: Bus>(&mut self, bus: &mut B) {
        self.fetch_modrm(bus);
        let value = self.get_rm8(bus);
        match self.reg_field() {
            0 | 1 => {
                let src = self.fetch8(bus);
                let res = u32::from(value & src);
                self.carry = 0;
                self.overflow = 0;
                if NEC {
                    self.aux = 0;
                }
                self.set_szp8(res);
                self.ckm(t::ALU_RI8, t::ALU_MI8_RO, 4, 11);
            }
            2 => {
                self.put_back_rm8(bus, !value);
                self.ckm(t::NEGNOT_R8, t::NEGNOT_M8, 2, 16);
            }
            3 => {
                let res = self.sub8(0, u32::from(value), 0);
                self.put_back_rm8(bus, res);
                self.ckm(t::NEGNOT_R8, t::NEGNOT_M8, 2, 16);
            }
            4 => {
                let res = u16::from(self.al()) * u16::from(value);
                self.regs[AX] = res;
                let high = u32::from(self.ah() != 0);
                self.carry = high;
                self.overflow = high;
                if !NEC {
                    self.zero = res;
                }
                self.ckm(t::MUL_R8, t::MUL_M8, 30, 36);
            }
            5 => {
                let res = i16::from(self.al() as i8) * i16::from(value as i8);
                self.regs[AX] = res as u16;
                let flag = u32::from(res != i16::from(self.al() as i8));
                self.carry = flag;
                self.overflow = flag;
                if !NEC {
                    self.zero = res as u16;
                }
                self.ckm(t::IMUL_R8, t::IMUL_M8, 47, 57);
            }
            6 => {
                if value == 0 {
                    if NEC {
                        self.carry = 0;
                        self.overflow = 0;
                    }
                    self.interrupt(bus, Some(0));
                } else {
                    let ax = u32::from(self.regs[AX]);
                    let divisor = u32::from(value);
                    let (quotient, remainder) = (ax / divisor, ax % divisor);
                    let overflow = quotient > 0xff;
                    if NEC {
                        self.carry = u32::from(!overflow);
                        self.overflow = u32::from(!overflow);
                    }
                    if overflow {
                        self.interrupt(bus, Some(0));
                    } else {
                        self.set_al(quotient as u8);
                        self.set_ah(remainder as u8);
                        if !NEC {
                            self.zero = u16::from(quotient as u8);
                        }
                    }
                }
                self.ckm(t::DIV_R8, t::DIV_M8, 25, 35);
            }
            _ => {
                if value == 0 {
                    if NEC {
                        self.carry = 0;
                        self.overflow = 0;
                    }
                    self.interrupt(bus, Some(0));
                } else {
                    let ax = i32::from(self.regs[AX] as i16);
                    let divisor = i32::from(value as i8);
                    let (quotient, remainder) = (ax / divisor, ax % divisor);
                    let overflow = !(-0x7f..=0x7f).contains(&quotient);
                    if NEC {
                        self.carry = u32::from(!overflow);
                        self.overflow = u32::from(!overflow);
                    }
                    if overflow {
                        self.interrupt(bus, Some(0));
                    } else {
                        self.set_al(quotient as u8);
                        self.set_ah(remainder as u8);
                        if !NEC {
                            self.zero = u16::from(quotient as u8);
                        }
                    }
                }
                self.ckm(t::IDIV_R8, t::IDIV_M8, 43, 53);
            }
        }
    }

    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(super) fn group_f7<B: Bus>(&mut self, bus: &mut B) {
        self.fetch_modrm(bus);
        let value = self.get_rm16(bus);
        match self.reg_field() {
            0 | 1 => {
                let src = self.fetch16(bus);
                let res = u32::from(value & src);
                self.carry = 0;
                self.overflow = 0;
                if NEC {
                    self.aux = 0;
                }
                self.set_szp16(res);
                self.ckm(t::ALU_RI16, t::ALU_MI16_RO, 4, 11);
            }
            2 => {
                self.put_back_rm16(bus, !value);
                self.ckm(t::NEGNOT_R16, t::NEGNOT_M16, 2, 16);
            }
            3 => {
                let res = self.sub16(0, u32::from(value), 0);
                self.put_back_rm16(bus, res);
                self.ckm(t::NEGNOT_R16, t::NEGNOT_M16, 2, 16);
            }
            4 => {
                let res = u32::from(self.regs[AX]) * u32::from(value);
                self.regs[AX] = res as u16;
                self.regs[DX] = (res >> 16) as u16;
                let high = u32::from(self.regs[DX] != 0);
                self.carry = high;
                self.overflow = high;
                if !NEC {
                    self.zero = self.regs[AX] | self.regs[DX];
                }
                self.ckm(t::MUL_R16, t::MUL_M16, 30, 36);
            }
            5 => {
                let res = i32::from(self.regs[AX] as i16) * i32::from(value as i16);
                self.regs[AX] = res as u16;
                self.regs[DX] = (res >> 16) as u16;
                let flag = u32::from(res != i32::from(res as i16));
                self.carry = flag;
                self.overflow = flag;
                if !NEC {
                    self.zero = self.regs[AX] | self.regs[DX];
                }
                self.ckm(t::IMUL_R16, t::IMUL_M16, 47, 57);
            }
            6 => {
                if value == 0 {
                    if NEC {
                        self.carry = 0;
                        self.overflow = 0;
                    }
                    self.interrupt(bus, Some(0));
                } else {
                    let dividend = u32::from(self.regs[DX]) << 16 | u32::from(self.regs[AX]);
                    let divisor = u32::from(value);
                    let (quotient, remainder) = (dividend / divisor, dividend % divisor);
                    let overflow = quotient > 0xffff;
                    if NEC {
                        self.carry = u32::from(!overflow);
                        self.overflow = u32::from(!overflow);
                    }
                    if overflow {
                        self.interrupt(bus, Some(0));
                    } else {
                        self.regs[AX] = quotient as u16;
                        self.regs[DX] = remainder as u16;
                        if !NEC {
                            self.zero = quotient as u16;
                        }
                    }
                }
                self.ckm(t::DIV_R16, t::DIV_M16, 25, 35);
            }
            _ => {
                if value == 0 {
                    if NEC {
                        self.carry = 0;
                        self.overflow = 0;
                    }
                    self.interrupt(bus, Some(0));
                } else {
                    // 32-bit arithmetic (a 64-bit division is a library call on the target);
                    // the one quotient that does not fit, -2^31 / -1, overflows anyway.
                    let dividend =
                        (u32::from(self.regs[DX]) << 16 | u32::from(self.regs[AX])) as i32;
                    let divisor = i32::from(value as i16);
                    let (quotient, remainder) = match dividend.checked_div(divisor) {
                        Some(q) => (q, dividend.wrapping_rem(divisor)),
                        None => (i32::MIN, 0),
                    };
                    let overflow = !(-0x7fff..=0x7fff).contains(&quotient);
                    if NEC {
                        self.carry = u32::from(!overflow);
                        self.overflow = u32::from(!overflow);
                    }
                    if overflow {
                        self.interrupt(bus, Some(0));
                    } else {
                        self.regs[AX] = quotient as u16;
                        self.regs[DX] = remainder as u16;
                        if !NEC {
                            self.zero = quotient as u16;
                        }
                    }
                }
                self.ckm(t::IDIV_R16, t::IDIV_M16, 43, 53);
            }
        }
    }
}
