//! The T-11's instructions.

use super::{
    BPT, Bus, C, Cpu, EMT, ILLEGAL, IOT, JUMP, MODIFY, MTPS, N, PC, READ, SOURCE, TIMEOUT, TRAP,
    TRAP_CYCLES, V, Z,
};

impl Cpu {
    pub(super) fn execute<B: Bus>(&mut self, bus: &mut B, op: u16) {
        let dmode = usize::from((op >> 3) & 7);
        match op >> 12 {
            0o00 => self.group0(bus, op),
            0o01 => {
                // MOV
                let (source, smode) = self.source_word(bus, op);
                self.clocks += SOURCE[smode] + MODIFY[dmode];
                self.set_nz_w(u32::from(source));
                self.store_word(bus, op, source);
            }
            0o02 | 0o03 => {
                // CMP, BIT
                let (source, smode) = self.source_word(bus, op);
                let (dest, _) = self.dest_word(bus, op);
                self.clocks += SOURCE[smode] + READ[dmode];
                let (s, d) = (u32::from(source), u32::from(dest));
                if op >> 12 == 0o02 {
                    self.set_nzvc_w(s, d, s.wrapping_sub(d));
                } else {
                    self.set_nz_w(s & d);
                }
            }
            0o04 | 0o05 | 0o06 | 0o16 => {
                // BIC, BIS, ADD, SUB
                let (source, smode) = self.source_word(bus, op);
                let (dest, at) = self.dest_word(bus, op);
                self.clocks += SOURCE[smode] + MODIFY[dmode];
                let (s, d) = (u32::from(source), u32::from(dest));
                let result = match op >> 12 {
                    0o04 => {
                        let r = d & !s;
                        self.set_nz_w(r);
                        r
                    }
                    0o05 => {
                        let r = d | s;
                        self.set_nz_w(r);
                        r
                    }
                    0o06 => {
                        let r = d + s;
                        self.set_nzvc_w(s, d, r);
                        r
                    }
                    _ => {
                        let r = d.wrapping_sub(s);
                        self.set_nzvc_w(s, d, r);
                        r
                    }
                };
                self.put_word(bus, op, at, result as u16);
            }
            0o07 => self.group7(bus, op),
            0o10 => self.group10(bus, op),
            0o11 => {
                // MOVB
                let (source, smode) = self.source_byte(bus, op);
                self.clocks += SOURCE[smode] + MODIFY[dmode];
                self.set_nz_b(u32::from(source));
                self.store_byte(bus, op, source as u8, true, true);
            }
            0o12 | 0o13 => {
                // CMPB, BITB
                let (source, smode) = self.source_byte(bus, op);
                let (dest, _) = self.dest_byte(bus, op);
                self.clocks += SOURCE[smode] + READ[dmode];
                let (s, d) = (u32::from(source), u32::from(dest));
                if op >> 12 == 0o12 {
                    self.set_nzvc_b(s, d, s.wrapping_sub(d));
                } else {
                    self.set_nz_b(s & d);
                }
            }
            0o14 | 0o15 => {
                // BICB, BISB
                let (source, smode) = self.source_byte(bus, op);
                let (dest, at) = self.dest_byte(bus, op);
                self.clocks += SOURCE[smode] + MODIFY[dmode];
                let (s, d) = (u32::from(source), u32::from(dest));
                let result = if op >> 12 == 0o14 { d & !s } else { d | s };
                self.set_nz_b(result);
                self.put_byte(bus, op, at, result as u16);
            }
            _ => self.illegal(bus, ILLEGAL),
        }
    }

    /// 000000 to 007777: the operate instructions, JMP, RTS, the condition codes, SWAB, the
    /// branches, JSR, the single-operand word instructions, MARK, SXT.
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn group0<B: Bus>(&mut self, bus: &mut B, op: u16) {
        let dmode = usize::from((op >> 3) & 7);
        match op >> 6 {
            0o000 => match op {
                0o000000 => {
                    // HALT
                    self.clocks += TRAP_CYCLES;
                    let psw = u16::from(self.psw);
                    self.push(bus, psw);
                    let pc = self.regs[PC];
                    self.push(bus, pc);
                    self.regs[PC] = self.start.wrapping_add(4);
                    self.psw = 0o340;
                }
                0o000001 => self.waiting = true,
                0o000002 => {
                    // RTI
                    self.clocks += 24;
                    self.regs[PC] = self.pop(bus);
                    self.psw = self.pop(bus) as u8;
                }
                0o000003 => self.illegal(bus, BPT),
                0o000004 => self.illegal(bus, IOT),
                0o000005 => {
                    bus.reset_devices();
                    self.clocks += 110;
                }
                0o000006 => {
                    // RTT
                    self.clocks += 33;
                    self.regs[PC] = self.pop(bus);
                    self.psw = self.pop(bus) as u8;
                }
                0o000007 => {
                    // MFPT: the T-11's processor type
                    self.regs[0] = (self.regs[0] & 0xff00) | 4;
                }
                _ => self.illegal(bus, ILLEGAL),
            },
            0o001 => {
                // JMP
                if dmode == 0 {
                    self.illegal(bus, TIMEOUT);
                } else {
                    self.clocks += JUMP[dmode];
                    let a = self.address(bus, (op >> 3) & 7, usize::from(op & 7), false);
                    self.regs[PC] = a;
                }
            }
            0o002 => match (op >> 3) & 7 {
                0 => {
                    // RTS
                    self.clocks += 21;
                    let r = usize::from(op & 7);
                    self.regs[PC] = self.regs[r];
                    self.regs[r] = self.pop(bus);
                }
                4 | 5 => {
                    // CCC
                    self.clocks += 18;
                    self.psw &= !(op as u8 & 15);
                }
                6 | 7 => {
                    // SCC
                    self.clocks += 18;
                    self.psw |= op as u8 & 15;
                }
                _ => self.illegal(bus, ILLEGAL),
            },
            0o003 => {
                // SWAB
                let (dest, at) = self.dest_word(bus, op);
                self.clocks += MODIFY[dmode];
                let result = dest.rotate_left(8);
                self.psw &= !(N | Z | V | C);
                self.set_nz_b(u32::from(result));
                self.put_word(bus, op, at, result);
            }
            0o004..=0o007 => self.branch(op, true),
            0o010..=0o013 => self.branch(op, self.psw & Z == 0),
            0o014..=0o017 => self.branch(op, self.psw & Z != 0),
            0o020..=0o023 => self.branch(op, !self.n_xor_v()),
            0o024..=0o027 => self.branch(op, self.n_xor_v()),
            0o030..=0o033 => self.branch(op, self.psw & Z == 0 && !self.n_xor_v()),
            0o034..=0o037 => self.branch(op, self.psw & Z != 0 || self.n_xor_v()),
            0o040..=0o047 => {
                // JSR
                if dmode == 0 {
                    self.illegal(bus, TIMEOUT);
                } else {
                    self.clocks += JUMP[dmode] + 12;
                    let a = self.address(bus, (op >> 3) & 7, usize::from(op & 7), false);
                    let r = usize::from((op >> 6) & 7);
                    let value = self.regs[r];
                    self.push(bus, value);
                    self.regs[r] = self.regs[PC];
                    self.regs[PC] = a;
                }
            }
            0o050..=0o063 => self.single_word(bus, op),
            0o067 => {
                // SXT
                self.clocks += MODIFY[dmode];
                self.psw &= !(Z | V);
                let result = if self.psw & N != 0 {
                    0xffff
                } else {
                    self.psw |= Z;
                    0
                };
                self.store_word(bus, op, result);
            }
            // MARK, and 0065 to 0066, 0070 to 0077: not the T-11's.
            _ => self.illegal(bus, ILLEGAL),
        }
    }

    #[inline(always)]
    fn n_xor_v(&self) -> bool {
        ((self.psw >> 2) ^ self.psw) & V != 0
    }

    /// CLR, COM, INC, DEC, NEG, ADC, SBC, TST, ROR, ROL, ASR, ASL on a word.
    fn single_word<B: Bus>(&mut self, bus: &mut B, op: u16) {
        let dmode = usize::from((op >> 3) & 7);
        let operation = (op >> 6) & 0o77;
        if operation == 0o50 {
            // CLR
            self.clocks += MODIFY[dmode];
            self.psw = (self.psw & !(N | V | C)) | Z;
            self.store_word(bus, op, 0);
            return;
        }
        let (dest, at) = self.dest_word(bus, op);
        let d = u32::from(dest);
        let result = match operation {
            0o51 => {
                let r = !d & 0xffff;
                self.set_nz_w(r);
                self.psw |= C;
                r
            }
            0o52 => {
                let r = d + 1;
                self.set_nz_w(r);
                if dest == 0x7fff {
                    self.psw |= V;
                }
                r
            }
            0o53 => {
                let r = d.wrapping_sub(1);
                self.set_nz_w(r);
                if dest == 0x8000 {
                    self.psw |= V;
                }
                r
            }
            0o54 => {
                let r = 0u32.wrapping_sub(d);
                self.psw &= !C;
                self.set_nz_w(r);
                if dest == 0x8000 {
                    self.psw |= V;
                }
                if r & 0xffff != 0 {
                    self.psw |= C;
                }
                r
            }
            0o55 | 0o56 => {
                let s = self.c();
                let r = if operation == 0o55 {
                    d + s
                } else {
                    d.wrapping_sub(s)
                };
                self.set_nzvc_w(s, d, r);
                r
            }
            0o57 => {
                self.clocks += READ[dmode];
                self.psw &= !C;
                self.set_nz_w(d);
                return;
            }
            0o60 => {
                let r = (d >> 1) | (self.c() << 15);
                self.shifted_w(r, d & 1)
            }
            0o61 => {
                let r = (d << 1) | self.c();
                self.shifted_w(r, (d >> 15) & 1)
            }
            0o62 => {
                let r = (d >> 1) | (d & 0x8000);
                self.shifted_w(r, d & 1)
            }
            _ => {
                let r = d << 1;
                self.shifted_w(r, (d >> 15) & 1)
            }
        };
        self.clocks += MODIFY[dmode];
        self.put_word(bus, op, at, result as u16);
    }

    /// The flags of a shift or rotation: N and Z of the result, C the bit shifted out, V as N
    /// xor C.
    #[inline(always)]
    fn shifted_w(&mut self, result: u32, carry: u32) -> u32 {
        self.psw &= !C;
        self.set_nz_w(result);
        self.psw |= carry as u8;
        self.set_v_from_nc();
        result
    }

    #[inline(always)]
    fn shifted_b(&mut self, result: u32, carry: u32) -> u32 {
        self.psw &= !C;
        self.set_nz_b(result);
        self.psw |= carry as u8;
        self.set_v_from_nc();
        result
    }

    /// 070000 to 077777: XOR and SOB (MUL, DIV, ASH, ASHC are not the T-11's).
    fn group7<B: Bus>(&mut self, bus: &mut B, op: u16) {
        match (op >> 9) & 7 {
            4 => {
                // XOR
                let dmode = usize::from((op >> 3) & 7);
                let source = u32::from(self.regs[usize::from((op >> 6) & 7)]);
                let (dest, at) = self.dest_word(bus, op);
                self.clocks += MODIFY[dmode];
                let result = u32::from(dest) ^ source;
                self.set_nz_w(result);
                self.put_word(bus, op, at, result as u16);
            }
            7 => {
                // SOB
                self.clocks += 18;
                let r = usize::from((op >> 6) & 7);
                self.regs[r] = self.regs[r].wrapping_sub(1);
                if self.regs[r] != 0 {
                    self.regs[PC] = self.regs[PC].wrapping_sub(2 * (op & 0o77));
                }
            }
            _ => self.illegal(bus, ILLEGAL),
        }
    }

    /// 100000 to 107777: the other branches, EMT, TRAP, the single-operand byte instructions,
    /// MTPS, MFPS.
    fn group10<B: Bus>(&mut self, bus: &mut B, op: u16) {
        let dmode = usize::from((op >> 3) & 7);
        match (op >> 6) & 0o77 {
            0o00..=0o03 => self.branch(op, self.psw & N == 0),
            0o04..=0o07 => self.branch(op, self.psw & N != 0),
            0o10..=0o13 => self.branch(op, self.psw & (C | Z) == 0),
            0o14..=0o17 => self.branch(op, self.psw & (C | Z) != 0),
            0o20..=0o23 => self.branch(op, self.psw & V == 0),
            0o24..=0o27 => self.branch(op, self.psw & V != 0),
            0o30..=0o33 => self.branch(op, self.psw & C == 0),
            0o34..=0o37 => self.branch(op, self.psw & C != 0),
            0o40..=0o43 => self.illegal(bus, EMT),
            0o44..=0o47 => self.illegal(bus, TRAP),
            0o50 => {
                // CLRB
                self.clocks += MODIFY[dmode];
                self.psw = (self.psw & !(N | V | C)) | Z;
                self.store_byte(bus, op, 0, false, true);
            }
            0o51..=0o63 => self.single_byte(bus, op),
            0o64 => {
                // MTPS
                let (dest, _) = self.dest_byte(bus, op);
                self.clocks += MTPS[dmode];
                self.psw = (self.psw & !0xef) | (dest as u8 & 0xef);
            }
            0o67 => {
                // MFPS
                self.clocks += MODIFY[dmode];
                let psw = self.psw;
                self.set_nz_b(u32::from(psw));
                if dmode == 0 {
                    self.regs[usize::from(op & 7)] = psw as i8 as u16;
                } else {
                    self.store_byte(bus, op, psw, false, false);
                }
            }
            _ => self.illegal(bus, ILLEGAL),
        }
    }

    /// COMB, INCB, DECB, NEGB, ADCB, SBCB, TSTB, RORB, ROLB, ASRB, ASLB.
    fn single_byte<B: Bus>(&mut self, bus: &mut B, op: u16) {
        let dmode = usize::from((op >> 3) & 7);
        let operation = (op >> 6) & 0o77;
        let (dest, at) = self.dest_byte(bus, op);
        let d = u32::from(dest);
        let result = match operation {
            0o51 => {
                let r = !d & 0xff;
                self.set_nz_b(r);
                self.psw |= C;
                r
            }
            0o52 => {
                let r = d + 1;
                self.set_nz_b(r);
                if dest == 0x7f {
                    self.psw |= V;
                }
                r
            }
            0o53 => {
                let r = d.wrapping_sub(1);
                self.set_nz_b(r);
                if dest == 0x80 {
                    self.psw |= V;
                }
                r
            }
            0o54 => {
                let r = 0u32.wrapping_sub(d);
                self.psw &= !C;
                self.set_nz_b(r);
                if dest == 0x80 {
                    self.psw |= V;
                }
                if r != 0 {
                    self.psw |= C;
                }
                r
            }
            0o55 | 0o56 => {
                let s = self.c();
                let r = if operation == 0o55 {
                    d + s
                } else {
                    d.wrapping_sub(s)
                };
                self.set_nzvc_b(s, d, r);
                r
            }
            0o57 => {
                self.clocks += READ[dmode];
                self.psw &= !C;
                self.set_nz_b(d);
                return;
            }
            0o60 => {
                let r = (d >> 1) | (self.c() << 7);
                self.shifted_b(r, d & 1)
            }
            0o61 => {
                let r = (d << 1) | self.c();
                self.shifted_b(r, (d >> 7) & 1)
            }
            0o62 => {
                let r = (d >> 1) | (d & 0x80);
                self.shifted_b(r, d & 1)
            }
            _ => {
                let r = d << 1;
                self.shifted_b(r, (d >> 7) & 1)
            }
        };
        self.clocks += MODIFY[dmode];
        self.put_byte(bus, op, at, result as u16);
    }
}
