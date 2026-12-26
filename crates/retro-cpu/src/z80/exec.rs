//! The Z80's instructions, by opcode and prefix.

use super::{
    A, ATTN_HALT, ATTN_PREFIX, B, Bus, CF, Cpu, F, HF, NF, PF, SF, YXF, ZF,
    alu::{SZ53, SZ53P},
    block::block_step,
};

impl Cpu {
    /// Runs the instruction of opcode `op`, fetched: returns its clock cycles, the fetch's
    /// among them.
    #[inline]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(super) fn execute<B: Bus>(&mut self, bus: &mut B, op: u8) -> u32 {
        match op {
            // NOP
            0x00 => 4,
            // LD rr,nn
            0x01 | 0x11 | 0x21 | 0x31 => {
                let value = self.arg16(bus);
                self.set_pair(op >> 4, value);
                10
            }
            // LD (BC),A; LD (DE),A
            0x02 | 0x12 => {
                let address = self.pair(op >> 4);
                let a = self.regs[A];
                bus.write(address, a);
                self.wz = u16::from_be_bytes([a, (address as u8).wrapping_add(1)]);
                7
            }
            // INC rr
            0x03 | 0x13 | 0x23 | 0x33 => {
                self.set_pair(op >> 4, self.pair(op >> 4).wrapping_add(1));
                6
            }
            // DEC rr
            0x0b | 0x1b | 0x2b | 0x3b => {
                self.set_pair(op >> 4, self.pair(op >> 4).wrapping_sub(1));
                6
            }
            // INC r
            0x04 | 0x0c | 0x14 | 0x1c | 0x24 | 0x2c | 0x3c => {
                let r = usize::from((op >> 3) & 7);
                self.regs[r] = self.inc8(self.regs[r]);
                4
            }
            // DEC r
            0x05 | 0x0d | 0x15 | 0x1d | 0x25 | 0x2d | 0x3d => {
                let r = usize::from((op >> 3) & 7);
                self.regs[r] = self.dec8(self.regs[r]);
                4
            }
            // INC (HL)
            0x34 => {
                let hl = self.hl();
                let value = bus.read(hl);
                let value = self.inc8(value);
                bus.write(hl, value);
                11
            }
            // DEC (HL)
            0x35 => {
                let hl = self.hl();
                let value = bus.read(hl);
                let value = self.dec8(value);
                bus.write(hl, value);
                11
            }
            // LD r,n
            0x06 | 0x0e | 0x16 | 0x1e | 0x26 | 0x2e | 0x3e => {
                self.regs[usize::from((op >> 3) & 7)] = self.arg(bus);
                7
            }
            // LD (HL),n
            0x36 => {
                let value = self.arg(bus);
                bus.write(self.hl(), value);
                10
            }
            // RLCA
            0x07 => {
                let a = self.regs[A];
                self.rotate_a(a.rotate_left(1), a >> 7);
                4
            }
            // RRCA
            0x0f => {
                let a = self.regs[A];
                self.rotate_a(a.rotate_right(1), a & 1);
                4
            }
            // RLA
            0x17 => {
                let a = self.regs[A];
                self.rotate_a((a << 1) | (self.regs[F] & CF), a >> 7);
                4
            }
            // RRA
            0x1f => {
                let a = self.regs[A];
                self.rotate_a((a >> 1) | (self.regs[F] << 7), a & 1);
                4
            }
            // EX AF,AF'
            0x08 => {
                let af = self.af();
                self.set_af(self.af_alt);
                self.af_alt = af;
                4
            }
            // ADD HL,rr
            0x09 | 0x19 | 0x29 | 0x39 => {
                let value = self.add16(self.hl(), self.pair(op >> 4));
                self.set_hl(value);
                11
            }
            // LD A,(BC); LD A,(DE)
            0x0a | 0x1a => {
                let address = self.pair(op >> 4);
                self.regs[A] = bus.read(address);
                self.wz = address.wrapping_add(1);
                7
            }
            // DJNZ e
            0x10 => {
                let offset = self.arg(bus);
                self.regs[B] = self.regs[B].wrapping_sub(1);
                if self.regs[B] != 0 {
                    self.jump_relative(offset);
                    13
                } else {
                    8
                }
            }
            // JR e
            0x18 => {
                let offset = self.arg(bus);
                self.jump_relative(offset);
                12
            }
            // JR NZ/Z/NC/C,e
            0x20 | 0x28 | 0x30 | 0x38 => {
                let offset = self.arg(bus);
                if self.condition((op >> 3) & 3) {
                    self.jump_relative(offset);
                    12
                } else {
                    7
                }
            }
            // LD (nn),HL
            0x22 => {
                let address = self.arg16(bus);
                self.write16(bus, address, self.hl());
                self.wz = address.wrapping_add(1);
                16
            }
            // LD HL,(nn)
            0x2a => {
                let address = self.arg16(bus);
                let value = self.read16(bus, address);
                self.set_hl(value);
                self.wz = address.wrapping_add(1);
                16
            }
            // LD (nn),A
            0x32 => {
                let address = self.arg16(bus);
                let a = self.regs[A];
                bus.write(address, a);
                self.wz = u16::from_be_bytes([a, (address as u8).wrapping_add(1)]);
                13
            }
            // LD A,(nn)
            0x3a => {
                let address = self.arg16(bus);
                self.regs[A] = bus.read(address);
                self.wz = address.wrapping_add(1);
                13
            }
            // DAA
            0x27 => {
                self.daa();
                4
            }
            // CPL: Q is left alone, as in MAME.
            0x2f => {
                let a = !self.regs[A];
                self.regs[A] = a;
                self.regs[F] = (self.regs[F] & (SF | ZF | PF | CF)) | (a & YXF) | HF | NF;
                4
            }
            // SCF
            0x37 => {
                self.set_carry(true, false);
                4
            }
            // CCF
            0x3f => {
                let carry = self.regs[F] & CF != 0;
                self.set_carry(!carry, carry);
                4
            }
            // HALT: the PC stays on the next instruction.
            0x76 => {
                self.halted = true;
                self.attention |= ATTN_HALT;
                4
            }
            // LD r,r'; LD r,(HL); LD (HL),r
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
                    4
                }
            }
            // ADD, ADC, SUB, SBC, AND, XOR, OR, CP with r or (HL)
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
            // RET cc
            0xc0 | 0xc8 | 0xd0 | 0xd8 | 0xe0 | 0xe8 | 0xf0 | 0xf8 => {
                if self.condition(op >> 3) {
                    self.pc = self.pop(bus);
                    self.wz = self.pc;
                    11
                } else {
                    5
                }
            }
            // POP BC, DE, HL
            0xc1 | 0xd1 | 0xe1 => {
                let value = self.pop(bus);
                self.set_pair(op >> 4, value);
                10
            }
            // POP AF
            0xf1 => {
                let value = self.pop(bus);
                self.set_af(value);
                10
            }
            // JP cc,nn
            0xc2 | 0xca | 0xd2 | 0xda | 0xe2 | 0xea | 0xf2 | 0xfa => {
                let address = self.arg16(bus);
                self.wz = address;
                if self.condition(op >> 3) {
                    self.pc = address;
                }
                10
            }
            // JP nn
            0xc3 => {
                self.pc = self.arg16(bus);
                self.wz = self.pc;
                10
            }
            // CALL cc,nn
            0xc4 | 0xcc | 0xd4 | 0xdc | 0xe4 | 0xec | 0xf4 | 0xfc => {
                let address = self.arg16(bus);
                self.wz = address;
                if self.condition(op >> 3) {
                    self.push(bus, self.pc);
                    self.pc = address;
                    17
                } else {
                    10
                }
            }
            // PUSH BC, DE, HL
            0xc5 | 0xd5 | 0xe5 => {
                self.push(bus, self.pair(op >> 4));
                11
            }
            // PUSH AF
            0xf5 => {
                self.push(bus, self.af());
                11
            }
            // ADD, ADC, SUB, SBC, AND, XOR, OR, CP with n
            0xc6 | 0xce | 0xd6 | 0xde | 0xe6 | 0xee | 0xf6 | 0xfe => {
                let value = self.arg(bus);
                self.alu(op >> 3, value);
                7
            }
            // RST p
            0xc7 | 0xcf | 0xd7 | 0xdf | 0xe7 | 0xef | 0xf7 | 0xff => {
                self.push(bus, self.pc);
                self.pc = u16::from(op & 0x38);
                self.wz = self.pc;
                11
            }
            // RET
            0xc9 => {
                self.pc = self.pop(bus);
                self.wz = self.pc;
                10
            }
            0xcb => self.prefix_cb(bus),
            // CALL nn
            0xcd => {
                let address = self.arg16(bus);
                self.wz = address;
                self.push(bus, self.pc);
                self.pc = address;
                17
            }
            // OUT (n),A
            0xd3 => {
                let n = self.arg(bus);
                let a = self.regs[A];
                bus.output(u16::from_be_bytes([a, n]), a);
                self.wz = u16::from_be_bytes([a, n.wrapping_add(1)]);
                11
            }
            // EXX
            0xd9 => {
                let (bc, de, hl) = (self.bc(), self.de(), self.hl());
                self.set_bc(self.bc_alt);
                self.set_de(self.de_alt);
                self.set_hl(self.hl_alt);
                (self.bc_alt, self.de_alt, self.hl_alt) = (bc, de, hl);
                4
            }
            // IN A,(n)
            0xdb => {
                let n = self.arg(bus);
                let port = u16::from_be_bytes([self.regs[A], n]);
                self.regs[A] = bus.input(port);
                self.wz = port.wrapping_add(1);
                11
            }
            0xdd => self.prefix_index(bus, false),
            // EX (SP),HL
            0xe3 => {
                let value = self.exchange_stack(bus, self.hl());
                self.set_hl(value);
                19
            }
            // JP (HL)
            0xe9 => {
                self.pc = self.hl();
                4
            }
            // EX DE,HL
            0xeb => {
                let de = self.de();
                self.set_de(self.hl());
                self.set_hl(de);
                4
            }
            0xed => self.prefix_ed(bus),
            // DI
            0xf3 => {
                self.iff1 = false;
                self.iff2 = false;
                4
            }
            // LD SP,HL
            0xf9 => {
                self.sp = self.hl();
                6
            }
            // EI
            0xfb => {
                self.ei();
                4
            }
            0xfd => self.prefix_index(bus, true),
        }
    }

    /// The CB group: shifts, rotations, BIT, RES and SET on r or (HL).
    fn prefix_cb<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let op = self.fetch_op(bus);
        let n = (op >> 3) & 7;
        let r = usize::from(op & 7);
        if r == 6 {
            let hl = self.hl();
            let value = bus.read(hl);
            let result = match op >> 6 {
                0 => self.shift(n, value),
                1 => {
                    self.bit(n, value, (self.wz >> 8) as u8);
                    return 12;
                }
                2 => value & !(1 << n),
                _ => value | (1 << n),
            };
            bus.write(hl, result);
            15
        } else {
            let value = self.regs[r];
            self.regs[r] = match op >> 6 {
                0 => self.shift(n, value),
                1 => {
                    self.bit(n, value, value);
                    value
                }
                2 => value & !(1 << n),
                _ => value | (1 << n),
            };
            8
        }
    }

    /// The DD (IX) or FD (IY) group: the instructions that use HL with IX or IY instead, H and
    /// L with the index register's halves, (HL) with (IX+d); the others run as they would
    /// without the prefix, 4 cycles later.
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn prefix_index<B: Bus>(&mut self, bus: &mut B, iy: bool) -> u32 {
        let op = self.fetch_op(bus);
        let mut xy = if iy { self.iy } else { self.ix };
        let clocks = match op {
            // ADD xy,rr
            0x09 | 0x19 | 0x29 | 0x39 => {
                let value = if op == 0x29 { xy } else { self.pair(op >> 4) };
                xy = self.add16(xy, value);
                15
            }
            // LD xy,nn
            0x21 => {
                xy = self.arg16(bus);
                14
            }
            // LD (nn),xy
            0x22 => {
                let address = self.arg16(bus);
                self.write16(bus, address, xy);
                self.wz = address.wrapping_add(1);
                20
            }
            // INC xy
            0x23 => {
                xy = xy.wrapping_add(1);
                10
            }
            // DEC xy
            0x2b => {
                xy = xy.wrapping_sub(1);
                10
            }
            // LD xy,(nn)
            0x2a => {
                let address = self.arg16(bus);
                xy = self.read16(bus, address);
                self.wz = address.wrapping_add(1);
                20
            }
            // INC xyh, xyl
            0x24 | 0x2c => {
                let value = self.index_reg(op >> 3, xy);
                let value = self.inc8(value);
                self.set_index_reg(op >> 3, &mut xy, value);
                8
            }
            // DEC xyh, xyl
            0x25 | 0x2d => {
                let value = self.index_reg(op >> 3, xy);
                let value = self.dec8(value);
                self.set_index_reg(op >> 3, &mut xy, value);
                8
            }
            // LD xyh,n; LD xyl,n
            0x26 | 0x2e => {
                let value = self.arg(bus);
                self.set_index_reg(op >> 3, &mut xy, value);
                11
            }
            // INC (xy+d)
            0x34 => {
                let address = self.displace(bus, xy);
                let value = bus.read(address);
                let value = self.inc8(value);
                bus.write(address, value);
                23
            }
            // DEC (xy+d)
            0x35 => {
                let address = self.displace(bus, xy);
                let value = bus.read(address);
                let value = self.dec8(value);
                bus.write(address, value);
                23
            }
            // LD (xy+d),n
            0x36 => {
                let address = self.displace(bus, xy);
                let value = self.arg(bus);
                bus.write(address, value);
                19
            }
            // HALT
            0x76 => return 4 + self.execute(bus, op),
            // LD r,r' with xyh and xyl; LD r,(xy+d); LD (xy+d),r (H and L themselves)
            0x40..=0x7f => {
                let destination = (op >> 3) & 7;
                let source = op & 7;
                if source == 6 {
                    let address = self.displace(bus, xy);
                    self.regs[usize::from(destination)] = bus.read(address);
                    19
                } else if destination == 6 {
                    let address = self.displace(bus, xy);
                    bus.write(address, self.regs[usize::from(source)]);
                    19
                } else {
                    let value = self.index_reg(source, xy);
                    self.set_index_reg(destination, &mut xy, value);
                    8
                }
            }
            // The ALU with xyh, xyl or (xy+d)
            0x80..=0xbf => {
                if op & 7 == 6 {
                    let address = self.displace(bus, xy);
                    let value = bus.read(address);
                    self.alu(op >> 3, value);
                    19
                } else {
                    let value = self.index_reg(op, xy);
                    self.alu(op >> 3, value);
                    8
                }
            }
            0xcb => return self.prefix_index_cb(bus, xy),
            // Another index prefix: this one was a NOP, the next step runs the other.
            0xdd | 0xfd => {
                self.prefix = op;
                self.attention |= ATTN_PREFIX;
                return 4;
            }
            // POP xy
            0xe1 => {
                xy = self.pop(bus);
                14
            }
            // EX (SP),xy
            0xe3 => {
                xy = self.exchange_stack(bus, xy);
                23
            }
            // PUSH xy
            0xe5 => {
                self.push(bus, xy);
                15
            }
            // JP (xy)
            0xe9 => {
                self.pc = xy;
                8
            }
            // LD SP,xy
            0xf9 => {
                self.sp = xy;
                10
            }
            // The prefix changes nothing (an ED instruction among them).
            _ => return 4 + self.execute(bus, op),
        };
        if iy {
            self.iy = xy;
        } else {
            self.ix = xy;
        }
        clocks
    }

    /// The address xy+d of an indexed instruction, d read at PC; WZ takes it.
    #[inline(always)]
    fn displace<B: Bus>(&mut self, bus: &mut B, xy: u16) -> u16 {
        let offset = self.arg(bus);
        let address = xy.wrapping_add(offset as i8 as u16);
        self.wz = address;
        address
    }

    /// DDCB and FDCB: the displacement, then the opcode (an ordinary read), on (xy+d); the
    /// shifts, RES and SET also copy their result to the register of the opcode's field (but
    /// for 6). Returns the cycles of the whole instruction, both prefixes' among them.
    fn prefix_index_cb<B: Bus>(&mut self, bus: &mut B, xy: u16) -> u32 {
        let address = self.displace(bus, xy);
        let op = self.arg(bus);
        let value = bus.read(address);
        let n = (op >> 3) & 7;
        let result = match op >> 6 {
            0 => self.shift(n, value),
            1 => {
                self.bit(n, value, (address >> 8) as u8);
                return 20;
            }
            2 => value & !(1 << n),
            _ => value | (1 << n),
        };
        bus.write(address, result);
        let r = usize::from(op & 7);
        if r != 6 {
            self.regs[r] = result;
        }
        23
    }

    /// The ED group.
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn prefix_ed<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let op = self.fetch_op(bus);
        match op {
            // IN r,(C); IN (C) (0x70) sets the flags only
            0x40 | 0x48 | 0x50 | 0x58 | 0x60 | 0x68 | 0x70 | 0x78 => {
                let bc = self.bc();
                let value = bus.input(bc);
                self.set_flags((self.regs[F] & CF) | SZ53P[usize::from(value)]);
                let r = usize::from((op >> 3) & 7);
                if r != F {
                    self.regs[r] = value;
                }
                self.wz = bc.wrapping_add(1);
                12
            }
            // OUT (C),r; OUT (C),0 (0x71)
            0x41 | 0x49 | 0x51 | 0x59 | 0x61 | 0x69 | 0x71 | 0x79 => {
                let r = usize::from((op >> 3) & 7);
                let value = if r == F { 0 } else { self.regs[r] };
                let bc = self.bc();
                bus.output(bc, value);
                self.wz = bc.wrapping_add(1);
                12
            }
            // SBC HL,rr
            0x42 | 0x52 | 0x62 | 0x72 => {
                self.adc_sbc16(self.pair(op >> 4), true);
                15
            }
            // ADC HL,rr
            0x4a | 0x5a | 0x6a | 0x7a => {
                self.adc_sbc16(self.pair(op >> 4), false);
                15
            }
            // LD (nn),rr
            0x43 | 0x53 | 0x63 | 0x73 => {
                let address = self.arg16(bus);
                self.write16(bus, address, self.pair(op >> 4));
                self.wz = address.wrapping_add(1);
                20
            }
            // LD rr,(nn)
            0x4b | 0x5b | 0x6b | 0x7b => {
                let address = self.arg16(bus);
                let value = self.read16(bus, address);
                self.set_pair(op >> 4, value);
                self.wz = address.wrapping_add(1);
                20
            }
            // NEG
            0x44 | 0x4c | 0x54 | 0x5c | 0x64 | 0x6c | 0x74 | 0x7c => {
                let value = self.regs[A];
                self.regs[A] = 0;
                self.regs[A] = self.sub8(value, 0);
                8
            }
            // RETN
            0x45 | 0x55 | 0x65 | 0x75 => {
                self.pc = self.pop(bus);
                self.wz = self.pc;
                self.iff1 = self.iff2;
                14
            }
            // RETI
            0x4d | 0x5d | 0x6d | 0x7d => {
                self.pc = self.pop(bus);
                self.wz = self.pc;
                self.iff1 = self.iff2;
                bus.reti();
                14
            }
            // IM 0, IM 1, IM 2
            0x46 | 0x4e | 0x66 | 0x6e => {
                self.im = 0;
                8
            }
            0x56 | 0x76 => {
                self.im = 1;
                8
            }
            0x5e | 0x7e => {
                self.im = 2;
                8
            }
            // LD I,A
            0x47 => {
                self.i = self.regs[A];
                9
            }
            // LD R,A
            0x4f => {
                self.set_r(self.regs[A]);
                9
            }
            // LD A,I; LD A,R: P/V from IFF2
            0x57 | 0x5f => {
                let a = if op == 0x57 { self.i } else { self.r() };
                self.regs[A] = a;
                let mut flags = (self.regs[F] & CF) | SZ53[usize::from(a)];
                if self.iff2 {
                    flags |= PF;
                }
                self.set_flags(flags);
                9
            }
            // RRD; RLD
            0x67 | 0x6f => {
                let hl = self.hl();
                let value = bus.read(hl);
                self.wz = hl.wrapping_add(1);
                let a = self.regs[A];
                let (memory, low) = if op == 0x67 {
                    ((value >> 4) | (a << 4), value & 0x0f)
                } else {
                    ((value << 4) | (a & 0x0f), value >> 4)
                };
                bus.write(hl, memory);
                self.regs[A] = (a & 0xf0) | low;
                self.set_flags((self.regs[F] & CF) | SZ53P[usize::from(self.regs[A])]);
                18
            }
            // LDI, LDD
            0xa0 | 0xa8 => {
                self.block_load(bus, block_step(op));
                16
            }
            // CPI, CPD
            0xa1 | 0xa9 => {
                self.block_compare(bus, block_step(op));
                16
            }
            // INI, IND
            0xa2 | 0xaa => {
                self.block_in(bus, block_step(op));
                16
            }
            // OUTI, OUTD
            0xa3 | 0xab => {
                self.block_out(bus, block_step(op));
                16
            }
            // LDIR, LDDR
            0xb0 | 0xb8 => {
                self.block_load(bus, block_step(op));
                if self.bc() != 0 {
                    self.block_repeat()
                } else {
                    16
                }
            }
            // CPIR, CPDR
            0xb1 | 0xb9 => {
                let found = self.block_compare(bus, block_step(op));
                if self.bc() != 0 && !found {
                    self.block_repeat()
                } else {
                    16
                }
            }
            // INIR, INDR
            0xb2 | 0xba => {
                let value = self.block_in(bus, block_step(op));
                if self.regs[B] != 0 {
                    self.block_io_repeat(value)
                } else {
                    16
                }
            }
            // OTIR, OTDR
            0xb3 | 0xbb => {
                let value = self.block_out(bus, block_step(op));
                if self.regs[B] != 0 {
                    self.block_io_repeat(value)
                } else {
                    16
                }
            }
            // The others: 8-state NOPs.
            _ => 8,
        }
    }
}
