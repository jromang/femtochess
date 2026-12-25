//! The operations, with the flags they leave.

use super::{Bus, Cpu, State, VECTOR_IRQ, model::Model, wdc_late};

impl<M: Model> Cpu<M> {
    // ---- Operations ----

    #[inline(always)]
    pub(super) fn nz(&mut self, value: u8) {
        self.n = value;
        self.z = value;
    }

    #[inline(always)]
    pub(super) fn ora(&mut self, value: u8) {
        self.a |= value;
        self.nz(self.a);
    }

    #[inline(always)]
    pub(super) fn and(&mut self, value: u8) {
        self.a &= value;
        self.nz(self.a);
    }

    #[inline(always)]
    pub(super) fn eor(&mut self, value: u8) {
        self.a ^= value;
        self.nz(self.a);
    }

    #[inline(always)]
    pub(super) fn lda(&mut self, value: u8) {
        self.a = value;
        self.nz(value);
    }

    #[inline(always)]
    pub(super) fn ldx(&mut self, value: u8) {
        self.x = value;
        self.nz(value);
    }

    #[inline(always)]
    pub(super) fn ldy(&mut self, value: u8) {
        self.y = value;
        self.nz(value);
    }

    #[inline(always)]
    fn compare(&mut self, register: u8, value: u8) {
        self.nz(register.wrapping_sub(value));
        self.c = register >= value;
    }

    #[inline(always)]
    pub(super) fn cmp(&mut self, value: u8) {
        self.compare(self.a, value);
    }

    #[inline(always)]
    pub(super) fn cpx(&mut self, value: u8) {
        self.compare(self.x, value);
    }

    #[inline(always)]
    pub(super) fn cpy(&mut self, value: u8) {
        self.compare(self.y, value);
    }

    #[inline(always)]
    pub(super) fn bit(&mut self, value: u8) {
        self.z = self.a & value;
        self.n = value;
        self.v = value << 1;
    }

    #[inline(always)]
    pub(super) fn asl(&mut self, value: u8) -> u8 {
        self.c = value & 0x80 != 0;
        let result = value << 1;
        self.nz(result);
        result
    }

    #[inline(always)]
    pub(super) fn lsr(&mut self, value: u8) -> u8 {
        self.c = value & 1 != 0;
        let result = value >> 1;
        self.nz(result);
        result
    }

    #[inline(always)]
    pub(super) fn rol(&mut self, value: u8) -> u8 {
        let result = (value << 1) | u8::from(self.c);
        self.c = value & 0x80 != 0;
        self.nz(result);
        result
    }

    #[inline(always)]
    pub(super) fn ror(&mut self, value: u8) -> u8 {
        let result = (value >> 1) | (u8::from(self.c) << 7);
        self.c = value & 1 != 0;
        self.nz(result);
        result
    }

    #[inline(always)]
    pub(super) fn inc(&mut self, value: u8) -> u8 {
        let result = value.wrapping_add(1);
        self.nz(result);
        result
    }

    #[inline(always)]
    pub(super) fn dec(&mut self, value: u8) -> u8 {
        let result = value.wrapping_sub(1);
        self.nz(result);
        result
    }

    /// Binary addition with carry (SBC adds the complement).
    #[inline(always)]
    fn add(&mut self, value: u8) {
        let a = self.a;
        let sum = u16::from(a) + u16::from(value) + u16::from(self.c);
        let result = sum as u8;
        self.v = !(a ^ value) & (a ^ result);
        self.c = sum > 0xff;
        self.a = result;
        self.nz(result);
    }

    /// ADC as the NMOS runs it (decimal mode with its flags).
    #[inline(always)]
    fn adc_nmos(&mut self, value: u8) {
        if self.d {
            self.adc_decimal(value);
        } else {
            self.add(value);
        }
    }

    /// SBC as the NMOS runs it.
    #[inline(always)]
    pub(super) fn sbc_nmos(&mut self, value: u8) {
        if self.d {
            self.sbc_decimal_nmos(value);
        } else {
            self.add(!value);
        }
    }

    /// MAME's `do_adc_d`: A and C decimal; Z from the binary sum; N and V from the intermediate
    /// high digit.
    #[inline(never)]
    fn adc_decimal(&mut self, value: u8) {
        let a = self.a;
        let carry = u8::from(self.c);
        let mut low = (a & 15) + (value & 15) + carry;
        if low > 9 {
            low += 6;
        }
        let mut high = (a >> 4) + (value >> 4) + u8::from(low > 15);
        let binary = a.wrapping_add(value).wrapping_add(carry);
        self.z = binary;
        self.n = if binary == 0 { 0 } else { (high & 8) << 4 };
        self.v = !(a ^ value) & (a ^ (high << 4));
        if high > 9 {
            high += 6;
        }
        self.c = high > 15;
        self.a = (high << 4) | (low & 15);
    }

    /// MAME's `do_sbc_d`: A decimal, the flags from the binary difference.
    #[inline(never)]
    fn sbc_decimal_nmos(&mut self, value: u8) {
        let a = self.a;
        let borrow = u8::from(!self.c);
        let difference = u16::from(a)
            .wrapping_sub(u16::from(value))
            .wrapping_sub(u16::from(borrow));
        let mut low = (a & 15).wrapping_sub(value & 15).wrapping_sub(borrow);
        let mut high = (a >> 4)
            .wrapping_sub(value >> 4)
            .wrapping_sub(u8::from((low as i8) < 0));
        let binary = difference as u8;
        self.nz(binary);
        self.v = (a ^ value) & (a ^ binary);
        self.c = difference & 0xff00 == 0;
        if (low as i8) < 0 {
            low = low.wrapping_sub(6);
        }
        if (high as i8) < 0 {
            high = high.wrapping_sub(6);
        }
        self.a = (high << 4) | (low & 15);
    }

    /// MAME's `do_sbc_cd`: the CMOS's decimal subtraction (N and Z set after).
    #[inline(never)]
    fn sbc_decimal_cmos(&mut self, value: u8) {
        let a = self.a;
        let borrow = u8::from(!self.c);
        let difference = u16::from(a)
            .wrapping_sub(u16::from(value))
            .wrapping_sub(u16::from(borrow));
        let low = (a & 15).wrapping_sub(value & 15).wrapping_sub(borrow);
        let high = (a >> 4)
            .wrapping_sub(value >> 4)
            .wrapping_sub(u8::from((low as i8) < 0));
        self.v = (a ^ value) & (a ^ difference as u8);
        self.c = difference & 0xff00 == 0;
        let mut result = (high << 4) | (low & 15);
        if (low as i8) < 0 {
            result = result.wrapping_sub(6);
        }
        if (high as i8) < 0 {
            result = result.wrapping_sub(0x60);
        }
        self.a = result;
    }

    /// ADC in mode `MODE`: the CMOS takes a cycle more in decimal mode (its N and Z then set
    /// from the result).
    #[inline(always)]
    pub(super) fn adc<const MODE: u8, B: Bus>(&mut self, bus: &mut B) -> u32 {
        let (value, cycles) = self.operand::<MODE, B>(bus);
        if !self.d {
            self.add(value);
            cycles
        } else if M::CMOS {
            self.adc_decimal(value);
            self.nz(self.a);
            self.decimal_cycle::<MODE, B>(bus);
            cycles + 1
        } else {
            self.adc_decimal(value);
            cycles
        }
    }

    /// SBC in mode `MODE`.
    #[inline(always)]
    pub(super) fn sbc<const MODE: u8, B: Bus>(&mut self, bus: &mut B) -> u32 {
        let (value, cycles) = self.operand::<MODE, B>(bus);
        if !self.d {
            self.add(!value);
            cycles
        } else if M::CMOS {
            self.sbc_decimal_cmos(value);
            self.nz(self.a);
            self.decimal_cycle::<MODE, B>(bus);
            cycles + 1
        } else {
            self.sbc_decimal_nmos(value);
            cycles
        }
    }

    /// The CMOS's decimal cycle: a dummy read of the next instruction byte (the W65C02S's own
    /// indexed modes read the last operand byte again).
    #[inline(always)]
    fn decimal_cycle<const MODE: u8, B: Bus>(&self, bus: &mut B) {
        if M::WDC && wdc_late(MODE) {
            Self::dummy(bus, self.pc.wrapping_sub(1));
        } else {
            self.dummy_pc(bus);
        }
    }

    /// A conditional branch; the cycles.
    #[inline(always)]
    pub(super) fn branch<B: Bus>(&mut self, bus: &mut B, taken: bool) -> u32 {
        let offset = self.arg(bus);
        if !taken {
            return 2;
        }
        2 + self.jump_relative(bus, offset)
    }

    /// A taken branch's extra cycles: the next byte read, then the target with the low byte
    /// carried but not the high one if a page is crossed.
    #[inline(always)]
    pub(super) fn jump_relative<B: Bus>(&mut self, bus: &mut B, offset: u8) -> u32 {
        self.dummy_pc(bus);
        let target = self.pc.wrapping_add(offset as i8 as u16);
        let crossed = (target ^ self.pc) >> 8 != 0;
        if crossed {
            Self::dummy(bus, (self.pc & 0xff00) | (target & 0x00ff));
        }
        self.pc = target;
        1 + u32::from(crossed)
    }

    /// BBR and BBS: branches if bit `bit` of a zero page byte is `set`.
    #[inline(always)]
    pub(super) fn branch_on_bit<B: Bus>(&mut self, bus: &mut B, bit: u8, set: bool) -> u32 {
        let address = self.zp(bus);
        let value = Self::read(bus, address);
        Self::dummy(bus, address);
        let offset = self.arg(bus);
        if (value >> bit) & 1 != u8::from(set) {
            return 5;
        }
        5 + self.jump_relative(bus, offset)
    }

    /// RMB and SMB: the zero page byte changed by `f`.
    #[inline(always)]
    pub(super) fn modify_bit<B: Bus>(&mut self, bus: &mut B, f: impl FnOnce(u8) -> u8) -> u32 {
        let address = self.zp(bus);
        self.modify_at(bus, address, address, |_, value| f(value));
        5
    }

    /// TSB: Z from A AND the byte, A's bits set in it.
    #[inline(always)]
    pub(super) fn tsb(&mut self, value: u8) -> u8 {
        self.z = self.a & value;
        value | self.a
    }

    /// TRB: Z from A AND the byte, A's bits cleared in it.
    #[inline(always)]
    pub(super) fn trb(&mut self, value: u8) -> u8 {
        self.z = self.a & value;
        value & !self.a
    }

    /// An implied instruction of 2 cycles: the next byte read.
    #[inline(always)]
    pub(super) fn implied<B: Bus>(&mut self, bus: &mut B, f: impl FnOnce(&mut Self)) -> u32 {
        self.dummy_pc(bus);
        f(self);
        2
    }

    /// CLI, SEI, PLP: the I flag as the interrupts see it changes after the next look.
    #[inline(always)]
    pub(super) fn set_i_late(&mut self, i: bool) {
        self.i = i;
        self.update_attention();
    }

    pub(super) fn php<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.dummy_pc(bus);
        self.push(bus, self.p());
        3
    }

    pub(super) fn plp<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.before_pull(bus);
        let p = self.pull(bus);
        let seen = self.seen_i;
        self.set_flags(p);
        self.seen_i = seen;
        self.update_attention();
        4
    }

    #[inline(always)]
    pub(super) fn push_register<B: Bus>(&mut self, bus: &mut B, value: u8) -> u32 {
        self.dummy_pc(bus);
        self.push(bus, value);
        3
    }

    #[inline(always)]
    pub(super) fn pull_register<B: Bus>(&mut self, bus: &mut B) -> u8 {
        self.before_pull(bus);
        let value = self.pull(bus);
        self.nz(value);
        value
    }

    pub(super) fn brk<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.dummy_pc(bus);
        self.pc = self.pc.wrapping_add(1);
        self.push(bus, (self.pc >> 8) as u8);
        self.push(bus, self.pc as u8);
        self.push(bus, self.p());
        self.i = true;
        self.seen_i = true;
        if M::CMOS {
            self.d = false;
        }
        self.update_attention();
        self.pc = Self::read16(bus, VECTOR_IRQ);
        7
    }

    pub(super) fn rti<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.dummy_pc(bus);
        if !M::WDC {
            Self::dummy(bus, 0x0100 | u16::from(self.s));
        }
        let p = self.pull(bus);
        self.set_flags(p);
        self.seen_i = self.i;
        self.update_attention();
        let low = self.pull(bus);
        let high = self.pull(bus);
        if M::WDC {
            self.dummy_pc(bus);
        }
        self.pc = u16::from_le_bytes([low, high]);
        6
    }

    #[inline(always)]
    pub(super) fn rts<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.before_pull(bus);
        let low = self.pull(bus);
        let high = self.pull(bus);
        if M::WDC {
            self.dummy_pc(bus);
            self.pc = u16::from_le_bytes([low, high]);
        } else {
            self.pc = u16::from_le_bytes([low, high]);
            self.dummy_pc(bus);
        }
        self.pc = self.pc.wrapping_add(1);
        6
    }

    #[inline(always)]
    pub(super) fn jsr<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let low = self.arg(bus);
        Self::dummy(bus, 0x0100 | u16::from(self.s));
        self.push(bus, (self.pc >> 8) as u8);
        self.push(bus, self.pc as u8);
        let high = bus.fetch_arg(self.pc & M::ADDRESS_MASK);
        self.pc = u16::from_le_bytes([low, high]);
        6
    }

    #[inline(always)]
    pub(super) fn jmp<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let low = self.arg(bus);
        let high = bus.fetch_arg(self.pc & M::ADDRESS_MASK);
        self.pc = u16::from_le_bytes([low, high]);
        3
    }

    /// JMP (abs): the NMOS takes the high byte from the pointer's page; the CMOS a cycle more.
    pub(super) fn jmp_indirect<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let pointer = self.abs(bus);
        if M::WDC {
            Self::dummy(bus, self.pc.wrapping_sub(1));
        }
        let low = Self::read(bus, pointer);
        let next = (pointer & 0xff00) | (pointer.wrapping_add(1) & 0x00ff);
        if M::CMOS {
            if !M::WDC {
                Self::dummy(bus, next);
            }
            let high = Self::read(bus, pointer.wrapping_add(1));
            self.pc = u16::from_le_bytes([low, high]);
            6
        } else {
            let high = Self::read(bus, next);
            self.pc = u16::from_le_bytes([low, high]);
            5
        }
    }

    /// JMP (abs,X), CMOS.
    pub(super) fn jmp_indexed_indirect<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let (pointer, _) = self.abs_indexed::<true, B>(bus, self.x);
        self.pc = Self::read16(bus, pointer);
        6
    }

    /// The NMOS's KIL: a few reads, then locked up until a reset.
    pub(super) fn kil<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.dummy_pc(bus);
        self.pc = self.pc.wrapping_add(1);
        Self::dummy(bus, 0xffff);
        Self::dummy(bus, 0xfffe);
        Self::dummy(bus, 0xfffe);
        self.state = State::Jammed;
        self.attention = true;
        5
    }

    /// WAI: waits for an interrupt line unless one is already active.
    pub(super) fn wai<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.dummy_pc(bus);
        self.dummy_pc(bus);
        if !self.nmi_pending && !self.irq {
            self.state = State::Waiting;
            self.attention = true;
        }
        3
    }

    pub(super) fn stp(&mut self) -> u32 {
        self.state = State::Stopped;
        self.attention = true;
        1
    }

    // ---- NOPs ----

    /// A NOP with an immediate operand: the operand read and ignored.
    #[inline(always)]
    pub(super) fn nop_immediate<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.dummy_pc(bus);
        self.pc = self.pc.wrapping_add(1);
        2
    }

    /// A NOP reading a zero page byte.
    #[inline(always)]
    pub(super) fn nop_zp<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let address = self.zp(bus);
        Self::dummy(bus, address);
        3
    }

    #[inline(always)]
    pub(super) fn nop_zpx<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let address = self.zp_indexed(bus, self.x);
        Self::dummy(bus, address);
        4
    }

    /// The NMOS's NOP `abs,X`: 4 cycles, 5 across a page.
    pub(super) fn nop_abx<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let (address, crossed) = self.abs_indexed::<false, B>(bus, self.x);
        Self::dummy(bus, address);
        4 + crossed
    }

    /// The CMOS's NOP `abs,X` (0xDC, 0xFC): 4 cycles.
    pub(super) fn nop_abx_cmos<B: Bus>(&mut self, bus: &mut B) -> u32 {
        if M::WDC {
            self.dummy_pc(bus);
            self.pc = self.pc.wrapping_add(1);
            self.dummy_pc(bus);
            self.dummy_pc(bus);
            self.pc = self.pc.wrapping_add(1);
        } else {
            let low = self.arg(bus);
            let high = self.arg(bus);
            let sum = u16::from(low) + u16::from(self.x);
            Self::dummy(bus, (u16::from(high) << 8) | (sum & 0xff));
        }
        4
    }

    /// The CMOS's 0x5C: 8 cycles.
    pub(super) fn nop_5c<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.dummy_pc(bus);
        self.pc = self.pc.wrapping_add(1);
        self.dummy_pc(bus);
        self.pc = self.pc.wrapping_add(1);
        for _ in 0..5 {
            self.dummy_pc(bus);
        }
        8
    }

    // ---- NMOS undocumented ----

    /// SHA, SHX, SHY, SHS: `value` AND (the base's high byte + 1) written at the indexed address,
    /// whose high byte becomes that value when a page is crossed.
    #[inline(always)]
    pub(super) fn store_high<B: Bus>(&mut self, bus: &mut B, base: u16, index: u8, value: u8) {
        let stored = value & ((base >> 8) as u8).wrapping_add(1);
        let address = base.wrapping_add(u16::from(index));
        let address = if (address ^ base) & 0xff00 != 0 {
            (address & 0x00ff) | (u16::from(stored) << 8)
        } else {
            address
        };
        Self::write(bus, address, stored);
    }

    /// The base of `abs,Y` or `abs,X` with its extra cycle, for the SH* stores.
    #[inline(always)]
    pub(super) fn abs_base<B: Bus>(&mut self, bus: &mut B, index: u8) -> u16 {
        let low = self.arg(bus);
        let high = self.arg(bus);
        let sum = u16::from(low) + u16::from(index);
        self.fix_up(bus, high, sum);
        u16::from_le_bytes([low, high])
    }

    pub(super) fn sha_izy<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let pointer = self.arg(bus);
        let low = Self::read(bus, u16::from(pointer));
        let high = Self::read(bus, u16::from(pointer.wrapping_add(1)));
        let sum = u16::from(low) + u16::from(self.y);
        self.fix_up(bus, high, sum);
        let base = u16::from_le_bytes([low, high]);
        self.store_high(bus, base, self.y, self.a & self.x);
        6
    }

    /// ARR: AND, then ROR with the NMOS's odd flags (decimal mode its own).
    pub(super) fn arr(&mut self, value: u8) {
        let a = self.a & value;
        let carry = u8::from(self.c) << 7;
        if self.d {
            let mut result = (a >> 1) | carry;
            self.nz(result);
            self.v = (result ^ a) << 1;
            if (a & 0x0f) >= 0x05 {
                result = (result.wrapping_add(6) & 0x0f) | (result & 0xf0);
            }
            self.c = (a & 0xf0) >= 0x50;
            if self.c {
                result = result.wrapping_add(0x60);
            }
            self.a = result;
        } else {
            let result = (a >> 1) | carry;
            self.nz(result);
            // C is bit 6, V bit 6 XOR bit 5.
            self.c = result & 0x40 != 0;
            self.v = ((result << 1) ^ (result << 2)) & 0x80;
            self.a = result;
        }
    }

    /// SBX (AXS): X = (A AND X) - value, C as a compare.
    pub(super) fn sbx(&mut self, value: u8) {
        let x = self.x & self.a;
        self.c = x >= value;
        self.x = x.wrapping_sub(value);
        self.nz(self.x);
    }

    /// LAS as MAME runs it: A = value OR `$51`, X = `$FF`, N and Z from the value.
    pub(super) fn las(&mut self, value: u8) {
        self.a = value | 0x51;
        self.x = 0xff;
        self.nz(value);
    }

    // The NMOS's combined read-modify-write operations.

    #[inline(always)]
    pub(super) fn slo(&mut self, value: u8) -> u8 {
        let result = self.asl(value);
        self.ora(result);
        result
    }

    #[inline(always)]
    pub(super) fn rla(&mut self, value: u8) -> u8 {
        let result = self.rol(value);
        self.and(result);
        result
    }

    #[inline(always)]
    pub(super) fn sre(&mut self, value: u8) -> u8 {
        let result = self.lsr(value);
        self.eor(result);
        result
    }

    #[inline(always)]
    pub(super) fn rra(&mut self, value: u8) -> u8 {
        let result = self.ror(value);
        self.adc_nmos(result);
        result
    }

    #[inline(always)]
    pub(super) fn dcp(&mut self, value: u8) -> u8 {
        let result = value.wrapping_sub(1);
        self.cmp(result);
        result
    }

    #[inline(always)]
    pub(super) fn isb(&mut self, value: u8) -> u8 {
        let result = value.wrapping_add(1);
        self.sbc_nmos(result);
        result
    }

    #[inline(always)]
    pub(super) fn lax(&mut self, value: u8) {
        self.a = value;
        self.x = value;
        self.nz(value);
    }

    #[inline(always)]
    pub(super) fn anc(&mut self, value: u8) {
        self.and(value);
        self.c = self.a & 0x80 != 0;
    }
}
