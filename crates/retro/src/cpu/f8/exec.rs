//! The F8's instructions.

use super::{Bus, CARRY, Cpu, H, ICB, J, K, LONG, OVERFLOW, Q, SHORT, SIGN, ZERO};

impl Cpu {
    /// Runs one instruction, then takes an interrupt if one is requested and the ICB allows it,
    /// unless the instruction is a privileged one (`PK`, `PI`, `POP`, `JMP`, `EI`, `LR W,J`,
    /// `OUT`, `OUTS 4` to `15`), after which the next instruction always runs first. Returns the
    /// clock cycles it took: the instruction's machine cycles, the fetch of the next opcode among
    /// them, and 24 more for an interrupt.
    ///
    /// The opcodes are matched by exact values, not ranges: values compile to one jump table,
    /// ranges to chains of comparisons. Always inlined: in the machine's loop, the step saves and
    /// restores no host registers; each call site is a copy of the core, so a machine calls it
    /// from its loop only.
    #[inline(always)]
    #[expect(clippy::manual_range_patterns, reason = "each opcode by its name")]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(crate) fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let op = self.immediate(bus);
        let cycles = match op {
            // LR A,KU / KL / QU / QL
            0x00 | 0x01 | 0x02 | 0x03 => {
                self.a = self.scratchpad[usize::from(op) + K];
                SHORT
            }
            // LR KU / KL / QU / QL,A
            0x04 | 0x05 | 0x06 | 0x07 => {
                self.scratchpad[usize::from(op & 3) + K] = self.a;
                SHORT
            }
            // LR K,P
            0x08 => {
                self.set_pair(K, self.pc1);
                2 * LONG + SHORT
            }
            // LR P,K
            0x09 => {
                self.pc1 = self.pair(K);
                2 * LONG + SHORT
            }
            // LR A,IS
            0x0a => {
                self.a = self.isar;
                SHORT
            }
            // LR IS,A
            0x0b => {
                self.isar = self.a & 0x3f;
                SHORT
            }
            // PK
            0x0c => {
                self.pc1 = self.pc0;
                self.pc0 = self.pair(K);
                return self.privileged(2 * LONG + SHORT);
            }
            // LR P0,Q
            0x0d => {
                self.pc0 = self.pair(Q);
                2 * LONG + SHORT
            }
            // LR Q,DC
            0x0e => {
                self.set_pair(Q, self.dc0);
                2 * LONG + SHORT
            }
            // LR DC,Q
            0x0f => {
                self.dc0 = self.pair(Q);
                2 * LONG + SHORT
            }
            // LR DC,H
            0x10 => {
                self.dc0 = self.pair(H);
                2 * LONG + SHORT
            }
            // LR H,DC
            0x11 => {
                self.set_pair(H, self.dc0);
                2 * LONG + SHORT
            }
            // SR 1, SL 1, SR 4, SL 4: the bits shifted out are lost, carry and overflow clear.
            0x12 => {
                self.a = self.logic(self.a >> 1);
                SHORT
            }
            0x13 => {
                self.a = self.logic(self.a << 1);
                SHORT
            }
            0x14 => {
                self.a = self.logic(self.a >> 4);
                SHORT
            }
            0x15 => {
                self.a = self.logic(self.a << 4);
                SHORT
            }
            // LM
            0x16 => {
                self.a = self.load(bus);
                LONG + SHORT
            }
            // ST
            0x17 => {
                bus.write(self.dc0, self.a);
                self.dc0 = self.dc0.wrapping_add(1);
                LONG + SHORT
            }
            // COM
            0x18 => {
                self.a = self.logic(!self.a);
                SHORT
            }
            // LNK: adds the carry.
            0x19 => {
                self.a = if self.w & CARRY != 0 {
                    self.add(self.a, 1, 0)
                } else {
                    self.logic(self.a)
                };
                SHORT
            }
            // DI
            0x1a => {
                self.w &= !ICB;
                2 * SHORT
            }
            // EI
            0x1b => {
                self.w |= ICB;
                return self.privileged(2 * SHORT);
            }
            // POP
            0x1c => {
                self.pc0 = self.pc1;
                return self.privileged(2 * SHORT);
            }
            // LR W,J
            0x1d => {
                self.w = self.scratchpad[J] & 0x1f;
                return self.privileged(2 * SHORT);
            }
            // LR J,W
            0x1e => {
                self.scratchpad[J] = self.w;
                SHORT
            }
            // INC
            0x1f => {
                self.a = self.add(self.a, 1, 0);
                SHORT
            }
            // LI
            0x20 => {
                self.a = self.immediate(bus);
                LONG + SHORT
            }
            // NI
            0x21 => {
                let value = self.immediate(bus);
                self.a = self.logic(self.a & value);
                LONG + SHORT
            }
            // OI
            0x22 => {
                let value = self.immediate(bus);
                self.a = self.logic(self.a | value);
                LONG + SHORT
            }
            // XI
            0x23 => {
                let value = self.immediate(bus);
                self.a = self.logic(self.a ^ value);
                LONG + SHORT
            }
            // AI
            0x24 => {
                let value = self.immediate(bus);
                self.a = self.add(self.a, value, 0);
                LONG + SHORT
            }
            // CI: the flags of the operand minus A, A unchanged.
            0x25 => {
                let value = self.immediate(bus);
                self.add(!self.a, value, 1);
                LONG + SHORT
            }
            // IN
            0x26 => {
                let port = self.immediate(bus);
                let value = bus.port_read(port);
                self.a = self.logic(value);
                2 * LONG + SHORT
            }
            // OUT
            0x27 => {
                let port = self.immediate(bus);
                bus.port_write(port, self.a);
                return self.privileged(2 * LONG + SHORT);
            }
            // PI: a call; A keeps the address's high byte.
            0x28 => {
                let high = self.immediate(bus);
                let low = bus.read(self.pc0);
                self.a = high;
                self.pc1 = self.pc0.wrapping_add(1);
                self.pc0 = u16::from_be_bytes([high, low]);
                return self.privileged(3 * LONG + 2 * SHORT);
            }
            // JMP: A keeps the address's high byte.
            0x29 => {
                let high = self.immediate(bus);
                let low = bus.read(self.pc0);
                self.a = high;
                self.pc0 = u16::from_be_bytes([high, low]);
                return self.privileged(3 * LONG + SHORT);
            }
            // DCI
            0x2a => {
                let high = self.immediate(bus);
                let low = self.immediate(bus);
                self.dc0 = u16::from_be_bytes([high, low]);
                2 * LONG + 3 * SHORT
            }
            // NOP
            0x2b => SHORT,
            // XDC
            0x2c => {
                std::mem::swap(&mut self.dc0, &mut self.dc1);
                2 * SHORT
            }
            // DS r: the carry is set unless the register was 0.
            0x30 | 0x31 | 0x32 | 0x33 | 0x34 | 0x35 | 0x36 | 0x37 | 0x38 | 0x39 | 0x3a | 0x3b
            | 0x3c | 0x3d | 0x3e => {
                let r = self.register(op);
                self.scratchpad[r] = self.add(self.scratchpad[r], 0xff, 0);
                LONG
            }
            // LR A,r
            0x40 | 0x41 | 0x42 | 0x43 | 0x44 | 0x45 | 0x46 | 0x47 | 0x48 | 0x49 | 0x4a | 0x4b
            | 0x4c | 0x4d | 0x4e => {
                let r = self.register(op);
                self.a = self.scratchpad[r];
                SHORT
            }
            // LR r,A
            0x50 | 0x51 | 0x52 | 0x53 | 0x54 | 0x55 | 0x56 | 0x57 | 0x58 | 0x59 | 0x5a | 0x5b
            | 0x5c | 0x5d | 0x5e => {
                let r = self.register(op);
                self.scratchpad[r] = self.a;
                SHORT
            }
            // LISU
            0x60 | 0x61 | 0x62 | 0x63 | 0x64 | 0x65 | 0x66 | 0x67 => {
                self.isar = (self.isar & 0x07) | (op & 0x07) << 3;
                SHORT
            }
            // LISL
            0x68 | 0x69 | 0x6a | 0x6b | 0x6c | 0x6d | 0x6e | 0x6f => {
                self.isar = (self.isar & 0x38) | (op & 0x07);
                SHORT
            }
            // LIS
            0x70 | 0x71 | 0x72 | 0x73 | 0x74 | 0x75 | 0x76 | 0x77 | 0x78 | 0x79 | 0x7a | 0x7b
            | 0x7c | 0x7d | 0x7e | 0x7f => {
                self.a = op & 0x0f;
                SHORT
            }
            // BT: branches if any of the tested flags (sign, carry, zero) is set.
            0x80 | 0x81 | 0x82 | 0x83 | 0x84 | 0x85 | 0x86 | 0x87 => {
                SHORT + self.branch(bus, (self.w & op & 0x07) != 0) + SHORT
            }
            // AM
            0x88 => {
                let value = self.load(bus);
                self.a = self.add(self.a, value, 0);
                LONG + SHORT
            }
            // AMD
            0x89 => {
                let value = self.load(bus);
                self.a = self.add_decimal(self.a, value);
                LONG + SHORT
            }
            // NM
            0x8a => {
                let value = self.load(bus);
                self.a = self.logic(self.a & value);
                LONG + SHORT
            }
            // OM
            0x8b => {
                let value = self.load(bus);
                self.a = self.logic(self.a | value);
                LONG + SHORT
            }
            // XM
            0x8c => {
                let value = self.load(bus);
                self.a = self.logic(self.a ^ value);
                LONG + SHORT
            }
            // CM: the flags of the memory byte minus A, A unchanged.
            0x8d => {
                let value = self.load(bus);
                self.add(!self.a, value, 1);
                LONG + SHORT
            }
            // ADC: DC0 adds A, signed.
            0x8e => {
                self.dc0 = self.dc0.wrapping_add_signed(i16::from(self.a as i8));
                LONG + SHORT
            }
            // BR7: branches unless the ISAR's lower 3 bits are all set.
            0x8f => self.branch(bus, self.isar & 0x07 != 0x07) + SHORT,
            // BF: branches if all the tested flags (sign, carry, zero, overflow) are clear.
            0x90 | 0x91 | 0x92 | 0x93 | 0x94 | 0x95 | 0x96 | 0x97 | 0x98 | 0x99 | 0x9a | 0x9b
            | 0x9c | 0x9d | 0x9e | 0x9f => {
                SHORT + self.branch(bus, (self.w & op & 0x0f) == 0) + SHORT
            }
            // INS 0, 1
            0xa0 | 0xa1 => {
                let value = bus.port_read(op & 0x0f);
                self.a = self.logic(value);
                2 * SHORT
            }
            // INS 4 to 15
            0xa4 | 0xa5 | 0xa6 | 0xa7 | 0xa8 | 0xa9 | 0xaa | 0xab | 0xac | 0xad | 0xae | 0xaf => {
                let value = bus.port_read(op & 0x0f);
                self.a = self.logic(value);
                2 * LONG + SHORT
            }
            // OUTS 0, 1
            0xb0 | 0xb1 => {
                bus.port_write(op & 0x0f, self.a);
                2 * SHORT
            }
            // OUTS 4 to 15
            0xb4 | 0xb5 | 0xb6 | 0xb7 | 0xb8 | 0xb9 | 0xba | 0xbb | 0xbc | 0xbd | 0xbe | 0xbf => {
                bus.port_write(op & 0x0f, self.a);
                return self.privileged(2 * LONG + SHORT);
            }
            // AS r
            0xc0 | 0xc1 | 0xc2 | 0xc3 | 0xc4 | 0xc5 | 0xc6 | 0xc7 | 0xc8 | 0xc9 | 0xca | 0xcb
            | 0xcc | 0xcd | 0xce => {
                let r = self.register(op);
                self.a = self.add(self.a, self.scratchpad[r], 0);
                SHORT
            }
            // ASD r
            0xd0 | 0xd1 | 0xd2 | 0xd3 | 0xd4 | 0xd5 | 0xd6 | 0xd7 | 0xd8 | 0xd9 | 0xda | 0xdb
            | 0xdc | 0xdd | 0xde => {
                let r = self.register(op);
                self.a = self.add_decimal(self.a, self.scratchpad[r]);
                2 * SHORT
            }
            // XS r
            0xe0 | 0xe1 | 0xe2 | 0xe3 | 0xe4 | 0xe5 | 0xe6 | 0xe7 | 0xe8 | 0xe9 | 0xea | 0xeb
            | 0xec | 0xed | 0xee => {
                let r = self.register(op);
                self.a = self.logic(self.a ^ self.scratchpad[r]);
                SHORT
            }
            // NS r
            0xf0 | 0xf1 | 0xf2 | 0xf3 | 0xf4 | 0xf5 | 0xf6 | 0xf7 | 0xf8 | 0xf9 | 0xfa | 0xfb
            | 0xfc | 0xfd | 0xfe => {
                let r = self.register(op);
                self.a = self.logic(self.a & self.scratchpad[r]);
                SHORT
            }
            // Undefined: a no-operation (the 0x3F of the DS row takes DS's long cycle).
            0x2d | 0x2e | 0x2f | 0x3f | 0x4f | 0x5f | 0xa2 | 0xa3 | 0xb2 | 0xb3 | 0xcf | 0xdf
            | 0xef | 0xff => {
                self.illegal = Some(self.pc0.wrapping_sub(1));
                if op == 0x3f { LONG } else { SHORT }
            }
        };
        if self.w & ICB != 0
            && let Some(vector) = bus.interrupt()
        {
            // ROMC 10, 1C, 0F, 13: four long cycles; the device's vector replaces PC0, which
            // goes to PC1 (the next instruction is not fetched yet).
            self.pc1 = self.pc0;
            self.pc0 = vector;
            self.w &= !ICB;
            return self.privileged(cycles + 4 * LONG);
        }
        self.cycles += u64::from(cycles);
        cycles
    }

    /// Ends an instruction without looking at the interrupt request.
    fn privileged(&mut self, cycles: u32) -> u32 {
        self.cycles += u64::from(cycles);
        cycles
    }

    /// The byte at PC0, PC0 then past it.
    fn immediate<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let value = bus.read(self.pc0);
        self.pc0 = self.pc0.wrapping_add(1);
        value
    }

    /// The byte at DC0, DC0 then past it.
    fn load<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let value = bus.read(self.dc0);
        self.dc0 = self.dc0.wrapping_add(1);
        value
    }

    /// A relative branch's operand: if taken, PC0 adds it, signed (it counts from its own
    /// address), otherwise PC0 skips it. Returns the cycle it took.
    fn branch<B: Bus>(&mut self, bus: &mut B, taken: bool) -> u32 {
        if taken {
            let displacement = bus.read(self.pc0) as i8;
            self.pc0 = self.pc0.wrapping_add_signed(i16::from(displacement));
            LONG
        } else {
            self.pc0 = self.pc0.wrapping_add(1);
            SHORT
        }
    }

    /// The scratchpad register an opcode's lower 4 bits name: 0 to 11 directly; 12 the one the
    /// ISAR names; 13 and 14 the same, the ISAR then incremented or decremented within its bank.
    fn register(&mut self, op: u8) -> usize {
        let r = op & 0x0f;
        if r < 12 {
            return usize::from(r);
        }
        let isar = self.isar & 0x3f;
        match r {
            13 => self.isar = (isar & 0x38) | (isar.wrapping_add(1) & 0x07),
            14 => self.isar = (isar & 0x38) | (isar.wrapping_sub(1) & 0x07),
            _ => {}
        }
        usize::from(isar)
    }

    pub(super) fn pair(&self, high: usize) -> u16 {
        u16::from_be_bytes([self.scratchpad[high], self.scratchpad[high + 1]])
    }

    fn set_pair(&mut self, high: usize, value: u16) {
        [self.scratchpad[high], self.scratchpad[high + 1]] = value.to_be_bytes();
    }

    /// The sign and zero flags of `value`.
    fn sign_zero(value: u8) -> u8 {
        (u8::from(value < 0x80) * SIGN) | (u8::from(value == 0) * ZERO)
    }

    /// Sets the sign and zero flags of a logical result and clears carry and overflow.
    fn logic(&mut self, value: u8) -> u8 {
        self.w = (self.w & !(OVERFLOW | ZERO | CARRY | SIGN)) | Cpu::sign_zero(value);
        value
    }

    /// Adds, with a carry in, setting the four flags.
    fn add(&mut self, n: u8, m: u8, carry: u8) -> u8 {
        let sum = u16::from(n) + u16::from(m) + u16::from(carry);
        let result = sum as u8;
        let mut w = (self.w & !(OVERFLOW | ZERO | CARRY | SIGN)) | Cpu::sign_zero(result);
        if sum > 0xff {
            w |= CARRY;
        }
        if (n ^ result) & (m ^ result) & 0x80 != 0 {
            w |= OVERFLOW;
        }
        self.w = w;
        result
    }

    /// The decimal add of `AMD` and `ASD`: the augend has had 0x66 added beforehand (the
    /// program's job), the flags are those of the binary sum, and each digit that did not carry
    /// gives back its 6 (adds 0xA, its carry suppressed).
    fn add_decimal(&mut self, augend: u8, addend: u8) -> u8 {
        let sum = self.add(augend, addend, 0);
        let carry = u16::from(augend) + u16::from(addend) > 0xff;
        let half_carry = (augend & 0x0f) + (addend & 0x0f) > 0x0f;
        let high = if carry {
            sum & 0xf0
        } else {
            sum.wrapping_add(0xa0) & 0xf0
        };
        let low = if half_carry {
            sum & 0x0f
        } else {
            sum.wrapping_add(0x0a) & 0x0f
        };
        high | low
    }
}
