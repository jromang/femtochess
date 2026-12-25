//! The instructions, by opcode.

use super::{
    AX, BP, BX, Bus, CS, CX, Cpu, DS, DX, ES, NO_PREFIX, PREFETCH_CYCLES, PREFETCH_SIZE, SP, SS,
    timing as t,
};

/// The segment register a prefix byte selects, if it is one.
#[inline(always)]
pub(super) fn segment_prefix(op: u8) -> Option<u8> {
    match op {
        0x26 => Some(ES as u8),
        0x2e => Some(CS as u8),
        0x36 => Some(SS as u8),
        0x3e => Some(DS as u8),
        _ => None,
    }
}

impl<const NEC: bool> Cpu<NEC> {
    /// Runs one instruction (or takes a pending interrupt and runs the first instruction of its
    /// handler, or idles while halted) and returns the clock cycles it took.
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.clocks = 0;
        let iflag = self.iflag;
        self.prev_ip = self.ip;
        if self.nmi_pending || self.irq_line || self.halted || self.no_interrupt != 0 {
            if self.no_interrupt == 0 {
                if self.nmi_pending {
                    self.nmi_pending = false;
                    self.halted = false;
                    self.interrupt(bus, Some(2));
                } else if self.irq_line && self.iflag {
                    self.halted = false;
                    self.interrupt(bus, None);
                }
            }
            if self.halted {
                self.cycles += 2;
                return 2;
            }
            if self.no_interrupt != 0 {
                self.no_interrupt -= 1;
            }
        }
        if self.fault {
            self.cycles += 2;
            return 2;
        }
        self.prefix = NO_PREFIX;
        if NEC {
            self.cur_cycles = 0;
            if let Some(rep) = self.rep {
                self.rep = None;
                self.ip = rep.ip;
                self.prefix = rep.prefix;
                self.repeat(bus, rep.kind, rep.op);
                self.prefix = NO_PREFIX;
                self.do_prefetch();
                self.cycles += u64::from(self.clocks);
                return self.clocks;
            }
        }
        let mut op = self.fetch8(bus);
        if !NEC {
            // The 8086 takes its segment prefixes as instructions of their own, with no
            // interrupt between them and the next.
            if segment_prefix(op).is_some() {
                op = self.prefixes(bus, op);
            }
        }
        self.execute(bus, op);
        self.prefix = NO_PREFIX;
        if NEC {
            self.do_prefetch();
        } else if self.iflag != iflag {
            bus.interrupt_flag(self.iflag);
        }
        self.cycles += u64::from(self.clocks);
        self.clocks
    }

    /// The V20's prefetch queue after an instruction, as MAME counts it: bytes fetched beyond
    /// the queue cost 4 cycles each unless the instruction's own cycles covered them; the
    /// instruction's spare cycles fill the queue again.
    #[inline(always)]
    fn do_prefetch(&mut self) {
        while self.prefetch_count < 0 {
            self.prefetch_count += 1;
            if self.cur_cycles > PREFETCH_CYCLES {
                self.cur_cycles -= PREFETCH_CYCLES;
            } else {
                self.clocks += PREFETCH_CYCLES;
            }
        }
        if self.prefetch_reset {
            self.prefetch_count = 0;
            self.prefetch_reset = false;
            return;
        }
        while self.cur_cycles >= PREFETCH_CYCLES && self.prefetch_count < PREFETCH_SIZE {
            self.cur_cycles -= PREFETCH_CYCLES;
            self.prefetch_count += 1;
        }
    }

    // ---- Execution ----

    /// A conditional jump: the 8086's 16 cycles taken, 4 not; the V20's 10 and 4 (it empties its
    /// queue either way, as MAME's does).
    #[inline(always)]
    fn jump_if<B: Bus>(&mut self, bus: &mut B, condition: bool) {
        if NEC {
            self.prefetch_reset = true;
        }
        let disp = self.fetch8(bus) as i8 as u16;
        if condition {
            self.ip = self.ip.wrapping_add(disp);
            self.ck(t::JCC_T, 10);
        } else {
            self.ck(t::JCC_NT, 4);
        }
    }

    /// The condition of a conditional jump's low nibble.
    #[inline(always)]
    fn condition(&self, code: u8) -> bool {
        let c = match code >> 1 & 7 {
            0 => self.of(),
            1 => self.cf(),
            2 => self.zf(),
            3 => self.cf() || self.zf(),
            4 => self.sf(),
            5 => self.pf(),
            6 => self.sf() != self.of(),
            _ => self.zf() || self.sf() != self.of(),
        };
        c != (code & 1 != 0)
    }

    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(super) fn execute<B: Bus>(&mut self, bus: &mut B, op: u8) {
        match op {
            // ALU r/m8, r8
            0x00 | 0x08 | 0x10 | 0x18 | 0x20 | 0x28 | 0x30 | 0x38 => {
                self.fetch_modrm(bus);
                let src = self.r8(self.reg_field());
                let dst = self.get_rm8(bus);
                let operation = op >> 3;
                let res = self.alu8(operation, dst, src);
                if operation == 7 {
                    self.ckm(t::ALU_RR8, t::ALU_RM8, 2, 11);
                } else {
                    self.put_back_rm8(bus, res);
                    self.ckm(t::ALU_RR8, t::ALU_MR8, 2, 16);
                }
            }
            // ALU r/m16, r16
            0x01 | 0x09 | 0x11 | 0x19 | 0x21 | 0x29 | 0x31 | 0x39 => {
                self.fetch_modrm(bus);
                let src = self.regs[usize::from(self.reg_field())];
                let dst = self.get_rm16(bus);
                let operation = op >> 3;
                let res = self.alu16(operation, dst, src);
                if operation == 7 {
                    self.ckm(t::ALU_RR16, t::ALU_RM16, 2, 15);
                } else {
                    self.put_back_rm16(bus, res);
                    // MAME's 8086 counts XOR to memory as a read.
                    let i86_mem = if operation == 6 {
                        t::ALU_RM16
                    } else {
                        t::ALU_MR16
                    };
                    self.ckm(t::ALU_RR16, i86_mem, 2, 24);
                }
            }
            // ALU r8, r/m8
            0x02 | 0x0a | 0x12 | 0x1a | 0x22 | 0x2a | 0x32 | 0x3a => {
                self.fetch_modrm(bus);
                let src = self.get_rm8(bus);
                let reg = self.reg_field();
                let dst = self.r8(reg);
                let operation = op >> 3;
                let res = self.alu8(operation, dst, src);
                if operation != 7 {
                    self.set_r8(reg, res);
                }
                self.ckm(t::ALU_RR8, t::ALU_RM8, 2, 11);
            }
            // ALU r16, r/m16
            0x03 | 0x0b | 0x13 | 0x1b | 0x23 | 0x2b | 0x33 | 0x3b => {
                self.fetch_modrm(bus);
                let src = self.get_rm16(bus);
                let reg = usize::from(self.reg_field());
                let dst = self.regs[reg];
                let operation = op >> 3;
                let res = self.alu16(operation, dst, src);
                if operation != 7 {
                    self.regs[reg] = res;
                }
                self.ckm(t::ALU_RR16, t::ALU_RM16, 2, 15);
            }
            // ALU AL, imm8
            0x04 | 0x0c | 0x14 | 0x1c | 0x24 | 0x2c | 0x34 | 0x3c => {
                let src = self.fetch8(bus);
                let operation = op >> 3;
                let res = self.alu8(operation, self.al(), src);
                if operation != 7 {
                    self.set_al(res);
                }
                self.ck(t::ALU_RI8, 4);
            }
            // ALU AX, imm16
            0x05 | 0x0d | 0x15 | 0x1d | 0x25 | 0x2d | 0x35 | 0x3d => {
                let src = self.fetch16(bus);
                let operation = op >> 3;
                let res = self.alu16(operation, self.regs[AX], src);
                if operation != 7 {
                    self.regs[AX] = res;
                }
                self.ck(t::ALU_RI16, 4);
            }
            // PUSH segment
            0x06 | 0x0e | 0x16 | 0x1e => {
                let value = self.sregs[usize::from(op >> 3)];
                self.push(bus, value);
                self.ck(t::PUSH_SEG, 12);
            }
            // POP segment
            0x07 | 0x17 | 0x1f => {
                let value = self.pop(bus);
                self.sregs[usize::from(op >> 3)] = value;
                self.ck(t::POP_SEG, 12);
                if op == 0x17 {
                    self.no_interrupt = 1;
                }
            }
            0x0f => {
                if NEC {
                    self.nec_0f(bus);
                } else {
                    // POP CS
                    self.sregs[CS] = self.pop(bus);
                    self.clk(t::POP_SEG);
                }
            }
            // Segment prefixes (the V20's: the 8086's are taken in `step`)
            0x26 | 0x2e | 0x36 | 0x3e => {
                self.prefix = (op >> 3) & 3;
                self.clk(2);
                let next = self.fetch8(bus);
                self.execute(bus, next);
            }
            0x27 => {
                self.decimal_adjust(true);
                self.ck(t::DAA, 3);
            }
            0x2f => {
                self.decimal_adjust(false);
                self.ck(t::DAS, 3);
            }
            0x37 => {
                self.ascii_adjust(true);
                self.ck(t::AAA, 7);
            }
            0x3f => {
                self.ascii_adjust(false);
                self.ck(t::AAS, 7);
            }
            0x40..=0x47 => {
                let r = usize::from(op & 7);
                self.regs[r] = self.inc16(self.regs[r]);
                self.ck(t::INCDEC_R16, 2);
            }
            0x48..=0x4f => {
                let r = usize::from(op & 7);
                self.regs[r] = self.dec16(self.regs[r]);
                self.ck(t::INCDEC_R16, 2);
            }
            0x50..=0x57 => {
                // PUSH SP pushes the decremented SP.
                let r = usize::from(op & 7);
                let value = if r == SP {
                    self.regs[SP].wrapping_sub(2)
                } else {
                    self.regs[r]
                };
                self.push(bus, value);
                self.ck(t::PUSH_R16, 12);
            }
            0x58..=0x5f => {
                let value = self.pop(bus);
                self.regs[usize::from(op & 7)] = value;
                self.ck(t::POP_R16, 12);
            }
            0x60..=0x6f if !NEC => {
                // The 8086 runs these as 0x70 to 0x7F.
                let c = self.condition(op);
                self.jump_if(bus, c);
            }
            0x60..=0x6f => self.nec_186(bus, op),
            0x70..=0x7f => {
                let c = self.condition(op);
                self.jump_if(bus, c);
            }
            0x80 | 0x82 => {
                self.fetch_modrm(bus);
                let dst = self.get_rm8(bus);
                let src = self.fetch8(bus);
                let operation = self.reg_field();
                if self.modrm >= 0xc0 {
                    self.ck(t::ALU_RI8, 4);
                } else if operation == 7 {
                    self.ck(t::ALU_MI8_RO, 13);
                } else {
                    self.ck(t::ALU_MI8, 18);
                }
                let res = self.alu8(operation, dst, src);
                if operation != 7 {
                    self.put_back_rm8(bus, res);
                }
            }
            0x81 | 0x83 => {
                self.fetch_modrm(bus);
                let dst = self.get_rm16(bus);
                let src = if op == 0x81 {
                    self.fetch16(bus)
                } else {
                    self.fetch8(bus) as i8 as u16
                };
                let operation = self.reg_field();
                let (reg, mem_ro, mem) = if op == 0x81 {
                    (t::ALU_RI16, t::ALU_MI16_RO, t::ALU_MI16)
                } else {
                    (t::ALU_R16I8, t::ALU_M16I8_RO, t::ALU_M16I8)
                };
                if self.modrm >= 0xc0 {
                    self.ck(reg, 4);
                } else if operation == 7 {
                    self.ck(mem_ro, 17);
                } else {
                    self.ck(mem, 26);
                }
                let res = self.alu16(operation, dst, src);
                if operation != 7 {
                    self.put_back_rm16(bus, res);
                }
            }
            0x84 => {
                self.fetch_modrm(bus);
                let src = self.r8(self.reg_field());
                let dst = self.get_rm8(bus);
                self.logic8(u32::from(dst & src));
                self.ckm(t::ALU_RR8, t::ALU_RM8, 2, 10);
            }
            0x85 => {
                self.fetch_modrm(bus);
                let src = self.regs[usize::from(self.reg_field())];
                let dst = self.get_rm16(bus);
                self.logic16(u32::from(dst & src));
                self.ckm(t::ALU_RR16, t::ALU_RM16, 2, 14);
            }
            0x86 => {
                self.fetch_modrm(bus);
                let reg = self.reg_field();
                let src = self.r8(reg);
                let dst = self.get_rm8(bus);
                self.set_r8(reg, dst);
                self.put_back_rm8(bus, src);
                self.ckm(t::XCHG_RR8, t::XCHG_RM8, 3, 16);
            }
            0x87 => {
                self.fetch_modrm(bus);
                let reg = usize::from(self.reg_field());
                let src = self.regs[reg];
                let dst = self.get_rm16(bus);
                self.regs[reg] = dst;
                self.put_back_rm16(bus, src);
                self.ckm(t::XCHG_RR16, t::XCHG_RM16, 3, 24);
            }
            0x88 => {
                self.fetch_modrm(bus);
                let value = self.r8(self.reg_field());
                self.put_rm8(bus, value);
                self.ckm(t::MOV_RR8, t::MOV_MR8, 2, 9);
            }
            0x89 => {
                self.fetch_modrm(bus);
                let value = self.regs[usize::from(self.reg_field())];
                self.put_rm16(bus, value);
                self.ckm(t::MOV_RR16, t::MOV_MR16, 2, 13);
            }
            0x8a => {
                self.fetch_modrm(bus);
                let value = self.get_rm8(bus);
                self.set_r8(self.reg_field(), value);
                self.ckm(t::MOV_RR8, t::MOV_RM8, 2, 11);
            }
            0x8b => {
                self.fetch_modrm(bus);
                let value = self.get_rm16(bus);
                self.regs[usize::from(self.reg_field())] = value;
                self.ckm(t::MOV_RR16, t::MOV_RM16, 2, 15);
            }
            0x8c => {
                self.fetch_modrm(bus);
                // Bit 5 of the ModRM byte is ignored.
                let value = self.sregs[usize::from(self.reg_field() & 3)];
                self.put_rm16(bus, value);
                self.ckm(t::MOV_RS, t::MOV_MS, 2, 14);
            }
            0x8d => {
                self.fetch_modrm(bus);
                if self.modrm < 0xc0 {
                    self.effective_address(bus);
                    self.regs[usize::from(self.reg_field())] = self.eo;
                }
                self.ck(t::LEA, 4);
            }
            0x8e => {
                self.fetch_modrm(bus);
                let value = self.get_rm16(bus);
                self.ckm(t::MOV_SR, t::MOV_SM, 2, 15);
                self.sregs[usize::from(self.reg_field() & 3)] = value;
                self.no_interrupt = 1;
            }
            0x8f => {
                self.fetch_modrm(bus);
                let value = self.pop(bus);
                self.put_rm16(bus, value);
                self.ckm(t::POP_R16, t::POP_M16, 21, 21);
            }
            0x90 => self.ck(t::NOP, 3),
            0x91..=0x97 => {
                let r = usize::from(op & 7);
                self.regs.swap(AX, r);
                self.ck(t::XCHG_AR16, 3);
            }
            0x98 => {
                let ah = if self.al() & 0x80 != 0 { 0xff } else { 0 };
                self.set_ah(ah);
                self.ck(t::CBW, 2);
            }
            0x99 => {
                self.regs[DX] = if self.regs[AX] & 0x8000 != 0 {
                    0xffff
                } else {
                    0
                };
                self.ck(t::CWD, 4);
            }
            0x9a => {
                let offset = self.fetch16(bus);
                let segment = self.fetch16(bus);
                let cs = self.sregs[CS];
                self.push(bus, cs);
                let ip = self.ip;
                self.push(bus, ip);
                self.ip = offset;
                self.sregs[CS] = segment;
                self.change_pc();
                self.ck(t::CALL_FAR, 29);
            }
            0x9b => self.ck(t::WAIT, 5),
            0x9c => {
                let flags = self.compress_flags();
                self.push(bus, flags);
                self.ck(t::PUSHF, 12);
            }
            0x9d => self.popf(bus),
            0x9e => {
                let flags = (self.compress_flags() & 0xff00) | u16::from(self.ah() & 0xd5);
                self.expand_flags(flags);
                self.ck(t::SAHF, 3);
            }
            0x9f => {
                self.set_ah(self.compress_flags() as u8);
                self.ck(t::LAHF, 3);
            }
            0xa0 => {
                let offset = self.fetch16(bus);
                let value = self.read8(bus, DS, offset);
                self.set_al(value);
                self.ck(t::MOV_AM8, 10);
            }
            0xa1 => {
                let offset = self.fetch16(bus);
                self.regs[AX] = self.read16(bus, DS, offset);
                self.ck(t::MOV_AM16, 14);
            }
            0xa2 => {
                let offset = self.fetch16(bus);
                let value = self.al();
                self.write8(bus, DS, offset, value);
                self.ck(t::MOV_MA8, 9);
            }
            0xa3 => {
                let offset = self.fetch16(bus);
                let value = self.regs[AX];
                self.write16(bus, DS, offset, value);
                self.ck(t::MOV_MA16, 13);
            }
            0xa4..=0xa7 | 0xaa..=0xaf => self.string_op(bus, op),
            0xa8 => {
                let src = self.fetch8(bus);
                self.logic8(u32::from(self.al() & src));
                self.ck(t::ALU_RI8, 4);
            }
            0xa9 => {
                let src = self.fetch16(bus);
                self.logic16(u32::from(self.regs[AX] & src));
                self.ck(t::ALU_RI16, 4);
            }
            0xb0..=0xb7 => {
                let value = self.fetch8(bus);
                self.set_r8(op & 7, value);
                self.ck(t::MOV_RI8, 4);
            }
            0xb8..=0xbf => {
                self.regs[usize::from(op & 7)] = self.fetch16(bus);
                self.ck(t::MOV_RI16, 4);
            }
            0xc0 | 0xc1 if NEC => {
                self.fetch_modrm(bus);
                let word = op & 1 != 0;
                let value = if word {
                    u32::from(self.get_rm16(bus))
                } else {
                    u32::from(self.get_rm8(bus))
                };
                let count = self.fetch8(bus);
                self.ckm(0, 0, 7, if word { 27 } else { 19 });
                if count != 0 {
                    self.nec_shift(bus, value, count, word, false);
                }
            }
            0xc0 | 0xc2 => {
                let count = self.fetch16(bus);
                self.ip = self.pop(bus);
                self.regs[SP] = self.regs[SP].wrapping_add(count);
                self.change_pc();
                self.ck(t::RET_NEAR_IMM, 24);
            }
            0xc1 | 0xc3 => {
                self.ip = self.pop(bus);
                self.change_pc();
                self.ck(t::RET_NEAR, 19);
            }
            0xc4 | 0xc5 => {
                self.fetch_modrm(bus);
                let offset = self.get_rm16(bus);
                self.regs[usize::from(self.reg_field())] = offset;
                let segment = self.next_rm16(bus);
                self.sregs[if op == 0xc4 { ES } else { DS }] = segment;
                self.ck(t::LOAD_PTR, 26);
            }
            0xc6 => {
                self.fetch_modrm(bus);
                if self.modrm >= 0xc0 {
                    let value = self.fetch8(bus);
                    self.set_r8(self.modrm & 7, value);
                } else {
                    let address = self.effective_address(bus);
                    let value = self.fetch8(bus);
                    bus.write(address, value);
                }
                self.ckm(t::MOV_RI8, t::MOV_MI8, 4, 11);
            }
            0xc7 => {
                self.fetch_modrm(bus);
                if self.modrm >= 0xc0 {
                    self.regs[usize::from(self.modrm & 7)] = self.fetch16(bus);
                } else {
                    let address = self.effective_address(bus);
                    let value = self.fetch16(bus);
                    bus.write_word(address, value);
                }
                self.ckm(t::MOV_RI16, t::MOV_MI16, 4, 15);
            }
            0xc8 if NEC => self.enter(bus),
            0xc9 if NEC => {
                self.regs[SP] = self.regs[BP];
                self.regs[BP] = self.pop(bus);
                self.clk(8);
            }
            0xc8 | 0xca => {
                let count = self.fetch16(bus);
                self.ip = self.pop(bus);
                self.sregs[CS] = self.pop(bus);
                self.regs[SP] = self.regs[SP].wrapping_add(count);
                self.change_pc();
                self.ck(t::RET_FAR_IMM, 32);
            }
            0xc9 | 0xcb => {
                self.ip = self.pop(bus);
                self.sregs[CS] = self.pop(bus);
                self.change_pc();
                self.ck(t::RET_FAR, 29);
            }
            0xcc => {
                self.interrupt(bus, Some(3));
                self.ck(t::INT3, 50);
            }
            0xcd => {
                let number = self.fetch8(bus);
                self.interrupt(bus, Some(number));
                self.ck(t::INT_IMM, 50);
            }
            0xce => {
                if self.of() {
                    self.interrupt(bus, Some(4));
                    self.ck(t::INTO_T, 52);
                } else {
                    self.ck(t::INTO_NT, 3);
                }
            }
            0xcf => {
                self.ip = self.pop(bus);
                self.sregs[CS] = self.pop(bus);
                self.popf(bus);
                self.change_pc();
                self.ck(t::IRET, 39);
            }
            0xd0..=0xd3 => {
                self.fetch_modrm(bus);
                let word = op & 1 != 0;
                let value = if word {
                    u32::from(self.get_rm16(bus))
                } else {
                    u32::from(self.get_rm8(bus))
                };
                let by_cl = op & 2 != 0;
                if NEC {
                    let count = if by_cl { self.r8(1) } else { 1 };
                    let mem = match (by_cl, word) {
                        (false, false) => 16,
                        (false, true) => 24,
                        (true, false) => 19,
                        (true, true) => 27,
                    };
                    self.ckm(0, 0, if by_cl { 7 } else { 6 }, mem);
                    if count != 0 {
                        self.nec_shift(bus, value, count, word, !by_cl);
                    }
                } else {
                    self.i86_shift(bus, value, word, by_cl);
                }
            }
            0xd4 => {
                let base = self.fetch8(bus);
                let al = self.al();
                match (al.checked_div(base), al.checked_rem(base)) {
                    (Some(quotient), Some(remainder)) => {
                        self.set_ah(quotient);
                        self.set_al(remainder);
                        self.set_szp8(u32::from(remainder));
                    }
                    // The V20 does not trap: real ones leave this.
                    _ if NEC => {
                        self.set_ah(0xff);
                        self.set_szp8(u32::from(al));
                    }
                    _ => self.interrupt(bus, Some(0)),
                }
                self.ck(t::AAM, 15);
            }
            0xd5 => {
                let base = self.fetch8(bus);
                let base = if NEC { 10 } else { base };
                let al = self.ah().wrapping_mul(base).wrapping_add(self.al());
                self.set_al(al);
                self.set_ah(0);
                self.set_szp8(u32::from(al));
                self.ck(t::AAD, 7);
            }
            0xd6 if !NEC => {
                self.set_al(if self.cf() { 0xff } else { 0 });
                self.ck(t::ALU_RR8, 3);
            }
            // On the V20 0xD6 does the same.
            0xd6 | 0xd7 => {
                let offset = self.regs[BX].wrapping_add(u16::from(self.al()));
                let value = self.read8(bus, DS, offset);
                self.set_al(value);
                self.ck(t::XLAT, 9);
            }
            0xd8..=0xdf => {
                // An 8087 escape: its operand addressed (the V20 reads it), nothing done.
                self.fetch_modrm(bus);
                if NEC {
                    self.get_rm8(bus);
                } else if self.modrm < 0xc0 {
                    self.effective_address(bus);
                }
                self.ck(t::NOP, 2);
            }
            0xe0 => {
                let disp = self.fetch8(bus) as i8 as u16;
                self.regs[CX] = self.regs[CX].wrapping_sub(1);
                if !self.zf() && self.regs[CX] != 0 {
                    self.ip = self.ip.wrapping_add(disp);
                    self.ck(t::LOOP_T, 14);
                } else {
                    self.ck(t::LOOP_NT, 5);
                }
            }
            0xe1 => {
                let disp = self.fetch8(bus) as i8 as u16;
                self.regs[CX] = self.regs[CX].wrapping_sub(1);
                if self.zf() && self.regs[CX] != 0 {
                    self.ip = self.ip.wrapping_add(disp);
                    self.ck(t::LOOPE_T, 14);
                } else {
                    self.ck(t::LOOPE_NT, 5);
                }
            }
            0xe2 => {
                let disp = self.fetch8(bus) as i8 as u16;
                self.regs[CX] = self.regs[CX].wrapping_sub(1);
                if self.regs[CX] != 0 {
                    self.ip = self.ip.wrapping_add(disp);
                    self.ck(t::LOOP_T, 13);
                } else {
                    self.ck(t::LOOP_NT, 5);
                }
            }
            0xe3 => {
                let disp = self.fetch8(bus) as i8 as u16;
                if self.regs[CX] == 0 {
                    self.ip = self.ip.wrapping_add(disp);
                    self.ck(t::JCXZ_T, 13);
                } else {
                    self.ck(t::JCXZ_NT, 5);
                }
            }
            0xe4 => {
                let port = u16::from(self.fetch8(bus));
                let value = bus.input(port);
                self.set_al(value);
                self.ck(t::IN_IMM8, 9);
            }
            0xe5 => {
                let port = u16::from(self.fetch8(bus));
                self.regs[AX] = bus.input_word(port);
                self.ck(t::IN_IMM16, 13);
            }
            0xe6 => {
                let port = u16::from(self.fetch8(bus));
                bus.output(port, self.al());
                self.ck(t::OUT_IMM8, 8);
            }
            0xe7 => {
                let port = u16::from(self.fetch8(bus));
                bus.output_word(port, self.regs[AX]);
                self.ck(t::OUT_IMM16, 12);
            }
            0xe8 => {
                let disp = self.fetch16(bus);
                let ip = self.ip;
                self.push(bus, ip);
                self.ip = ip.wrapping_add(disp);
                self.change_pc();
                self.ck(t::CALL_NEAR, 24);
            }
            0xe9 => {
                let disp = self.fetch16(bus);
                self.ip = self.ip.wrapping_add(disp);
                self.change_pc();
                self.ck(t::JMP_NEAR, 15);
            }
            0xea => {
                let offset = self.fetch16(bus);
                let segment = self.fetch16(bus);
                self.sregs[CS] = segment;
                self.ip = offset;
                self.change_pc();
                self.ck(t::JMP_FAR, 27);
            }
            0xeb => {
                // The V20 keeps its queue (as MAME's does).
                let disp = self.fetch8(bus) as i8 as u16;
                self.ip = self.ip.wrapping_add(disp);
                self.ck(t::JMP_SHORT, 12);
            }
            0xec => {
                let value = bus.input(self.regs[DX]);
                self.set_al(value);
                self.ck(t::IN_DX8, 8);
            }
            0xed => {
                self.regs[AX] = bus.input_word(self.regs[DX]);
                self.ck(t::IN_DX16, 12);
            }
            0xee => {
                bus.output(self.regs[DX], self.al());
                self.ck(t::OUT_DX8, 8);
            }
            0xef => {
                bus.output_word(self.regs[DX], self.regs[AX]);
                self.ck(t::OUT_DX16, 12);
            }
            0xf0 => {
                self.no_interrupt = 1;
                self.ck(t::NOP, 2);
            }
            0xf1 => {
                if NEC {
                    self.clk(10);
                } else {
                    self.no_interrupt = 1;
                    self.clk(t::NOP);
                }
            }
            0xf2 | 0xf3 => self.rep(bus, op),
            0xf4 => self.halted = true,
            0xf5 => {
                self.carry = u32::from(!self.cf());
                self.ck(t::FLAG_OPS, 2);
            }
            0xf6 => self.group_f6(bus),
            0xf7 => self.group_f7(bus),
            0xf8 => {
                self.carry = 0;
                self.ck(t::FLAG_OPS, 2);
            }
            0xf9 => {
                self.carry = 1;
                self.ck(t::FLAG_OPS, 2);
            }
            0xfa => {
                self.iflag = false;
                self.ck(t::FLAG_OPS, 2);
            }
            0xfb => {
                self.iflag = true;
                if !NEC {
                    self.no_interrupt = 1;
                }
                self.ck(t::FLAG_OPS, 2);
            }
            0xfc => {
                self.direction = false;
                self.ck(t::FLAG_OPS, 2);
            }
            0xfd => {
                self.direction = true;
                self.ck(t::FLAG_OPS, 2);
            }
            0xfe => {
                self.fetch_modrm(bus);
                let value = self.get_rm8(bus);
                match self.reg_field() {
                    0 => {
                        let res = self.inc8(value);
                        self.put_back_rm8(bus, res);
                        self.ckm(t::INCDEC_R8, t::INCDEC_M8, 2, 16);
                    }
                    1 => {
                        let res = self.dec8(value);
                        self.put_back_rm8(bus, res);
                        self.ckm(t::INCDEC_R8, t::INCDEC_M8, 2, 16);
                    }
                    _ => {}
                }
            }
            0xff => self.group_ff(bus),
        }
    }

    fn popf<B: Bus>(&mut self, bus: &mut B) {
        let flags = self.pop(bus);
        self.expand_flags(flags | 0xf000);
        self.ck(t::POPF, 12);
    }

    fn group_ff<B: Bus>(&mut self, bus: &mut B) {
        self.fetch_modrm(bus);
        let value = self.get_rm16(bus);
        match self.reg_field() {
            0 => {
                let res = self.inc16(value);
                self.put_back_rm16(bus, res);
                self.ckm(t::INCDEC_R16, t::INCDEC_M16, 2, 24);
            }
            1 => {
                let res = self.dec16(value);
                self.put_back_rm16(bus, res);
                self.ckm(t::INCDEC_R16, t::INCDEC_M16, 2, 24);
            }
            2 => {
                let ip = self.ip;
                self.push(bus, ip);
                self.ip = value;
                self.change_pc();
                self.ckm(t::CALL_R16, t::CALL_M16, 16, 20);
            }
            3 => {
                let cs = self.sregs[CS];
                self.sregs[CS] = self.next_rm16(bus);
                self.push(bus, cs);
                let ip = self.ip;
                self.push(bus, ip);
                self.ip = value;
                self.change_pc();
                self.ckm(t::CALL_M32, t::CALL_M32, 16, 26);
            }
            4 => {
                self.ip = value;
                self.change_pc();
                self.ckm(t::JMP_R16, t::JMP_M16, 13, 13);
            }
            5 => {
                self.ip = value;
                self.sregs[CS] = self.next_rm16(bus);
                self.change_pc();
                self.ck(t::JMP_M32, 15);
            }
            // 6, and 7, which does the same.
            _ => {
                // SP is pushed as it is after the push.
                let value = if matches!(self.modrm, 0xf4 | 0xfc) {
                    self.regs[SP].wrapping_sub(2)
                } else {
                    value
                };
                self.push(bus, value);
                self.ckm(t::PUSH_R16, t::PUSH_M16, 4, 4);
            }
        }
    }
}
