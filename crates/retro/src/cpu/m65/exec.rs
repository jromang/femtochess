//! The instructions, by opcode.

use super::{ABS, ABX, ABY, Bus, Cpu, IMM, IZX, IZY, ZP, ZPI, ZPX, ZPY, model::Model};

impl<M: Model> Cpu<M> {
    /// Runs the instruction at PC; returns its cycles. The opcodes are matched by exact values:
    /// one jump table.
    #[inline(always)]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(super) fn execute<B: Bus>(
        &mut self,
        bus: &mut B,
        scan: impl FnOnce(&mut Self, &mut B) -> Option<u32>,
    ) -> u32 {
        let op = bus.fetch(self.pc & M::ADDRESS_MASK);
        self.pc = self.pc.wrapping_add(1);
        let cmos = M::CMOS;
        let bits = M::BIT_INSTRUCTIONS;
        match op {
            0x00 => self.brk(bus),
            0x01 => self.load::<IZX, B>(bus, Self::ora),
            0x02 => {
                if cmos {
                    self.nop_immediate(bus)
                } else {
                    self.kil(bus)
                }
            }
            0x03 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZX, B>(bus, |cpu, m| {
                        let r = cpu.asl(m);
                        cpu.ora(r);
                        r
                    })
                }
            }
            0x04 => {
                if cmos {
                    self.modify::<ZP, B>(bus, Self::tsb)
                } else {
                    self.nop_zp(bus)
                }
            }
            0x05 => self.load::<ZP, B>(bus, Self::ora),
            0x06 => self.modify::<ZP, B>(bus, Self::asl),
            0x07 => {
                if bits {
                    self.modify_bit(bus, |m| m & !0x01)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZP, B>(bus, Self::slo)
                }
            }
            0x08 => self.php(bus),
            0x09 => self.load::<IMM, B>(bus, Self::ora),
            0x0a => self.implied(bus, |cpu| cpu.a = cpu.asl(cpu.a)),
            0x0b => {
                if cmos {
                    1
                } else {
                    self.load::<IMM, B>(bus, Self::anc)
                }
            }
            0x0c => {
                if cmos {
                    self.modify::<ABS, B>(bus, Self::tsb)
                } else {
                    let address = self.abs(bus);
                    Self::dummy(bus, address);
                    4
                }
            }
            0x0d => self.load::<ABS, B>(bus, Self::ora),
            0x0e => self.modify::<ABS, B>(bus, Self::asl),
            0x0f => {
                if bits {
                    self.branch_on_bit(bus, 0, false)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABS, B>(bus, Self::slo)
                }
            }
            0x10 => self.branch(bus, self.n & 0x80 == 0),
            0x11 => self.load::<IZY, B>(bus, Self::ora),
            0x12 => {
                if cmos {
                    self.load::<ZPI, B>(bus, Self::ora)
                } else {
                    self.kil(bus)
                }
            }
            0x13 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZY, B>(bus, Self::slo)
                }
            }
            0x14 => {
                if cmos {
                    self.modify::<ZP, B>(bus, Self::trb)
                } else {
                    self.nop_zpx(bus)
                }
            }
            0x15 => self.load::<ZPX, B>(bus, Self::ora),
            0x16 => self.modify::<ZPX, B>(bus, Self::asl),
            0x17 => {
                if bits {
                    self.modify_bit(bus, |m| m & !0x02)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZPX, B>(bus, Self::slo)
                }
            }
            0x18 => self.implied(bus, |cpu| cpu.c = false),
            0x19 => self.load::<ABY, B>(bus, Self::ora),
            0x1a => {
                if cmos {
                    self.implied(bus, |cpu| cpu.a = cpu.inc(cpu.a))
                } else {
                    self.implied(bus, |_| {})
                }
            }
            0x1b => {
                if cmos {
                    1
                } else {
                    self.modify::<ABY, B>(bus, Self::slo)
                }
            }
            0x1c => {
                if cmos {
                    self.modify::<ABS, B>(bus, Self::trb)
                } else {
                    self.nop_abx(bus)
                }
            }
            0x1d => self.load::<ABX, B>(bus, Self::ora),
            0x1e => self.modify::<ABX, B>(bus, Self::asl),
            0x1f => {
                if bits {
                    self.branch_on_bit(bus, 1, false)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABX, B>(bus, Self::slo)
                }
            }
            0x20 => self.jsr(bus),
            0x21 => self.load::<IZX, B>(bus, Self::and),
            0x22 => {
                if cmos {
                    self.nop_immediate(bus)
                } else {
                    self.kil(bus)
                }
            }
            0x23 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZX, B>(bus, Self::rla)
                }
            }
            0x24 => self.load::<ZP, B>(bus, Self::bit),
            0x25 => self.load::<ZP, B>(bus, Self::and),
            0x26 => self.modify::<ZP, B>(bus, Self::rol),
            0x27 => {
                if bits {
                    self.modify_bit(bus, |m| m & !0x04)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZP, B>(bus, Self::rla)
                }
            }
            0x28 => self.plp(bus),
            0x29 => self.load::<IMM, B>(bus, Self::and),
            0x2a => self.implied(bus, |cpu| cpu.a = cpu.rol(cpu.a)),
            0x2b => {
                if cmos {
                    1
                } else {
                    self.load::<IMM, B>(bus, Self::anc)
                }
            }
            0x2c => self.load::<ABS, B>(bus, Self::bit),
            0x2d => self.load::<ABS, B>(bus, Self::and),
            0x2e => self.modify::<ABS, B>(bus, Self::rol),
            0x2f => {
                if bits {
                    self.branch_on_bit(bus, 2, false)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABS, B>(bus, Self::rla)
                }
            }
            0x30 => self.branch(bus, self.n & 0x80 != 0),
            0x31 => self.load::<IZY, B>(bus, Self::and),
            0x32 => {
                if cmos {
                    self.load::<ZPI, B>(bus, Self::and)
                } else {
                    self.kil(bus)
                }
            }
            0x33 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZY, B>(bus, Self::rla)
                }
            }
            0x34 => {
                if cmos {
                    self.load::<ZPX, B>(bus, Self::bit)
                } else {
                    self.nop_zpx(bus)
                }
            }
            0x35 => self.load::<ZPX, B>(bus, Self::and),
            0x36 => self.modify::<ZPX, B>(bus, Self::rol),
            0x37 => {
                if bits {
                    self.modify_bit(bus, |m| m & !0x08)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZPX, B>(bus, Self::rla)
                }
            }
            0x38 => self.implied(bus, |cpu| cpu.c = true),
            0x39 => self.load::<ABY, B>(bus, Self::and),
            0x3a => {
                if cmos {
                    self.implied(bus, |cpu| cpu.a = cpu.dec(cpu.a))
                } else {
                    self.implied(bus, |_| {})
                }
            }
            0x3b => {
                if cmos {
                    1
                } else {
                    self.modify::<ABY, B>(bus, Self::rla)
                }
            }
            0x3c => {
                if cmos {
                    self.load::<ABX, B>(bus, Self::bit)
                } else {
                    self.nop_abx(bus)
                }
            }
            0x3d => self.load::<ABX, B>(bus, Self::and),
            0x3e => self.modify::<ABX, B>(bus, Self::rol),
            0x3f => {
                if bits {
                    self.branch_on_bit(bus, 3, false)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABX, B>(bus, Self::rla)
                }
            }
            0x40 => self.rti(bus),
            0x41 => self.load::<IZX, B>(bus, Self::eor),
            0x42 => {
                if cmos {
                    self.nop_immediate(bus)
                } else {
                    self.kil(bus)
                }
            }
            0x43 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZX, B>(bus, Self::sre)
                }
            }
            0x44 => self.nop_zp(bus),
            0x45 => self.load::<ZP, B>(bus, Self::eor),
            0x46 => self.modify::<ZP, B>(bus, Self::lsr),
            0x47 => {
                if bits {
                    self.modify_bit(bus, |m| m & !0x10)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZP, B>(bus, Self::sre)
                }
            }
            0x48 => self.push_register(bus, self.a),
            0x49 => self.load::<IMM, B>(bus, Self::eor),
            0x4a => self.implied(bus, |cpu| cpu.a = cpu.lsr(cpu.a)),
            0x4b => {
                if cmos {
                    1
                } else {
                    self.load::<IMM, B>(bus, |cpu, m| cpu.a = cpu.lsr(cpu.a & m))
                }
            }
            0x4c => self.jmp(bus),
            0x4d => self.load::<ABS, B>(bus, Self::eor),
            0x4e => self.modify::<ABS, B>(bus, Self::lsr),
            0x4f => {
                if bits {
                    self.branch_on_bit(bus, 4, false)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABS, B>(bus, Self::sre)
                }
            }
            0x50 => self.branch(bus, self.v & 0x80 == 0),
            0x51 => self.load::<IZY, B>(bus, Self::eor),
            0x52 => {
                if cmos {
                    self.load::<ZPI, B>(bus, Self::eor)
                } else {
                    self.kil(bus)
                }
            }
            0x53 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZY, B>(bus, Self::sre)
                }
            }
            0x54 => self.nop_zpx(bus),
            0x55 => self.load::<ZPX, B>(bus, Self::eor),
            0x56 => self.modify::<ZPX, B>(bus, Self::lsr),
            0x57 => {
                if bits {
                    self.modify_bit(bus, |m| m & !0x20)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZPX, B>(bus, Self::sre)
                }
            }
            0x58 => self.implied(bus, |cpu| cpu.set_i_late(false)),
            0x59 => self.load::<ABY, B>(bus, Self::eor),
            0x5a => {
                if cmos {
                    self.push_register(bus, self.y)
                } else {
                    self.implied(bus, |_| {})
                }
            }
            0x5b => {
                if cmos {
                    1
                } else {
                    self.modify::<ABY, B>(bus, Self::sre)
                }
            }
            0x5c => {
                if cmos {
                    self.nop_5c(bus)
                } else {
                    self.nop_abx(bus)
                }
            }
            0x5d => self.load::<ABX, B>(bus, Self::eor),
            0x5e => {
                if M::WDC {
                    // MAME's W65C02S reads the zero page byte after the operand here.
                    let (address, crossed) = self.abs_indexed::<false, B>(bus, self.x);
                    self.modify_at(bus, address, address.wrapping_add(1) & 0xff, Self::lsr);
                    6 + crossed
                } else {
                    self.modify::<ABX, B>(bus, Self::lsr)
                }
            }
            0x5f => {
                if bits {
                    self.branch_on_bit(bus, 5, false)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABX, B>(bus, Self::sre)
                }
            }
            0x60 => self.rts(bus),
            0x61 => self.adc::<IZX, B>(bus),
            0x62 => {
                if cmos {
                    self.nop_immediate(bus)
                } else {
                    self.kil(bus)
                }
            }
            0x63 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZX, B>(bus, Self::rra)
                }
            }
            0x64 => {
                if cmos {
                    self.store::<ZP, B>(bus, 0)
                } else {
                    self.nop_zp(bus)
                }
            }
            0x65 => self.adc::<ZP, B>(bus),
            0x66 => self.modify::<ZP, B>(bus, Self::ror),
            0x67 => {
                if bits {
                    self.modify_bit(bus, |m| m & !0x40)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZP, B>(bus, Self::rra)
                }
            }
            0x68 => {
                let value = self.pull_register(bus);
                self.a = value;
                4
            }
            0x69 => self.adc::<IMM, B>(bus),
            0x6a => self.implied(bus, |cpu| cpu.a = cpu.ror(cpu.a)),
            0x6b => {
                if cmos {
                    1
                } else {
                    self.load::<IMM, B>(bus, Self::arr)
                }
            }
            0x6c => self.jmp_indirect(bus),
            0x6d => self.adc::<ABS, B>(bus),
            0x6e => self.modify::<ABS, B>(bus, Self::ror),
            0x6f => {
                if bits {
                    self.branch_on_bit(bus, 6, false)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABS, B>(bus, Self::rra)
                }
            }
            0x70 => self.branch(bus, self.v & 0x80 != 0),
            0x71 => self.adc::<IZY, B>(bus),
            0x72 => {
                if cmos {
                    self.adc::<ZPI, B>(bus)
                } else {
                    self.kil(bus)
                }
            }
            0x73 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZY, B>(bus, Self::rra)
                }
            }
            0x74 => {
                if cmos {
                    self.store::<ZPX, B>(bus, 0)
                } else {
                    self.nop_zpx(bus)
                }
            }
            0x75 => self.adc::<ZPX, B>(bus),
            0x76 => self.modify::<ZPX, B>(bus, Self::ror),
            0x77 => {
                if bits {
                    self.modify_bit(bus, |m| m & !0x80)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZPX, B>(bus, Self::rra)
                }
            }
            0x78 => self.implied(bus, |cpu| cpu.set_i_late(true)),
            0x79 => self.adc::<ABY, B>(bus),
            0x7a => {
                if cmos {
                    let value = self.pull_register(bus);
                    self.y = value;
                    4
                } else {
                    self.implied(bus, |_| {})
                }
            }
            0x7b => {
                if cmos {
                    1
                } else {
                    self.modify::<ABY, B>(bus, Self::rra)
                }
            }
            0x7c => {
                if cmos {
                    self.jmp_indexed_indirect(bus)
                } else {
                    self.nop_abx(bus)
                }
            }
            0x7d => self.adc::<ABX, B>(bus),
            0x7e => self.modify::<ABX, B>(bus, Self::ror),
            0x7f => {
                if bits {
                    self.branch_on_bit(bus, 7, false)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABX, B>(bus, Self::rra)
                }
            }
            0x80 => {
                if cmos {
                    let offset = self.arg(bus);
                    2 + self.jump_relative(bus, offset)
                } else {
                    self.nop_immediate(bus)
                }
            }
            0x81 => self.store::<IZX, B>(bus, self.a),
            0x82 => self.nop_immediate(bus),
            0x83 => {
                if cmos {
                    1
                } else {
                    self.store::<IZX, B>(bus, self.a & self.x)
                }
            }
            0x84 => self.store::<ZP, B>(bus, self.y),
            0x85 => self.store::<ZP, B>(bus, self.a),
            0x86 => self.store::<ZP, B>(bus, self.x),
            0x87 => {
                if bits {
                    self.modify_bit(bus, |m| m | 0x01)
                } else if cmos {
                    1
                } else {
                    self.store::<ZP, B>(bus, self.a & self.x)
                }
            }
            0x88 => self.implied(bus, |cpu| cpu.y = cpu.dec(cpu.y)),
            0x89 => {
                if cmos {
                    self.load::<IMM, B>(bus, |cpu, m| cpu.z = cpu.a & m)
                } else {
                    self.nop_immediate(bus)
                }
            }
            0x8a => self.implied(bus, |cpu| cpu.lda(cpu.x)),
            0x8b => {
                if cmos {
                    1
                } else {
                    self.load::<IMM, B>(bus, |cpu, m| cpu.lda(cpu.a & m & cpu.x))
                }
            }
            0x8c => self.store::<ABS, B>(bus, self.y),
            0x8d => self.store::<ABS, B>(bus, self.a),
            0x8e => self.store::<ABS, B>(bus, self.x),
            0x8f => {
                if bits {
                    self.branch_on_bit(bus, 0, true)
                } else if cmos {
                    1
                } else {
                    self.store::<ABS, B>(bus, self.a & self.x)
                }
            }
            0x90 => self.branch(bus, !self.c),
            0x91 => self.store::<IZY, B>(bus, self.a),
            0x92 => {
                if cmos {
                    self.store::<ZPI, B>(bus, self.a)
                } else {
                    self.kil(bus)
                }
            }
            0x93 => {
                if cmos {
                    1
                } else {
                    self.sha_izy(bus)
                }
            }
            0x94 => self.store::<ZPX, B>(bus, self.y),
            0x95 => self.store::<ZPX, B>(bus, self.a),
            0x96 => self.store::<ZPY, B>(bus, self.x),
            0x97 => {
                if bits {
                    self.modify_bit(bus, |m| m | 0x02)
                } else if cmos {
                    1
                } else {
                    self.store::<ZPY, B>(bus, self.a & self.x)
                }
            }
            0x98 => self.implied(bus, |cpu| cpu.lda(cpu.y)),
            0x99 => self.store::<ABY, B>(bus, self.a),
            0x9a => self.implied(bus, |cpu| cpu.s = cpu.x),
            0x9b => {
                if cmos {
                    1
                } else {
                    let base = self.abs_base(bus, self.y);
                    self.s = self.a & self.x;
                    self.store_high(bus, base, self.y, self.a & self.x);
                    5
                }
            }
            0x9c => {
                if cmos {
                    self.store::<ABS, B>(bus, 0)
                } else {
                    let base = self.abs_base(bus, self.x);
                    self.store_high(bus, base, self.x, self.y);
                    5
                }
            }
            0x9d => self.store::<ABX, B>(bus, self.a),
            0x9e => {
                if cmos {
                    self.store::<ABX, B>(bus, 0)
                } else {
                    let base = self.abs_base(bus, self.y);
                    self.store_high(bus, base, self.y, self.x);
                    5
                }
            }
            0x9f => {
                if bits {
                    self.branch_on_bit(bus, 1, true)
                } else if cmos {
                    1
                } else {
                    let base = self.abs_base(bus, self.y);
                    self.store_high(bus, base, self.y, self.a & self.x);
                    5
                }
            }
            0xa0 => self.load::<IMM, B>(bus, Self::ldy),
            0xa1 => self.load::<IZX, B>(bus, Self::lda),
            0xa2 => self.load::<IMM, B>(bus, Self::ldx),
            0xa3 => {
                if cmos {
                    1
                } else {
                    self.load::<IZX, B>(bus, Self::lax)
                }
            }
            0xa4 => self.load::<ZP, B>(bus, Self::ldy),
            0xa5 => scan(self, bus).unwrap_or_else(|| self.load::<ZP, B>(bus, Self::lda)),
            0xa6 => self.load::<ZP, B>(bus, Self::ldx),
            0xa7 => {
                if bits {
                    self.modify_bit(bus, |m| m | 0x04)
                } else if cmos {
                    1
                } else {
                    self.load::<ZP, B>(bus, Self::lax)
                }
            }
            0xa8 => self.implied(bus, |cpu| cpu.ldy(cpu.a)),
            0xa9 => self.load::<IMM, B>(bus, Self::lda),
            0xaa => self.implied(bus, |cpu| cpu.ldx(cpu.a)),
            0xab => {
                if cmos {
                    1
                } else {
                    self.load::<IMM, B>(bus, Self::lax)
                }
            }
            0xac => self.load::<ABS, B>(bus, Self::ldy),
            0xad => self.load::<ABS, B>(bus, Self::lda),
            0xae => self.load::<ABS, B>(bus, Self::ldx),
            0xaf => {
                if bits {
                    self.branch_on_bit(bus, 2, true)
                } else if cmos {
                    1
                } else {
                    self.load::<ABS, B>(bus, Self::lax)
                }
            }
            0xb0 => self.branch(bus, self.c),
            0xb1 => self.load::<IZY, B>(bus, Self::lda),
            0xb2 => {
                if cmos {
                    self.load::<ZPI, B>(bus, Self::lda)
                } else {
                    self.kil(bus)
                }
            }
            0xb3 => {
                if cmos {
                    1
                } else {
                    self.load::<IZY, B>(bus, Self::lax)
                }
            }
            0xb4 => self.load::<ZPX, B>(bus, Self::ldy),
            0xb5 => self.load::<ZPX, B>(bus, Self::lda),
            0xb6 => self.load::<ZPY, B>(bus, Self::ldx),
            0xb7 => {
                if bits {
                    self.modify_bit(bus, |m| m | 0x08)
                } else if cmos {
                    1
                } else {
                    self.load::<ZPY, B>(bus, Self::lax)
                }
            }
            0xb8 => self.implied(bus, |cpu| cpu.v = 0),
            0xb9 => self.load::<ABY, B>(bus, Self::lda),
            0xba => self.implied(bus, |cpu| cpu.ldx(cpu.s)),
            0xbb => {
                if cmos {
                    1
                } else {
                    self.load::<ABY, B>(bus, Self::las)
                }
            }
            0xbc => self.load::<ABX, B>(bus, Self::ldy),
            0xbd => self.load::<ABX, B>(bus, Self::lda),
            0xbe => self.load::<ABY, B>(bus, Self::ldx),
            0xbf => {
                if bits {
                    self.branch_on_bit(bus, 3, true)
                } else if cmos {
                    1
                } else {
                    self.load::<ABY, B>(bus, Self::lax)
                }
            }
            0xc0 => self.load::<IMM, B>(bus, Self::cpy),
            0xc1 => self.load::<IZX, B>(bus, Self::cmp),
            0xc2 => self.nop_immediate(bus),
            0xc3 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZX, B>(bus, Self::dcp)
                }
            }
            0xc4 => self.load::<ZP, B>(bus, Self::cpy),
            0xc5 => self.load::<ZP, B>(bus, Self::cmp),
            0xc6 => self.modify::<ZP, B>(bus, Self::dec),
            0xc7 => {
                if bits {
                    self.modify_bit(bus, |m| m | 0x10)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZP, B>(bus, Self::dcp)
                }
            }
            0xc8 => {
                scan(self, bus).unwrap_or_else(|| self.implied(bus, |cpu| cpu.y = cpu.inc(cpu.y)))
            }
            0xc9 => self.load::<IMM, B>(bus, Self::cmp),
            0xca => self.implied(bus, |cpu| cpu.x = cpu.dec(cpu.x)),
            0xcb => {
                if M::WAIT_STOP {
                    self.wai(bus)
                } else if cmos {
                    1
                } else {
                    self.load::<IMM, B>(bus, Self::sbx)
                }
            }
            0xcc => self.load::<ABS, B>(bus, Self::cpy),
            0xcd => self.load::<ABS, B>(bus, Self::cmp),
            0xce => self.modify::<ABS, B>(bus, Self::dec),
            0xcf => {
                if bits {
                    self.branch_on_bit(bus, 4, true)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABS, B>(bus, Self::dcp)
                }
            }
            0xd0 => self.branch(bus, self.z != 0),
            0xd1 => self.load::<IZY, B>(bus, Self::cmp),
            0xd2 => {
                if cmos {
                    self.load::<ZPI, B>(bus, Self::cmp)
                } else {
                    self.kil(bus)
                }
            }
            0xd3 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZY, B>(bus, Self::dcp)
                }
            }
            0xd4 => self.nop_zpx(bus),
            0xd5 => self.load::<ZPX, B>(bus, Self::cmp),
            0xd6 => self.modify::<ZPX, B>(bus, Self::dec),
            0xd7 => {
                if bits {
                    self.modify_bit(bus, |m| m | 0x20)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZPX, B>(bus, Self::dcp)
                }
            }
            0xd8 => self.implied(bus, |cpu| cpu.d = false),
            0xd9 => self.load::<ABY, B>(bus, Self::cmp),
            0xda => {
                if cmos {
                    self.push_register(bus, self.x)
                } else {
                    self.implied(bus, |_| {})
                }
            }
            0xdb => {
                if M::WAIT_STOP {
                    self.stp()
                } else if cmos {
                    1
                } else {
                    self.modify::<ABY, B>(bus, Self::dcp)
                }
            }
            0xdc => {
                if cmos {
                    self.nop_abx_cmos(bus)
                } else {
                    self.nop_abx(bus)
                }
            }
            0xdd => self.load::<ABX, B>(bus, Self::cmp),
            0xde => self.modify::<ABX, B>(bus, Self::dec),
            0xdf => {
                if bits {
                    self.branch_on_bit(bus, 5, true)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABX, B>(bus, Self::dcp)
                }
            }
            0xe0 => self.load::<IMM, B>(bus, Self::cpx),
            0xe1 => self.sbc::<IZX, B>(bus),
            0xe2 => self.nop_immediate(bus),
            0xe3 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZX, B>(bus, Self::isb)
                }
            }
            0xe4 => self.load::<ZP, B>(bus, Self::cpx),
            0xe5 => self.sbc::<ZP, B>(bus),
            0xe6 => self.modify::<ZP, B>(bus, Self::inc),
            0xe7 => {
                if bits {
                    self.modify_bit(bus, |m| m | 0x40)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZP, B>(bus, Self::isb)
                }
            }
            0xe8 => self.implied(bus, |cpu| cpu.x = cpu.inc(cpu.x)),
            0xe9 => self.sbc::<IMM, B>(bus),
            0xea => self.implied(bus, |_| {}),
            0xeb => {
                if cmos {
                    1
                } else {
                    self.load::<IMM, B>(bus, Self::sbc_nmos)
                }
            }
            0xec => self.load::<ABS, B>(bus, Self::cpx),
            0xed => self.sbc::<ABS, B>(bus),
            0xee => self.modify::<ABS, B>(bus, Self::inc),
            0xef => {
                if bits {
                    self.branch_on_bit(bus, 6, true)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABS, B>(bus, Self::isb)
                }
            }
            0xf0 => self.branch(bus, self.z == 0),
            0xf1 => self.sbc::<IZY, B>(bus),
            0xf2 => {
                if cmos {
                    self.sbc::<ZPI, B>(bus)
                } else {
                    self.kil(bus)
                }
            }
            0xf3 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZY, B>(bus, Self::isb)
                }
            }
            0xf4 => self.nop_zpx(bus),
            0xf5 => self.sbc::<ZPX, B>(bus),
            0xf6 => self.modify::<ZPX, B>(bus, Self::inc),
            0xf7 => {
                if bits {
                    self.modify_bit(bus, |m| m | 0x80)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZPX, B>(bus, Self::isb)
                }
            }
            0xf8 => self.implied(bus, |cpu| cpu.d = true),
            0xf9 => self.sbc::<ABY, B>(bus),
            0xfa => {
                if cmos {
                    let value = self.pull_register(bus);
                    self.x = value;
                    4
                } else {
                    self.implied(bus, |_| {})
                }
            }
            0xfb => {
                if cmos {
                    1
                } else {
                    self.modify::<ABY, B>(bus, Self::isb)
                }
            }
            0xfc => {
                if cmos {
                    self.nop_abx_cmos(bus)
                } else {
                    self.nop_abx(bus)
                }
            }
            0xfd => self.sbc::<ABX, B>(bus),
            0xfe => self.modify::<ABX, B>(bus, Self::inc),
            0xff => {
                if bits {
                    self.branch_on_bit(bus, 7, true)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABX, B>(bus, Self::isb)
                }
            }
        }
    }
}
