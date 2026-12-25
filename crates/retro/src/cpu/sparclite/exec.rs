//! The SPARClite's instructions.

use super::{C, Core, ET, OSA_LOAD, PS, Port, RAM, ROM, S, SIZE, Z};
use crate::cpu::Halt;

impl<P: Port> Core<P> {
    pub(super) fn memory(&mut self, w: u32, op: u32, addr: u32, d: usize) -> Result<u32, Halt> {
        let asi = if op & 16 != 0 { (w >> 5) & 255 } else { 11 };
        let width = if op & 15 == 15 {
            4
        } else {
            match op & 3 {
                0 => 4,
                1 => 1,
                2 => 2,
                _ => 8,
            }
        };
        if addr & (width - 1) != 0 {
            return self.cpu.trap(7);
        }
        let shift = (3 - (addr & 3)) * 8;
        let mut clocks = if asi == 4 {
            OSA_LOAD
        } else if addr < RAM {
            4
        } else {
            2
        };
        match op & !16 {
            0..=3 | 9 | 10 => {
                let x = self.word(addr, asi)?;
                let v = match op & 15 {
                    1 => x >> shift & 255,
                    2 => x >> (shift - 8) & 65535,
                    9 => (x >> shift) as i8 as u32,
                    10 => (x >> (shift - 8)) as i16 as u32,
                    3 => {
                        self.cpu.regs[d | 1] = self.word(addr + 4, asi)?;
                        clocks += 1;
                        x
                    }
                    _ => x,
                };
                if d != 0 {
                    self.cpu.regs[d] = v;
                }
            }
            15 => {
                let old = self.word(addr, asi)?;
                self.store(addr, asi, self.cpu.regs[d])?;
                if d != 0 {
                    self.cpu.regs[d] = old;
                }
                clocks += 2;
            }
            4..=7 => {
                let x = self.cpu.regs[d];
                let v = match op & 3 {
                    1 => (self.word(addr, asi)? & !(255 << shift)) | ((x & 255) << shift),
                    2 => {
                        (self.word(addr, asi)? & !(65535 << (shift - 8)))
                            | ((x & 65535) << (shift - 8))
                    }
                    3 => {
                        self.store(addr + 4, asi, self.cpu.regs[d | 1])?;
                        clocks += 1;
                        x
                    }
                    _ => x,
                };
                self.store(addr, asi, v)?;
                clocks += 1;
            }
            _ => return Err(Halt::Crashed),
        }
        self.cpu.pc = self.cpu.npc;
        self.cpu.npc = self.cpu.npc.wrapping_add(4);
        Ok(clocks)
    }
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(super) fn step(&mut self) -> Result<u32, Halt> {
        let c = &mut self.cpu;
        let pc = c.pc;
        if pc & 3 != 0 {
            return c.trap(7);
        }
        let (w, extra) = if pc.wrapping_sub(RAM) < SIZE as u32 {
            (self.ram[((pc - RAM) / 4) as usize], 0)
        } else if pc < ROM as u32 {
            (self.rom[(pc / 4) as usize], 3)
        } else {
            return Err(Halt::Crashed);
        };
        let d = ((w >> 25) & 31) as usize;
        let mut next = c.npc.wrapping_add(4);
        let mut clocks = 1 + extra;
        match w >> 30 {
            0 => match w >> 22 & 7 {
                4 => {
                    if d != 0 {
                        c.regs[d] = w << 10;
                    }
                }
                2 => {
                    let take = c.condition(w >> 25);
                    if take {
                        next = pc.wrapping_add(((w << 10) as i32 >> 8) as u32);
                    }
                    if d & 16 != 0 && (!take || d & 15 == 8) {
                        c.pc = next;
                        c.npc = next.wrapping_add(4);
                        return Ok(clocks + 1);
                    }
                }
                _ => return Err(Halt::Crashed),
            },
            1 => {
                c.regs[15] = pc;
                next = pc.wrapping_add(w << 2);
            }
            _ => {
                let op = (w >> 19) & 63;
                let a = c.regs[(w as usize >> 14) & 31];
                let b = if w & 8192 != 0 {
                    ((w as i32) << 19 >> 19) as u32
                } else {
                    c.regs[w as usize & 31]
                };
                let sum = a.wrapping_add(b);
                if w >> 30 == 3 {
                    return self.memory(w, op, sum, d).map(|n| n + extra);
                }
                let mut carry = false;
                let mut overflow = false;
                let result = match op {
                    29 => {
                        let neg = c.condition(3);
                        let high = c.y >> 31 != 0;
                        let x = (c.y << 1) | (a >> 31);
                        let (r, out) = if neg {
                            x.overflowing_add(b)
                        } else {
                            let (v, borrow) = x.overflowing_sub(b);
                            (v, !borrow)
                        };
                        let minus = neg && !high || !out && (neg || !high);
                        c.flags(r, !minus, minus ^ (r >> 31 != 0));
                        if neg != high {
                            c.psr &= !Z;
                        }
                        c.y = r;
                        (a << 1) | u32::from(!minus)
                    }
                    0 | 8 | 16 | 24 => {
                        let x = u32::from(op & 8 != 0 && c.psr & C != 0);
                        let v = sum.wrapping_add(x);
                        carry = v < a || (v == a && x != 0);
                        overflow = (!(a ^ b) & (a ^ v)) >> 31 != 0;
                        v
                    }
                    4 | 12 | 20 | 28 => {
                        let x = u32::from(op & 8 != 0 && c.psr & C != 0);
                        let v = a.wrapping_sub(b).wrapping_sub(x);
                        carry = a < b || (a == b && x != 0);
                        overflow = ((a ^ b) & (a ^ v)) >> 31 != 0;
                        v
                    }
                    1 | 17 => a & b,
                    2 | 18 => a | b,
                    3 | 19 => a ^ b,
                    5 | 21 => a & !b,
                    6 | 22 => a | !b,
                    7 | 23 => !(a ^ b),
                    10 | 11 | 26 | 27 => {
                        let p = if op & 1 == 0 {
                            u64::from(a) * u64::from(b)
                        } else {
                            (i64::from(a as i32) * i64::from(b as i32)) as u64
                        };
                        c.y = (p >> 32) as u32;
                        clocks += if b <= 255 {
                            1
                        } else if b <= 65535 {
                            2
                        } else {
                            4
                        };
                        p as u32
                    }
                    36 => {
                        let x = (a >> 1) | u32::from(c.condition(3)) << 31;
                        let y = if c.y & 1 == 0 { 0 } else { b };
                        c.y = (a << 31) | (c.y >> 1);
                        let v = x.wrapping_add(y);
                        c.flags(v, v < x, (!(x ^ y) & (x ^ v)) >> 31 != 0);
                        v
                    }
                    44 => {
                        let v = a ^ ((b as i32 >> 1) as u32);
                        if v == 0 { 63 } else { v.leading_zeros() }
                    }
                    37 => a.wrapping_shl(b),
                    38 => a.wrapping_shr(b),
                    39 => (a as i32).wrapping_shr(b) as u32,
                    40 => c.y,
                    41 => c.psr,
                    42 => c.wim,
                    43 => c.tbr,
                    48 => {
                        c.y = a ^ b;
                        0
                    }
                    49 => {
                        let p = a ^ b;
                        c.rotate(p & 7);
                        c.psr = 0x02000000 | (p & 0x00f03fe7);
                        0
                    }
                    50 => {
                        c.wim = (a ^ b) & 255;
                        0
                    }
                    51 => {
                        c.tbr = (a ^ b) & !0xfff;
                        0
                    }
                    56 => {
                        next = sum;
                        clocks += 1;
                        pc
                    }
                    57 | 60 | 61 => {
                        let window = (if op == 60 {
                            c.psr.wrapping_sub(1)
                        } else {
                            c.psr + 1
                        }) & 7;
                        if c.wim & (1 << window) != 0 {
                            return c.trap(if op == 60 { 5 } else { 6 });
                        }
                        c.rotate(window);
                        if op == 57 {
                            next = sum;
                            c.psr = (c.psr & !S) | ((c.psr & PS) << 1) | ET;
                        }
                        sum
                    }
                    _ => return Err(Halt::Crashed),
                };
                if (16..32).contains(&op) && op != 29 {
                    c.flags(result, carry, overflow);
                }
                if d != 0 && !(48..=51).contains(&op) {
                    c.regs[d] = result;
                }
            }
        }
        c.pc = c.npc;
        c.npc = next;
        Ok(clocks)
    }
}
