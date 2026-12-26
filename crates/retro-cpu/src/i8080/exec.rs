//! The 8080's instructions.

use super::{
    A, ALWAYS_SET, AUX_CARRY, Bus, CARRY, CONDITION_FLAGS, Cpu, F, H, L, PARITY, SIGN, ZERO,
};

/// S, Z and P of a byte, bit 1 included.
static SZP: [u8; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let value = i as u8;
        let mut flags = (value & SIGN) | ALWAYS_SET;
        if value == 0 {
            flags |= ZERO;
        }
        if value.count_ones().is_multiple_of(2) {
            flags |= PARITY;
        }
        table[i] = flags;
        i += 1;
    }
    table
};

impl Cpu {
    // ---- bus cycles ----

    /// An operand byte: at PC, or from the bus during an interrupt acknowledge.
    #[inline(always)]
    fn arg<B: Bus>(&mut self, bus: &mut B) -> u8 {
        if self.acknowledging {
            return bus.interrupt_ack();
        }
        let value = bus.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        value
    }

    #[inline(always)]
    fn arg16<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let low = self.arg(bus);
        let high = self.arg(bus);
        u16::from_le_bytes([low, high])
    }

    /// Pushes the high byte, then the low one.
    #[inline(always)]
    pub(super) fn push<B: Bus>(&mut self, bus: &mut B, value: u16) {
        let [low, high] = value.to_le_bytes();
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, high);
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, low);
    }

    #[inline(always)]
    fn pop<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let low = bus.read(self.sp);
        self.sp = self.sp.wrapping_add(1);
        let high = bus.read(self.sp);
        self.sp = self.sp.wrapping_add(1);
        u16::from_le_bytes([low, high])
    }

    // ---- registers ----

    /// BC, DE, HL or SP by the pair field (bits 4–5 of the opcode).
    #[inline(always)]
    fn pair(&self, n: u8) -> u16 {
        match n & 3 {
            0 => self.bc(),
            1 => self.de(),
            2 => self.hl(),
            _ => self.sp,
        }
    }

    #[inline(always)]
    fn set_pair(&mut self, n: u8, value: u16) {
        match n & 3 {
            0 => self.set_bc(value),
            1 => self.set_de(value),
            2 => self.set_hl(value),
            _ => self.sp = value,
        }
    }

    /// Condition code `cc` (0 to 7: NZ, Z, NC, C, PO, PE, P, M).
    #[inline(always)]
    fn condition(&self, cc: u8) -> bool {
        let set = self.regs[F] & CONDITION_FLAGS[usize::from((cc >> 1) & 3)] != 0;
        set == (cc & 1 != 0)
    }

    // ---- arithmetic and logic ----

    /// One of the eight operations of the ALU block (bits 3–5 of the opcode) on A: ADD, ADC,
    /// SUB, SBB, ANA, XRA, ORA, CMP.
    #[inline(always)]
    fn alu(&mut self, operation: u8, value: u8) {
        let a = u32::from(self.regs[A]);
        let v = u32::from(value);
        let carry = u32::from(self.regs[F] & CARRY);
        let operation = operation & 7;
        match operation {
            0 | 1 => {
                let carry = if operation == 1 { carry } else { 0 };
                let result = a + v + carry;
                self.regs[F] = SZP[(result & 0xff) as usize]
                    | ((result >> 8) as u8 & CARRY)
                    | ((a ^ v ^ result) as u8 & AUX_CARRY);
                self.regs[A] = result as u8;
            }
            2 | 3 | 7 => {
                let carry = if operation == 3 { carry } else { 0 };
                let result = a.wrapping_sub(v).wrapping_sub(carry);
                self.regs[F] = SZP[(result & 0xff) as usize]
                    | ((result >> 8) as u8 & CARRY)
                    | (!(a ^ v ^ result) as u8 & AUX_CARRY);
                if operation != 7 {
                    self.regs[A] = result as u8;
                }
            }
            4 => {
                let half = ((a | v) << 1) as u8 & AUX_CARRY;
                self.regs[A] &= value;
                self.regs[F] = SZP[usize::from(self.regs[A])] | half;
            }
            5 => {
                self.regs[A] ^= value;
                self.regs[F] = SZP[usize::from(self.regs[A])];
            }
            _ => {
                self.regs[A] |= value;
                self.regs[F] = SZP[usize::from(self.regs[A])];
            }
        }
    }

    #[inline(always)]
    fn inr(&mut self, value: u8) -> u8 {
        let result = value.wrapping_add(1);
        let half = if value & 0x0f == 0x0f { AUX_CARRY } else { 0 };
        self.regs[F] = (self.regs[F] & CARRY) | SZP[usize::from(result)] | half;
        result
    }

    #[inline(always)]
    fn dcr(&mut self, value: u8) -> u8 {
        let result = value.wrapping_sub(1);
        let half = if value & 0x0f != 0 { AUX_CARRY } else { 0 };
        self.regs[F] = (self.regs[F] & CARRY) | SZP[usize::from(result)] | half;
        result
    }

    fn daa(&mut self) {
        let a = self.regs[A];
        let f = self.regs[F];
        let mut result = a;
        if f & AUX_CARRY != 0 || a & 0x0f > 9 {
            result = result.wrapping_add(0x06);
        }
        if f & CARRY != 0 || a > 0x99 {
            result = result.wrapping_add(0x60);
        }
        self.regs[F] = (f & CARRY)
            | u8::from(a > 0x99)
            | ((a ^ result) & AUX_CARRY)
            | SZP[usize::from(result)];
        self.regs[A] = result;
    }

    /// The rotations: the carry alone changes.
    #[inline(always)]
    fn rotate(&mut self, result: u8, carry: u8) {
        self.regs[A] = result;
        self.regs[F] = (self.regs[F] & !CARRY) | carry;
    }

    /// A call to `address` when `taken`: 11 states, 17 taken.
    #[inline(always)]
    fn call<B: Bus>(&mut self, bus: &mut B, taken: bool) -> u32 {
        let address = self.arg16(bus);
        if taken {
            self.push(bus, self.pc);
            self.pc = address;
            17
        } else {
            11
        }
    }

    // ---- instructions ----

    /// Runs the instruction of opcode `op`, fetched: returns its clock cycles.
    #[inline]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(super) fn execute<B: Bus>(&mut self, bus: &mut B, op: u8) -> u32 {
        match op {
            // NOP, and its undocumented copies
            0x00 | 0x08 | 0x10 | 0x18 | 0x20 | 0x28 | 0x30 | 0x38 => 4,
            // LXI rp,nn
            0x01 | 0x11 | 0x21 | 0x31 => {
                let value = self.arg16(bus);
                self.set_pair(op >> 4, value);
                10
            }
            // STAX B; STAX D
            0x02 | 0x12 => {
                bus.write(self.pair(op >> 4), self.regs[A]);
                7
            }
            // INX rp
            0x03 | 0x13 | 0x23 | 0x33 => {
                self.set_pair(op >> 4, self.pair(op >> 4).wrapping_add(1));
                5
            }
            // DCX rp
            0x0b | 0x1b | 0x2b | 0x3b => {
                self.set_pair(op >> 4, self.pair(op >> 4).wrapping_sub(1));
                5
            }
            // INR r
            0x04 | 0x0c | 0x14 | 0x1c | 0x24 | 0x2c | 0x3c => {
                let r = usize::from((op >> 3) & 7);
                self.regs[r] = self.inr(self.regs[r]);
                5
            }
            // DCR r
            0x05 | 0x0d | 0x15 | 0x1d | 0x25 | 0x2d | 0x3d => {
                let r = usize::from((op >> 3) & 7);
                self.regs[r] = self.dcr(self.regs[r]);
                5
            }
            // INR M
            0x34 => {
                let hl = self.hl();
                let value = bus.read(hl);
                let value = self.inr(value);
                bus.write(hl, value);
                10
            }
            // DCR M
            0x35 => {
                let hl = self.hl();
                let value = bus.read(hl);
                let value = self.dcr(value);
                bus.write(hl, value);
                10
            }
            // MVI r,n
            0x06 | 0x0e | 0x16 | 0x1e | 0x26 | 0x2e | 0x3e => {
                self.regs[usize::from((op >> 3) & 7)] = self.arg(bus);
                7
            }
            // MVI M,n
            0x36 => {
                let value = self.arg(bus);
                bus.write(self.hl(), value);
                10
            }
            // RLC
            0x07 => {
                let a = self.regs[A];
                self.rotate(a.rotate_left(1), a >> 7);
                4
            }
            // RRC
            0x0f => {
                let a = self.regs[A];
                self.rotate(a.rotate_right(1), a & 1);
                4
            }
            // RAL
            0x17 => {
                let a = self.regs[A];
                self.rotate((a << 1) | (self.regs[F] & CARRY), a >> 7);
                4
            }
            // RAR
            0x1f => {
                let a = self.regs[A];
                self.rotate((a >> 1) | (self.regs[F] << 7), a & 1);
                4
            }
            // DAD rp
            0x09 | 0x19 | 0x29 | 0x39 => {
                let result = u32::from(self.hl()) + u32::from(self.pair(op >> 4));
                self.set_hl(result as u16);
                self.regs[F] = (self.regs[F] & !CARRY) | (result >> 16) as u8;
                10
            }
            // LDAX B; LDAX D
            0x0a | 0x1a => {
                self.regs[A] = bus.read(self.pair(op >> 4));
                7
            }
            // SHLD nn
            0x22 => {
                let address = self.arg16(bus);
                bus.write(address, self.regs[L]);
                bus.write(address.wrapping_add(1), self.regs[H]);
                16
            }
            // LHLD nn
            0x2a => {
                let address = self.arg16(bus);
                self.regs[L] = bus.read(address);
                self.regs[H] = bus.read(address.wrapping_add(1));
                16
            }
            // STA nn
            0x32 => {
                let address = self.arg16(bus);
                bus.write(address, self.regs[A]);
                13
            }
            // LDA nn
            0x3a => {
                let address = self.arg16(bus);
                self.regs[A] = bus.read(address);
                13
            }
            // DAA
            0x27 => {
                self.daa();
                4
            }
            // CMA: no flags.
            0x2f => {
                self.regs[A] = !self.regs[A];
                4
            }
            // STC
            0x37 => {
                self.regs[F] |= CARRY;
                4
            }
            // CMC
            0x3f => {
                self.regs[F] ^= CARRY;
                4
            }
            // HLT: the PC stays on it.
            0x76 => {
                self.pc = self.pc.wrapping_sub(1);
                self.halted = true;
                7
            }
            // MOV r,r'; MOV r,M; MOV M,r
            0x40..=0x7f => {
                let destination = usize::from((op >> 3) & 7);
                let source = usize::from(op & 7);
                if source == 6 {
                    self.regs[destination] = bus.read(self.hl());
                    7
                } else if destination == 6 {
                    bus.write(self.hl(), self.regs[source]);
                    7
                } else {
                    self.regs[destination] = self.regs[source];
                    5
                }
            }
            // ADD, ADC, SUB, SBB, ANA, XRA, ORA, CMP with r or M
            0x80..=0xbf => {
                let source = usize::from(op & 7);
                if source == 6 {
                    let value = bus.read(self.hl());
                    self.alu(op >> 3, value);
                    7
                } else {
                    self.alu(op >> 3, self.regs[source]);
                    4
                }
            }
            // Rcc
            0xc0 | 0xc8 | 0xd0 | 0xd8 | 0xe0 | 0xe8 | 0xf0 | 0xf8 => {
                if self.condition(op >> 3) {
                    self.pc = self.pop(bus);
                    11
                } else {
                    5
                }
            }
            // POP B, D, H
            0xc1 | 0xd1 | 0xe1 => {
                let value = self.pop(bus);
                self.set_pair(op >> 4, value);
                10
            }
            // POP PSW
            0xf1 => {
                let value = self.pop(bus);
                self.set_psw(value);
                10
            }
            // Jcc nn: 10 states taken or not
            0xc2 | 0xca | 0xd2 | 0xda | 0xe2 | 0xea | 0xf2 | 0xfa => {
                let address = self.arg16(bus);
                if self.condition(op >> 3) {
                    self.pc = address;
                }
                10
            }
            // JMP nn, and its undocumented copy CB
            0xc3 | 0xcb => {
                self.pc = self.arg16(bus);
                10
            }
            // Ccc nn
            0xc4 | 0xcc | 0xd4 | 0xdc | 0xe4 | 0xec | 0xf4 | 0xfc => {
                let taken = self.condition(op >> 3);
                self.call(bus, taken)
            }
            // CALL nn, and its undocumented copies DD, ED, FD
            0xcd | 0xdd | 0xed | 0xfd => self.call(bus, true),
            // PUSH B, D, H
            0xc5 | 0xd5 | 0xe5 => {
                self.push(bus, self.pair(op >> 4));
                11
            }
            // PUSH PSW
            0xf5 => {
                self.push(bus, self.psw());
                11
            }
            // ADI, ACI, SUI, SBI, ANI, XRI, ORI, CPI
            0xc6 | 0xce | 0xd6 | 0xde | 0xe6 | 0xee | 0xf6 | 0xfe => {
                let value = self.arg(bus);
                self.alu(op >> 3, value);
                7
            }
            // RST n
            0xc7 | 0xcf | 0xd7 | 0xdf | 0xe7 | 0xef | 0xf7 | 0xff => {
                self.push(bus, self.pc);
                self.pc = u16::from(op & 0x38);
                11
            }
            // RET, and its undocumented copy D9
            0xc9 | 0xd9 => {
                self.pc = self.pop(bus);
                10
            }
            // OUT n
            0xd3 => {
                let port = self.arg(bus);
                bus.output(u16::from_be_bytes([port, port]), self.regs[A]);
                10
            }
            // IN n
            0xdb => {
                let port = self.arg(bus);
                self.regs[A] = bus.input(u16::from_be_bytes([port, port]));
                10
            }
            // XTHL
            0xe3 => {
                let low = bus.read(self.sp);
                let high = bus.read(self.sp.wrapping_add(1));
                bus.write(self.sp.wrapping_add(1), self.regs[H]);
                bus.write(self.sp, self.regs[L]);
                self.regs[H] = high;
                self.regs[L] = low;
                18
            }
            // PCHL
            0xe9 => {
                self.pc = self.hl();
                5
            }
            // XCHG
            0xeb => {
                let de = self.de();
                self.set_de(self.hl());
                self.set_hl(de);
                4
            }
            // DI
            0xf3 => {
                self.inte = false;
                4
            }
            // SPHL
            0xf9 => {
                self.sp = self.hl();
                5
            }
            // EI
            0xfb => {
                self.inte = true;
                self.after_ei = true;
                4
            }
        }
    }
}
