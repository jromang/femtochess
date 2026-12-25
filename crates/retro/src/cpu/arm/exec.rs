//! The ARM's instructions.

use super::{C, Core, N, PC, Port, ROM, V, Z, word};
use crate::cpu::Halt;

impl<P: Port> Core<P> {
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(super) fn step(&mut self) -> Result<u32, Halt> {
        let pc = self.regs.pc;
        let rom = pc >= ROM || self.mapped(pc) || self.prefetched.is_some();
        let k = if rom { self.wait } else { 1 };
        let w = if let Some(w) = self.prefetched.take() {
            w
        } else if rom && (pc & !ROM) < 0x40000 {
            word(&self.rom, pc & !ROM)
        } else if pc < self.ram.len() as u32 {
            word(&self.ram, pc)
        } else {
            return Err(Halt::Crashed);
        };
        let mut next = (pc + 4) & PC;
        if !self.regs.condition(w >> 28) {
            self.regs.pc = next;
            return Ok(k);
        }
        let rn = (w >> 16 & 15) as usize;
        let rd = (w >> 12 & 15) as usize;
        let base = if rn == 15 {
            (pc + 8) & PC
        } else {
            self.regs.r[rn]
        };
        let l = w & 0x100000 != 0;
        let mut cycles = 1;
        let mut extra = 0;
        match w >> 25 & 7 {
            0 if w & 0x0fc0_00f0 == 0x90 => {
                let x = self.regs.reg((w & 15) as usize, 8);
                let y = self.regs.reg((w >> 8 & 15) as usize, 8);
                let acc = if w & 0x200000 != 0 {
                    self.regs.r[rd]
                } else {
                    0
                };
                let v = x.wrapping_mul(y).wrapping_add(acc);
                self.regs.r[rn] = v;
                if l {
                    self.flags(v, self.regs.r[15] & C != 0, self.regs.r[15] & V != 0);
                }
                cycles = 1 + (32 - y.leading_zeros()).div_ceil(2).max(1);
            }
            0 | 1 => {
                let op = w >> 21 & 15;
                let (b, shift) = self.regs.operand(w);
                let mut carry = shift;
                let mut overflow = self.regs.r[15] & V != 0;
                let cin = (self.regs.r[15] >> 29) & 1;
                if w & 0x02000010 == 16 {
                    cycles += 1;
                }
                let a = if rn == 15 && cycles == 2 {
                    (pc + 12) & PC
                } else {
                    base
                };
                let v = match op {
                    0 | 8 => a & b,
                    1 | 9 => a ^ b,
                    12 => a | b,
                    13 => b,
                    14 => a & !b,
                    15 => !b,
                    _ => {
                        let (x, y) = match op {
                            2 | 6 | 10 => (a, !b),
                            3 | 7 => (b, !a),
                            _ => (a, b),
                        };
                        let c = match op {
                            5..=7 => cin,
                            2 | 3 | 10 => 1,
                            _ => 0,
                        };
                        let sum = u64::from(x) + u64::from(y) + u64::from(c);
                        carry = sum >> 32 != 0;
                        overflow = (!(x ^ y) & (x ^ sum as u32) & N) != 0;
                        sum as u32
                    }
                };
                if l {
                    if rd == 15 {
                        self.regs.status(v);
                    } else {
                        self.flags(v, carry, overflow);
                    }
                }
                if !(8..=11).contains(&op) {
                    if rd == 15 {
                        next = v & PC;
                        cycles += 2;
                    } else {
                        self.regs.r[rd] = v;
                    }
                }
            }
            2 | 3 => {
                let off = if w & 0x02000000 == 0 {
                    w & 4095
                } else {
                    self.regs.operand(w & !0x02000000).0
                };
                let update = if w & 0x800000 != 0 {
                    base.wrapping_add(off)
                } else {
                    base.wrapping_sub(off)
                };
                let a = if w & 0x1000000 != 0 { update } else { base };
                let byte = w & 0x400000 != 0;
                let value = self.regs.reg(rd, 12);
                if w & 0x1000000 == 0 || w & 0x200000 != 0 {
                    self.regs.r[rn] = update;
                }
                if l {
                    let x = self.read(a, &mut extra).rotate_right((a & 3) * 8);
                    let x = if byte { x & 255 } else { x };
                    if rd == 15 {
                        next = x & PC;
                        cycles = 5;
                    } else {
                        self.regs.r[rd] = x;
                        cycles = 3;
                    }
                } else {
                    self.write(a, value, byte);
                    cycles = 2;
                }
            }
            4 => {
                let mut list = w & 65535;
                let count = list.count_ones();
                let up = w & 0x800000 != 0;
                let end = if up {
                    base.wrapping_add(count * 4)
                } else {
                    base.wrapping_sub(count * 4)
                };
                let mut a = if up { base } else { end };
                if up == (w & 0x1000000 != 0) {
                    a = a.wrapping_add(4);
                }
                let s = w & 0x400000 != 0;
                let user = s && !(l && list & 0x8000 != 0);
                cycles = count + 1 + u32::from(l);
                // LDM with PC and S can restore another bank. Write the
                // base back to the original bank before the switch.
                let writeback = w & 0x200000 != 0;
                if l && writeback && list >> rn & 1 == 0 {
                    self.regs.r[rn] = end;
                }
                while list != 0 {
                    let i = list.trailing_zeros() as usize;
                    list &= list - 1;
                    let bank = user
                        && (8..15).contains(&i)
                        && (self.regs.r[15] & 3 == 1 || i >= 13 && self.regs.r[15] & 3 != 0);
                    if l {
                        let x = self.read(a, &mut extra);
                        if i == 15 {
                            next = x & PC;
                            cycles += 2;
                            if s {
                                self.regs.status(x);
                            }
                        } else if bank {
                            self.regs.banks[0][i - 8] = x;
                        } else {
                            self.regs.r[i] = x;
                        }
                    } else {
                        let x = if bank {
                            self.regs.banks[0][i - 8]
                        } else {
                            self.regs.reg(i, 12)
                        };
                        self.write(a, x, false);
                    }
                    a = a.wrapping_add(4);
                }
                if writeback && !l {
                    self.regs.r[rn] = end;
                }
            }
            5 => {
                if w & 0x1000000 != 0 {
                    self.regs.r[14] = next | self.regs.r[15];
                }
                next = (pc + 8).wrapping_add(w << 2) & PC;
                cycles = 3;
            }
            7 if w & 0x1000000 != 0 => {
                self.regs.exception(8, 0x0800_0003);
                return Ok(3 * k);
            }
            _ => return Err(Halt::Crashed),
        }
        self.regs.pc = next;
        Ok(cycles * k + if rom { 0 } else { extra })
    }
    pub(super) fn flags(&mut self, v: u32, c: bool, overflow: bool) {
        self.regs.r[15] = self.regs.r[15] & 0x0fff_ffff
            | v & N
            | if v == 0 { Z } else { 0 }
            | if c { C } else { 0 }
            | if overflow { V } else { 0 }
    }
}
