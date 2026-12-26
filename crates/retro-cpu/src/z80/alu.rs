//! The Z80's arithmetic and logic, with the flags they leave.

use super::{A, CF, Cpu, F, HF, NF, PF, SF, XF, YF, YXF, ZF};

/// S, Z, Y and X of a byte, with P (even parity) or without.
const fn flag_table(parity: bool) -> [u8; 256] {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let value = i as u8;
        let mut flags = value & (SF | YF | XF);
        if value == 0 {
            flags |= ZF;
        }
        if parity && value.count_ones().is_multiple_of(2) {
            flags |= PF;
        }
        table[i] = flags;
        i += 1;
    }
    table
}

pub(super) static SZ53: [u8; 256] = flag_table(false);
pub(super) static SZ53P: [u8; 256] = flag_table(true);

impl Cpu {
    #[inline(always)]
    fn add8(&mut self, value: u8, carry: u8) {
        let a = u32::from(self.regs[A]);
        let v = u32::from(value);
        let result = a + v + u32::from(carry);
        let flags = SZ53[(result & 0xff) as usize]
            | ((result >> 8) as u8 & CF)
            | ((a ^ v ^ result) as u8 & HF)
            | ((((a ^ result) & (v ^ result)) >> 5) as u8 & PF);
        self.regs[A] = result as u8;
        self.set_flags(flags);
    }

    /// A − value − carry: the result, the flags set (X and Y from the result).
    #[inline(always)]
    pub(super) fn sub8(&mut self, value: u8, carry: u8) -> u8 {
        let a = u32::from(self.regs[A]);
        let v = u32::from(value);
        let result = a.wrapping_sub(v).wrapping_sub(u32::from(carry));
        let flags = SZ53[(result & 0xff) as usize]
            | NF
            | ((result >> 8) as u8 & CF)
            | ((a ^ v ^ result) as u8 & HF)
            | ((((a ^ v) & (a ^ result)) >> 5) as u8 & PF);
        self.set_flags(flags);
        result as u8
    }

    /// One of the eight operations of the ALU block (bits 3–5 of the opcode) on A.
    #[inline(always)]
    pub(super) fn alu(&mut self, operation: u8, value: u8) {
        match operation & 7 {
            0 => self.add8(value, 0),
            1 => self.add8(value, self.regs[F] & CF),
            2 => self.regs[A] = self.sub8(value, 0),
            3 => self.regs[A] = self.sub8(value, self.regs[F] & CF),
            4 => {
                self.regs[A] &= value;
                self.set_flags(SZ53P[usize::from(self.regs[A])] | HF);
            }
            5 => {
                self.regs[A] ^= value;
                self.set_flags(SZ53P[usize::from(self.regs[A])]);
            }
            6 => {
                self.regs[A] |= value;
                self.set_flags(SZ53P[usize::from(self.regs[A])]);
            }
            _ => {
                // CP: X and Y from the operand.
                self.sub8(value, 0);
                self.regs[F] = (self.regs[F] & !YXF) | (value & YXF);
            }
        }
    }

    #[inline(always)]
    pub(super) fn inc8(&mut self, value: u8) -> u8 {
        let result = value.wrapping_add(1);
        let mut flags = (self.regs[F] & CF) | SZ53[usize::from(result)];
        if result == 0x80 {
            flags |= PF;
        }
        if result & 0x0f == 0 {
            flags |= HF;
        }
        self.set_flags(flags);
        result
    }

    #[inline(always)]
    pub(super) fn dec8(&mut self, value: u8) -> u8 {
        let result = value.wrapping_sub(1);
        let mut flags = (self.regs[F] & CF) | SZ53[usize::from(result)] | NF;
        if result == 0x7f {
            flags |= PF;
        }
        if result & 0x0f == 0x0f {
            flags |= HF;
        }
        self.set_flags(flags);
        result
    }

    /// `ADD rr,rr'`: S, Z and P/V kept.
    #[inline(always)]
    pub(super) fn add16(&mut self, a: u16, b: u16) -> u16 {
        self.wz = a.wrapping_add(1);
        let (a, b) = (u32::from(a), u32::from(b));
        let result = a + b;
        let flags = (self.regs[F] & (SF | ZF | PF))
            | ((result >> 8) as u8 & YXF)
            | (((a ^ b ^ result) >> 8) as u8 & HF)
            | ((result >> 16) as u8 & CF);
        self.set_flags(flags);
        result as u16
    }

    /// `ADC HL,rr` and `SBC HL,rr`.
    pub(super) fn adc_sbc16(&mut self, value: u16, subtract: bool) {
        let hl = u32::from(self.hl());
        self.wz = self.hl().wrapping_add(1);
        let v = u32::from(value);
        let carry = u32::from(self.regs[F] & CF);
        let (result, overflow, n) = if subtract {
            let result = hl.wrapping_sub(v).wrapping_sub(carry);
            (result, (v ^ hl) & (hl ^ result) & 0x8000, NF)
        } else {
            let result = hl + v + carry;
            (result, !(v ^ hl) & (v ^ result) & 0x8000, 0)
        };
        let mut flags = ((result >> 8) as u8 & (SF | YXF))
            | (((hl ^ v ^ result) >> 8) as u8 & HF)
            | ((result >> 16) as u8 & CF)
            | n;
        if result & 0xffff == 0 {
            flags |= ZF;
        }
        if overflow != 0 {
            flags |= PF;
        }
        self.set_hl(result as u16);
        self.set_flags(flags);
    }

    pub(super) fn daa(&mut self) {
        let a = self.regs[A];
        let f = self.regs[F];
        let mut adjust = 0;
        if f & HF != 0 || a & 0x0f > 9 {
            adjust |= 0x06;
        }
        let carry = f & CF != 0 || a > 0x99;
        if carry {
            adjust |= 0x60;
        }
        let result = if f & NF != 0 {
            a.wrapping_sub(adjust)
        } else {
            a.wrapping_add(adjust)
        };
        let flags = (f & NF) | SZ53P[usize::from(result)] | ((a ^ result) & HF) | u8::from(carry);
        self.regs[A] = result;
        self.set_flags(flags);
    }

    /// RLCA, RRCA, RLA, RRA: S, Z and P kept.
    #[inline(always)]
    pub(super) fn rotate_a(&mut self, result: u8, carry: u8) {
        self.regs[A] = result;
        let flags = (self.regs[F] & (SF | ZF | PF)) | (result & YXF) | carry;
        self.set_flags(flags);
    }

    /// SCF and CCF: X and Y from A ORed with the flags unless the instruction before changed
    /// them (Q).
    #[inline(always)]
    pub(super) fn set_carry(&mut self, carry: bool, half: bool) {
        let f = self.regs[F];
        let yx = ((f & self.q) | self.regs[A]) & YXF;
        let flags = (f & (SF | ZF | PF)) | yx | if half { HF } else { 0 } | u8::from(carry);
        self.set_flags(flags);
    }

    /// The CB group's shifts and rotations (bits 3–5): RLC, RRC, RL, RR, SLA, SRA, SLL, SRL.
    #[inline(always)]
    pub(super) fn shift(&mut self, operation: u8, value: u8) -> u8 {
        let carry_in = self.regs[F] & CF;
        let (result, carry) = match operation & 7 {
            0 => (value.rotate_left(1), value >> 7),
            1 => (value.rotate_right(1), value & 1),
            2 => ((value << 1) | carry_in, value >> 7),
            3 => ((value >> 1) | (carry_in << 7), value & 1),
            4 => (value << 1, value >> 7),
            5 => ((value >> 1) | (value & 0x80), value & 1),
            6 => ((value << 1) | 1, value >> 7),
            _ => (value >> 1, value & 1),
        };
        self.set_flags(SZ53P[usize::from(result)] | carry);
        result
    }

    /// `BIT n`: X and Y from `yx` (the register, WZ's high byte, or the address's high byte).
    #[inline(always)]
    pub(super) fn bit(&mut self, n: u8, value: u8, yx: u8) {
        let tested = value & (1 << (n & 7));
        let mut flags = (self.regs[F] & CF) | HF | (yx & YXF) | (tested & SF);
        if tested == 0 {
            flags |= ZF | PF;
        }
        self.set_flags(flags);
    }
}
