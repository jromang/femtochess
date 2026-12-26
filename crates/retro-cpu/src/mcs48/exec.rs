//! The MCS-48's instructions.

use super::{
    AUX_CARRY, BANK, Bus, CARRY, COUNTER, Cpu, EXPANDER_AND, EXPANDER_OR, EXPANDER_READ,
    EXPANDER_WRITE, F0, PRESCALER_MASK, PSW_UNUSED, Port, TIMER, TIMER_SHIFT,
};

/// Machine cycles of each opcode (MAME's), the undefined ones taking one.
#[rustfmt::skip]
pub(super) const CYCLES: [u8; 256] = [
    // 0  1  2  3  4  5  6  7  8  9  A  B  C  D  E  F
    1, 1, 2, 2, 2, 1, 1, 1, 2, 2, 2, 1, 2, 2, 2, 2, // 0
    1, 1, 2, 2, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 1
    1, 1, 1, 2, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 2
    1, 1, 2, 1, 2, 1, 2, 1, 1, 2, 2, 1, 2, 2, 2, 2, // 3
    1, 1, 1, 2, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 4
    1, 1, 2, 2, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 5
    1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 6
    1, 1, 2, 1, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 7
    2, 2, 1, 2, 2, 1, 2, 1, 2, 2, 2, 1, 2, 2, 2, 2, // 8
    2, 2, 2, 2, 2, 1, 2, 1, 2, 2, 2, 1, 2, 2, 2, 2, // 9
    1, 1, 1, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // A
    2, 2, 2, 2, 2, 1, 2, 1, 2, 2, 2, 2, 2, 2, 2, 2, // B
    1, 1, 1, 1, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // C
    1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // D
    1, 1, 1, 2, 2, 1, 2, 1, 2, 2, 2, 2, 2, 2, 2, 2, // E
    1, 1, 2, 1, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // F
];

/// The address after `pc`, in the same 2 KB bank.
#[inline(always)]
pub(super) fn next(pc: u16) -> u16 {
    ((pc + 1) & 0x7ff) | (pc & 0x800)
}

impl Cpu {
    /// The byte at the PC, which counts within its 2 KB bank.
    #[inline(always)]
    pub(super) fn fetch<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let address = self.pc;
        self.pc = next(address);
        bus.program_read(address)
    }

    pub(super) fn update_bank(&mut self) {
        self.bank = if self.psw & BANK != 0 { 24 } else { 0 };
    }

    #[inline(always)]
    fn reg(&self, n: u8) -> u8 {
        self.ram[usize::from(self.bank | (n & 7))]
    }

    #[inline(always)]
    fn set_reg(&mut self, n: u8, value: u8) {
        self.ram[usize::from(self.bank | (n & 7))] = value;
    }

    /// The internal RAM address in R0 or R1 (`n`'s low bit).
    #[inline(always)]
    fn indirect(&self, n: u8) -> usize {
        usize::from(self.reg(n & 1) & self.ram_mask)
    }

    fn add(&mut self, value: u8, carry_in: u8) {
        let sum = u16::from(self.a) + u16::from(value) + u16::from(carry_in);
        let low = (self.a & 0x0f) + (value & 0x0f) + carry_in;
        self.psw &= !(CARRY | AUX_CARRY);
        if low > 0x0f {
            self.psw |= AUX_CARRY;
        }
        if sum > 0xff {
            self.psw |= CARRY;
        }
        self.a = sum as u8;
    }

    fn carry(&self) -> u8 {
        self.psw >> 7
    }

    /// Jumps within the current memory bank, or bank 0 during an interrupt.
    fn jump(&mut self, address: u16) {
        let a11 = if self.irq_in_progress { 0 } else { self.a11 };
        self.pc = address | a11;
    }

    pub(super) fn call(&mut self, address: u16) {
        let sp = self.psw & 7;
        self.ram[usize::from(8 + 2 * sp)] = self.pc as u8;
        self.ram[usize::from(9 + 2 * sp)] = ((self.pc >> 8) as u8 & 0x0f) | (self.psw & 0xf0);
        self.psw = (self.psw & 0xf0) | ((sp + 1) & 7);
        self.jump(address);
    }

    /// Pops the PC (12 bits, 11 during an interrupt) and the stack entry's PSW nibble.
    fn pop(&mut self) -> u8 {
        let sp = self.psw.wrapping_sub(1) & 7;
        let low = self.ram[usize::from(8 + 2 * sp)];
        let high = self.ram[usize::from(9 + 2 * sp)];
        let mask = if self.irq_in_progress { 0x7ff } else { 0xfff };
        self.pc = ((u16::from(high) << 8) | u16::from(low)) & mask;
        self.psw = (self.psw & 0xf0) | sp;
        high & 0xf0
    }

    /// A conditional jump: its operand replaces the low byte of the PC, in the page of the
    /// operand.
    ///
    /// Not inlined on x86-64: there, with the instructions inlined into a caller's loop, LLVM's
    /// byte/word instruction fix-up pass (`x86-fixup-bw-insts`, LLVM 23 in Rust 1.99) turns the
    /// byte load merged into the page's register into a zero-extending one, and the page is lost
    /// (`conditional_jumps_stay_in_the_page_of_their_operand` catches it). RISC-V is not affected.
    #[cfg_attr(not(target_arch = "x86_64"), inline(always))]
    #[cfg_attr(target_arch = "x86_64", inline(never))]
    pub(super) fn jump_if<B: Bus>(&mut self, bus: &mut B, condition: bool) {
        let address = self.pc;
        let offset = self.fetch(bus);
        if condition {
            self.pc = (address & 0xf00) | u16::from(offset);
        }
    }

    fn decimal_adjust(&mut self) {
        if self.a & 0x0f > 9 || self.psw & AUX_CARRY != 0 {
            if self.a > 0xf9 {
                self.psw |= CARRY;
            }
            self.a = self.a.wrapping_add(0x06);
        }
        if self.a & 0xf0 > 0x90 || self.psw & CARRY != 0 {
            self.a = self.a.wrapping_add(0x60);
            self.psw |= CARRY;
        }
    }

    /// The instruction after its machine cycles ([`CYCLES`]). The opcodes are matched by exact
    /// values, not ranges: values compile to one jump table, ranges to chains of comparisons.
    #[inline(always)]
    #[expect(clippy::manual_range_patterns, reason = "each opcode by its name")]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(super) fn execute<B: Bus>(&mut self, bus: &mut B, op: u8) {
        match op {
            // NOP
            0x00 => {}
            // OUTL BUS,A
            0x02 => {
                bus.port_write(Port::Bus, self.a);
            }
            // ADD A,#n
            0x03 => {
                let n = self.fetch(bus);
                self.add(n, 0);
            }
            // JMP: the opcode's top three bits are the address's bits 8–10.
            0x04 | 0x24 | 0x44 | 0x64 | 0x84 | 0xa4 | 0xc4 | 0xe4 => {
                let low = self.fetch(bus);
                self.jump((u16::from(op >> 5) << 8) | u16::from(low));
            }
            // EN I
            0x05 => {
                self.external_irq_enabled = true;
            }
            // DEC A
            0x07 => {
                self.a = self.a.wrapping_sub(1);
            }
            // INS A,BUS
            0x08 => {
                self.a = bus.port_read(Port::Bus);
            }
            // IN A,P1
            0x09 => {
                self.a = bus.port_read(Port::P1) & self.p1;
            }
            // IN A,P2
            0x0a => {
                self.a = bus.port_read(Port::P2) & self.p2;
            }
            // MOVD A,P4–P7
            0x0c | 0x0d | 0x0e | 0x0f => {
                self.expander(bus, EXPANDER_READ, op);
            }
            // INC @R0, @R1
            0x10 | 0x11 => {
                let address = self.indirect(op);
                self.ram[address] = self.ram[address].wrapping_add(1);
            }
            // JB0–JB7: the opcode's top three bits are the bit.
            0x12 | 0x32 | 0x52 | 0x72 | 0x92 | 0xb2 | 0xd2 | 0xf2 => {
                let set = self.a & (1 << (op >> 5)) != 0;
                self.jump_if(bus, set);
            }
            // ADDC A,#n
            0x13 => {
                let n = self.fetch(bus);
                self.add(n, self.carry());
            }
            // CALL
            0x14 | 0x34 | 0x54 | 0x74 | 0x94 | 0xb4 | 0xd4 | 0xf4 => {
                let low = self.fetch(bus);
                self.call((u16::from(op >> 5) << 8) | u16::from(low));
            }
            // DIS I
            0x15 => {
                self.external_irq_enabled = false;
            }
            // JTF
            0x16 => {
                let flag = self.timer_flag;
                self.jump_if(bus, flag);
                self.timer_flag = false;
            }
            // INC A
            0x17 => {
                self.a = self.a.wrapping_add(1);
            }
            // INC Rr
            0x18 | 0x19 | 0x1a | 0x1b | 0x1c | 0x1d | 0x1e | 0x1f => {
                self.set_reg(op, self.reg(op).wrapping_add(1));
            }
            // XCH A,@R0, @R1
            0x20 | 0x21 => {
                let address = self.indirect(op);
                std::mem::swap(&mut self.a, &mut self.ram[address]);
            }
            // MOV A,#n
            0x23 => {
                self.a = self.fetch(bus);
            }
            // EN TCNTI
            0x25 => {
                self.timer_irq_enabled = true;
            }
            // JNT0
            0x26 => {
                let low = !bus.test(0);
                self.jump_if(bus, low);
            }
            // CLR A
            0x27 => {
                self.a = 0;
            }
            // XCH A,Rr
            0x28 | 0x29 | 0x2a | 0x2b | 0x2c | 0x2d | 0x2e | 0x2f => {
                let r = self.reg(op);
                self.set_reg(op, self.a);
                self.a = r;
            }
            // XCHD A,@R0, @R1
            0x30 | 0x31 => {
                let address = self.indirect(op);
                let old = self.ram[address];
                self.ram[address] = (old & 0xf0) | (self.a & 0x0f);
                self.a = (self.a & 0xf0) | (old & 0x0f);
            }
            // DIS TCNTI: a pending timer interrupt is dropped too.
            0x35 => {
                self.timer_irq_enabled = false;
                self.timer_overflow = false;
            }
            // JT0
            0x36 => {
                let high = bus.test(0);
                self.jump_if(bus, high);
            }
            // CPL A
            0x37 => {
                self.a = !self.a;
            }
            // OUTL P1,A
            0x39 => {
                self.p1 = self.a;
                bus.port_write(Port::P1, self.p1);
            }
            // OUTL P2,A
            0x3a => {
                self.p2 = self.a;
                bus.port_write(Port::P2, self.p2);
            }
            // MOVD P4–P7,A
            0x3c | 0x3d | 0x3e | 0x3f => {
                self.expander(bus, EXPANDER_WRITE, op);
            }
            // ORL A,@R0, @R1
            0x40 | 0x41 => {
                self.a |= self.ram[self.indirect(op)];
            }
            // MOV A,T
            0x42 => {
                self.a = (self.timer >> TIMER_SHIFT) as u8;
            }
            // ORL A,#n
            0x43 => {
                self.a |= self.fetch(bus);
            }
            // STRT CNT: T1's level is the counter's starting point.
            0x45 => {
                if self.timecount & COUNTER == 0 {
                    self.t1_history = u8::from(bus.test(1));
                }
                self.timecount = COUNTER;
            }
            // JNT1
            0x46 => {
                let low = !bus.test(1);
                self.jump_if(bus, low);
            }
            // SWAP A
            0x47 => {
                self.a = self.a.rotate_left(4);
            }
            // ORL A,Rr
            0x48 | 0x49 | 0x4a | 0x4b | 0x4c | 0x4d | 0x4e | 0x4f => {
                self.a |= self.reg(op);
            }
            // ANL A,@R0, @R1
            0x50 | 0x51 => {
                self.a &= self.ram[self.indirect(op)];
            }
            // ANL A,#n
            0x53 => {
                self.a &= self.fetch(bus);
            }
            // STRT T: the prescaler starts from 0.
            0x55 => {
                self.timecount = TIMER;
                self.timer &= !PRESCALER_MASK;
            }
            // JT1
            0x56 => {
                let high = bus.test(1);
                self.jump_if(bus, high);
            }
            // DA A
            0x57 => {
                self.decimal_adjust();
            }
            // ANL A,Rr
            0x58 | 0x59 | 0x5a | 0x5b | 0x5c | 0x5d | 0x5e | 0x5f => {
                self.a &= self.reg(op);
            }
            // ADD A,@R0, @R1
            0x60 | 0x61 => {
                self.add(self.ram[self.indirect(op)], 0);
            }
            // MOV T,A
            0x62 => {
                self.timer = (u16::from(self.a) << TIMER_SHIFT) | (self.timer & PRESCALER_MASK);
            }
            // STOP TCNT
            0x65 => {
                self.timecount = 0;
            }
            // RRC A
            0x67 => {
                let carry = self.a << 7;
                self.a = (self.a >> 1) | (self.psw & CARRY);
                self.psw = (self.psw & !CARRY) | carry;
            }
            // ADD A,Rr
            0x68 | 0x69 | 0x6a | 0x6b | 0x6c | 0x6d | 0x6e | 0x6f => {
                self.add(self.reg(op), 0);
            }
            // ADDC A,@R0, @R1
            0x70 | 0x71 => {
                self.add(self.ram[self.indirect(op)], self.carry());
            }
            // ENT0 CLK: the clock on T0 is not modelled.
            0x75 => {}
            // JF1
            0x76 => {
                let f1 = self.f1;
                self.jump_if(bus, f1);
            }
            // RR A
            0x77 => {
                self.a = self.a.rotate_right(1);
            }
            // ADDC A,Rr
            0x78 | 0x79 | 0x7a | 0x7b | 0x7c | 0x7d | 0x7e | 0x7f => {
                self.add(self.reg(op), self.carry());
            }
            // MOVX A,@R0, @R1
            0x80 | 0x81 => {
                self.a = bus.data_read(self.reg(op & 1));
            }
            // RET: the PSW stays.
            0x83 => {
                self.pop();
            }
            // CLR F0
            0x85 => {
                self.psw &= !F0;
            }
            // JNI: jumps while INT is asserted.
            0x86 => {
                self.irq_polled = !self.irq_line;
                let line = self.irq_line;
                self.jump_if(bus, line);
            }
            // ORL BUS,#n
            0x88 => {
                let pins = bus.port_read(Port::Bus);
                let n = self.fetch(bus);
                bus.port_write(Port::Bus, pins | n);
            }
            // ORL P1,#n
            0x89 => {
                self.p1 |= self.fetch(bus);
                bus.port_write(Port::P1, self.p1);
            }
            // ORL P2,#n
            0x8a => {
                self.p2 |= self.fetch(bus);
                bus.port_write(Port::P2, self.p2);
            }
            // ORLD P4–P7,A
            0x8c | 0x8d | 0x8e | 0x8f => {
                self.expander(bus, EXPANDER_OR, op);
            }
            // MOVX @R0, @R1,A
            0x90 | 0x91 => {
                bus.data_write(self.reg(op & 1), self.a);
            }
            // RETR: the interrupt ends, the PSW's upper nibble comes back.
            0x93 => {
                self.irq_in_progress = false;
                let flags = self.pop();
                self.psw = flags | (self.psw & 7);
                self.update_bank();
            }
            // CPL F0
            0x95 => {
                self.psw ^= F0;
            }
            // JNZ
            0x96 => {
                let nonzero = self.a != 0;
                self.jump_if(bus, nonzero);
            }
            // CLR C
            0x97 => {
                self.psw &= !CARRY;
            }
            // ANL BUS,#n
            0x98 => {
                let pins = bus.port_read(Port::Bus);
                let n = self.fetch(bus);
                bus.port_write(Port::Bus, pins & n);
            }
            // ANL P1,#n
            0x99 => {
                self.p1 &= self.fetch(bus);
                bus.port_write(Port::P1, self.p1);
            }
            // ANL P2,#n
            0x9a => {
                self.p2 &= self.fetch(bus);
                bus.port_write(Port::P2, self.p2);
            }
            // ANLD P4–P7,A
            0x9c | 0x9d | 0x9e | 0x9f => {
                self.expander(bus, EXPANDER_AND, op);
            }
            // MOV @R0, @R1,A
            0xa0 | 0xa1 => {
                let address = self.indirect(op);
                self.ram[address] = self.a;
            }
            // MOVP A,@A: in the page of the byte after the opcode.
            0xa3 => {
                self.a = bus.program_read((self.pc & 0xf00) | u16::from(self.a));
            }
            // CLR F1
            0xa5 => {
                self.f1 = false;
            }
            // CPL C
            0xa7 => {
                self.psw ^= CARRY;
            }
            // MOV Rr,A
            0xa8 | 0xa9 | 0xaa | 0xab | 0xac | 0xad | 0xae | 0xaf => {
                self.set_reg(op, self.a);
            }
            // MOV @R0, @R1,#n
            0xb0 | 0xb1 => {
                let n = self.fetch(bus);
                let address = self.indirect(op);
                self.ram[address] = n;
            }
            // JMPP @A: to the byte read in the page of the byte after the opcode.
            0xb3 => {
                let page = self.pc & 0xf00;
                self.pc = page | u16::from(bus.program_read(page | u16::from(self.a)));
            }
            // CPL F1
            0xb5 => {
                self.f1 = !self.f1;
            }
            // JF0
            0xb6 => {
                let f0 = self.psw & F0 != 0;
                self.jump_if(bus, f0);
            }
            // MOV Rr,#n
            0xb8 | 0xb9 | 0xba | 0xbb | 0xbc | 0xbd | 0xbe | 0xbf => {
                let n = self.fetch(bus);
                self.set_reg(op, n);
            }
            // SEL RB0
            0xc5 => {
                self.psw &= !BANK;
                self.update_bank();
            }
            // JZ
            0xc6 => {
                let zero = self.a == 0;
                self.jump_if(bus, zero);
            }
            // MOV A,PSW
            0xc7 => {
                self.a = self.psw | PSW_UNUSED;
            }
            // DEC Rr
            0xc8 | 0xc9 | 0xca | 0xcb | 0xcc | 0xcd | 0xce | 0xcf => {
                self.set_reg(op, self.reg(op).wrapping_sub(1));
            }
            // XRL A,@R0, @R1
            0xd0 | 0xd1 => {
                self.a ^= self.ram[self.indirect(op)];
            }
            // XRL A,#n
            0xd3 => {
                self.a ^= self.fetch(bus);
            }
            // SEL RB1
            0xd5 => {
                self.psw |= BANK;
                self.update_bank();
            }
            // MOV PSW,A
            0xd7 => {
                self.psw = self.a & !PSW_UNUSED;
                self.update_bank();
            }
            // XRL A,Rr
            0xd8 | 0xd9 | 0xda | 0xdb | 0xdc | 0xdd | 0xde | 0xdf => {
                self.a ^= self.reg(op);
            }
            // MOVP3 A,@A: page 3, whatever the bank.
            0xe3 => {
                self.a = bus.program_read(0x300 | u16::from(self.a));
            }
            // SEL MB0
            0xe5 => {
                self.a11 = 0;
            }
            // JNC
            0xe6 => {
                let clear = self.psw & CARRY == 0;
                self.jump_if(bus, clear);
            }
            // RL A
            0xe7 => {
                self.a = self.a.rotate_left(1);
            }
            // DJNZ Rr
            0xe8 | 0xe9 | 0xea | 0xeb | 0xec | 0xed | 0xee | 0xef => {
                let r = self.reg(op).wrapping_sub(1);
                self.set_reg(op, r);
                self.jump_if(bus, r != 0);
            }
            // MOV A,@R0, @R1
            0xf0 | 0xf1 => {
                self.a = self.ram[self.indirect(op)];
            }
            // SEL MB1
            0xf5 => {
                self.a11 = 0x800;
            }
            // JC
            0xf6 => {
                let set = self.psw & CARRY != 0;
                self.jump_if(bus, set);
            }
            // RLC A
            0xf7 => {
                let carry = self.a & 0x80;
                self.a = (self.a << 1) | self.carry();
                self.psw = (self.psw & !CARRY) | carry;
            }
            // MOV A,Rr
            0xf8 | 0xf9 | 0xfa | 0xfb | 0xfc | 0xfd | 0xfe | 0xff => {
                self.a = self.reg(op);
            }
            // Not instructions: a machine cycle, nothing done.
            0x01 | 0x06 | 0x0b | 0x22 | 0x33 | 0x38 | 0x3b | 0x63 | 0x66 | 0x73 | 0x82 | 0x87
            | 0x8b | 0x9b | 0xa2 | 0xa6 | 0xb7 | 0xc0 | 0xc1 | 0xc2 | 0xc3 | 0xd6 | 0xe0 | 0xe1
            | 0xe2 | 0xf3 => {}
        }
    }
}
