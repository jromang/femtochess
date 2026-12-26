//! The V20's own instructions: the 80186's and NEC's.

use super::{AX, BP, BX, Bus, CX, Cpu, DI, DS, DX, SI, SP, SS, alu::adjusted};

impl<const NEC: bool> Cpu<NEC> {
    /// 0x60 to 0x6F on the V20: the 80186 instructions, REPNC and REPC.
    pub(super) fn nec_186<B: Bus>(&mut self, bus: &mut B, op: u8) {
        match op {
            0x60 => {
                let sp = self.regs[SP];
                for r in [AX, CX, DX, BX] {
                    let value = self.regs[r];
                    self.push(bus, value);
                }
                self.push(bus, sp);
                for r in [BP, SI, DI] {
                    let value = self.regs[r];
                    self.push(bus, value);
                }
                self.clk(67);
            }
            0x61 => {
                for r in [DI, SI, BP] {
                    self.regs[r] = self.pop(bus);
                }
                // SP's own word is not read.
                self.regs[SP] = self.regs[SP].wrapping_add(2);
                for r in [BX, DX, CX, AX] {
                    self.regs[r] = self.pop(bus);
                }
                self.clk(75);
            }
            0x62 => {
                self.fetch_modrm(bus);
                let low = self.get_rm16(bus) as i16;
                let high = self.next_rm16(bus) as i16;
                let value = self.regs[usize::from(self.reg_field())] as i16;
                if value < low || value > high {
                    self.interrupt(bus, Some(5));
                }
                self.clk(20);
            }
            0x64 | 0x65 => self.rep(bus, op),
            0x68 => {
                let value = self.fetch16(bus);
                self.push(bus, value);
                self.clk(12);
            }
            0x69 | 0x6b => {
                self.fetch_modrm(bus);
                let src = self.get_rm16(bus);
                let imm = if op == 0x69 {
                    self.fetch16(bus)
                } else {
                    self.fetch8(bus) as i8 as u16
                };
                let res = i32::from(src as i16) * i32::from(imm as i16);
                let flag = u32::from(res >> 15 != 0 && res >> 15 != -1);
                self.carry = flag;
                self.overflow = flag;
                self.regs[usize::from(self.reg_field())] = res as u16;
                if op == 0x69 {
                    self.ckm(0, 0, 42, 52);
                } else {
                    self.ckm(0, 0, 34, 44);
                }
            }
            0x6a => {
                let value = self.fetch8(bus) as i8 as u16;
                self.push(bus, value);
                self.clk(11);
            }
            0x6c..=0x6f => self.string_op(bus, op),
            // FPO2, a coprocessor's instruction, as the 8087's: its operand is read.
            // 0x63, undefined, has an operand too.
            0x63 | 0x66 | 0x67 => {
                self.fetch_modrm(bus);
                self.get_rm16(bus);
                self.clk(10);
            }
            _ => self.clk(10),
        }
    }

    /// PREPARE (ENTER): a stack frame of `size` bytes, `level` levels deep.
    pub(super) fn enter<B: Bus>(&mut self, bus: &mut B) {
        let size = self.fetch16(bus);
        let level = self.fetch8(bus);
        self.clk(23);
        let outer = self.regs[BP];
        self.push(bus, outer);
        let frame = self.regs[SP];
        // The outer frames' pointers, then this one's, above the frame's own memory.
        for i in 1..u16::from(level) {
            let value = self.read16(bus, SS, outer.wrapping_sub(i * 2));
            self.push(bus, value);
            self.clk(16);
        }
        if level != 0 {
            self.push(bus, frame);
        }
        self.regs[BP] = frame;
        self.regs[SP] = self.regs[SP].wrapping_sub(size);
    }

    /// The V20's 0x0F group: bit operations, packed decimal strings, nibble rotations and bit
    /// fields.
    pub(super) fn nec_0f<B: Bus>(&mut self, bus: &mut B) {
        let op = self.fetch8(bus);
        match op {
            0x10..=0x1f => {
                self.fetch_modrm(bus);
                let word = op & 1 != 0;
                let value = if word {
                    u32::from(self.get_rm16(bus))
                } else {
                    u32::from(self.get_rm8(bus))
                };
                let bits = if word { 0xf } else { 0x7 };
                let (bit, cycles) = if op & 8 == 0 {
                    (
                        u32::from(self.r8(1)) & bits,
                        [3, 5, 4, 4][usize::from(op >> 1 & 3)],
                    )
                } else {
                    (
                        u32::from(self.fetch8(bus)) & bits,
                        [4, 6, 5, 5][usize::from(op >> 1 & 3)],
                    )
                };
                self.clk(cycles);
                let mask = 1u32 << bit;
                let res = match op >> 1 & 3 {
                    0 => {
                        // TEST1
                        self.zero = u16::from(value & mask != 0);
                        self.carry = 0;
                        self.overflow = 0;
                        return;
                    }
                    1 => value & !mask,
                    2 => value | mask,
                    _ => value ^ mask,
                };
                if word {
                    self.put_back_rm16(bus, res as u16);
                } else {
                    self.put_back_rm8(bus, res as u8);
                }
            }
            0x20 | 0x22 | 0x26 => {
                self.packed_decimal(bus, op);
                self.clk(7);
            }
            0x28 => {
                // ROL4: AL's low digit goes to its high one too, as on a real V20.
                self.fetch_modrm(bus);
                let (value, al) = (self.get_rm8(bus), self.al());
                self.put_back_rm8(bus, value << 4 | al & 0x0f);
                self.set_al(al << 4 | value >> 4);
                self.ckm(0, 0, 13, 28);
            }
            0x2a => {
                // ROR4: AL takes the whole operand, as on a real V20.
                self.fetch_modrm(bus);
                let (value, al) = (self.get_rm8(bus), self.al());
                self.put_back_rm8(bus, al << 4 | value >> 4);
                self.set_al(value);
                self.ckm(0, 0, 17, 32);
            }
            0x31 | 0x39 => self.bit_insert(bus, op == 0x39),
            0x33 | 0x3b => self.bit_extract(bus, op == 0x3b),
            _ => {
                // BRKEM (0xFF) enters the 8080 mode, which this core does not run; the other
                // codes are undefined.
                if op == 0xff {
                    self.fault = true;
                    self.ip = self.prev_ip;
                }
            }
        }
    }

    /// ADD4S (0x20), SUB4S (0x22), CMP4S (0x26): CL digits of packed decimal at DS1:IY (ES:DI)
    /// and DS0:IX (DS:SI), each byte added or subtracted, then adjusted as by DAA or DAS. The zero
    /// flag says that all are 0.
    fn packed_decimal<B: Bus>(&mut self, bus: &mut B, op: u8) {
        let add = op == 0x20;
        let count = u16::from(self.r8(1)).div_ceil(2);
        let (mut si, mut di) = (self.regs[SI], self.regs[DI]);
        self.zero = 0;
        self.carry = 0;
        for _ in 0..count {
            self.clk(19);
            let s = self.read8(bus, DS, si);
            let address = self.es_address(di);
            let d = bus.read(address);
            let carry = self.cf();
            let (sum, half, over) = if add {
                let (sum, first) = d.overflowing_add(s);
                let (sum, second) = sum.overflowing_add(carry.into());
                (
                    sum,
                    (d & 15) + (s & 15) + u8::from(carry) > 15,
                    first | second,
                )
            } else {
                let (sum, first) = d.overflowing_sub(s);
                let (sum, second) = sum.overflowing_sub(carry.into());
                (sum, d & 15 < (s & 15) + u8::from(carry), first | second)
            };
            let (bcd, _, carry) = adjusted(sum, half, over, add);
            self.carry = carry.into();
            if op != 0x26 {
                bus.write(address, bcd);
            }
            if bcd != 0 {
                self.zero = 1;
            }
            si = si.wrapping_add(1);
            di = di.wrapping_add(1);
        }
    }

    /// INS: AX's low bits into the bit field at DS1:IY (ES:DI), from the bit offset in the
    /// ModRM's r/m register, as long as the reg register (or the immediate) plus one.
    fn bit_insert<B: Bus>(&mut self, bus: &mut B, immediate: bool) {
        self.fetch_modrm(bus);
        let offset_reg = self.modrm & 7;
        let offset = u32::from(self.r8(offset_reg) & 0x0f);
        let length = if immediate {
            u32::from(self.fetch8(bus) & 0x0f) + 1
        } else {
            u32::from(self.r8(self.reg_field()) & 0x0f) + 1
        };
        let field = (1u32 << length) - 1;
        // Before AX is read, which may hold the offset.
        self.set_r8(offset_reg, ((offset + length) & 0x0f) as u8);
        let ax = u32::from(self.regs[AX]);
        let address = self.es_address(self.regs[DI]);
        let old = u32::from(bus.read_word(address));
        let new = (old & !(field << offset)) | ((ax & field) << offset);
        bus.write_word(address, new as u16);
        if offset + length > 15 {
            self.regs[DI] = self.regs[DI].wrapping_add(2);
        }
        if offset + length > 16 {
            let rest = (1u32 << (length - (16 - offset))) - 1;
            let address = self.es_address(self.regs[DI]);
            let old = u32::from(bus.read_word(address));
            bus.write_word(
                address,
                ((old & !rest) | ((ax >> (16 - offset)) & rest)) as u16,
            );
        }
        self.clk(if immediate { 103 } else { 113 });
    }

    /// EXT: the bit field at DS0:IX (DS:SI) into AX.
    fn bit_extract<B: Bus>(&mut self, bus: &mut B, immediate: bool) {
        self.fetch_modrm(bus);
        let offset_reg = self.modrm & 7;
        let offset = u32::from(self.r8(offset_reg) & 0x0f);
        let length = if immediate {
            u32::from(self.fetch8(bus) & 0x0f) + 1
        } else {
            u32::from(self.r8(self.reg_field()) & 0x0f) + 1
        };
        let mut ax = u32::from(self.read16(bus, DS, self.regs[SI])) >> offset;
        if offset + length > 15 {
            self.regs[SI] = self.regs[SI].wrapping_add(2);
        }
        if offset + length > 16 {
            ax |= u32::from(self.read16(bus, DS, self.regs[SI])) << (16 - offset);
        }
        self.regs[AX] = (ax & ((1u32 << length) - 1)) as u16;
        self.set_r8(offset_reg, ((offset + length) & 0x0f) as u8);
        self.clk(if immediate { 52 } else { 59 });
    }
}
