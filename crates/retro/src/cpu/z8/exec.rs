//! The Z8's instructions.

use super::{Bus, C, Cpu, D, FLAGS, H, IMR, RP, S, V, Z};

impl Cpu {
    fn condition(&self, cc: u8) -> bool {
        let flags = self.r[FLAGS];
        let lt = (flags & S != 0) ^ (flags & V != 0);
        let value = match cc & 7 {
            0 => false,
            1 => lt,
            2 => lt || flags & Z != 0,
            3 => flags & (C | Z) != 0,
            4 => flags & V != 0,
            5 => flags & S != 0,
            6 => flags & Z != 0,
            _ => flags & C != 0,
        };
        value ^ (cc >= 8)
    }
    fn flags(&mut self, value: u8, overflow: bool) {
        self.r[FLAGS] = (self.r[FLAGS] & !(Z | S | V))
            | if value == 0 { Z } else { (value >> 2) & S }
            | if overflow { V } else { 0 };
    }
    fn carry(&mut self, on: bool) {
        self.r[FLAGS] = (self.r[FLAGS] & !C) | if on { C } else { 0 };
    }
    pub(super) fn alu(&mut self, op: u8, l: u8, r: u8) -> u8 {
        let v = match op {
            0..=3 | 10 => {
                let c = (op & 1) & (self.r[FLAGS] >> 7);
                let sub = op >= 2;
                let wide = if sub {
                    u16::from(l).wrapping_sub(u16::from(r) + u16::from(c))
                } else {
                    u16::from(l) + u16::from(r) + u16::from(c)
                };
                let v = wide as u8;
                self.carry(wide > 255);
                if op != 10 {
                    self.r[FLAGS] &= !(D | H);
                    if sub {
                        self.r[FLAGS] |= D;
                    }
                    if (l ^ r ^ v) & 16 != 0 {
                        self.r[FLAGS] |= H;
                    }
                }
                self.flags(v, ((l ^ v) & (l ^ if sub { r } else { !r }) & 128) != 0);
                return v;
            }
            4 => l | r,
            5 | 7 => l & r,
            6 => !l & r,
            11 => l ^ r,
            _ => unreachable!(),
        };
        self.flags(v, false);
        v
    }

    fn unary(&mut self, b: &mut impl Bus, op: u8, i: u8) -> u32 {
        // No read of the destination of POP or CLR (it may be a port).
        if op == 5 {
            let v = self.pop(b);
            self.write(b, i, v);
            return 10;
        }
        if op == 11 {
            self.write(b, i, 0);
            return 6;
        }
        if op == 8 || op == 10 {
            let w = self.pair(b, i);
            let v = if op == 8 {
                w.wrapping_sub(1)
            } else {
                w.wrapping_add(1)
            };
            self.set_pair(b, i, v);
            self.flags(
                ((v >> 8) as u8) | u8::from(v != 0),
                v == if op == 8 { 0x7fff } else { 0x8000 },
            );
            return 10;
        }
        let x = self.read(b, i);
        let c = self.r[FLAGS] >> 7;
        let v = match op {
            0 => x.wrapping_sub(1),
            2 => x.wrapping_add(1),
            1 | 9 => {
                self.carry(x & 128 != 0);
                (x << 1) | if op == 1 { c } else { x >> 7 }
            }
            4 => {
                let mut adjust = 0u16;
                if x & 15 > 9 || self.r[FLAGS] & H != 0 {
                    adjust += 6;
                }
                if x > 0x99 || c != 0 {
                    adjust += 0x60;
                }
                let v = if self.r[FLAGS] & D != 0 {
                    u16::from(x).wrapping_sub(adjust)
                } else {
                    u16::from(x) + adjust
                };
                self.carry(c != 0 || v > 255);
                v as u8
            }
            6 => !x,
            7 => {
                self.push(b, x);
                return 10;
            }
            12..=14 => {
                self.carry(x & 1 != 0);
                match op {
                    12 => x >> 1 | c << 7,
                    13 => x >> 1 | x & 128,
                    _ => x.rotate_right(1),
                }
            }
            15 => x.rotate_left(4),
            _ => unreachable!(),
        };
        let overflow = match op {
            0 => v == 0x7f,
            2 => v == 0x80,
            4 | 15 => self.r[FLAGS] & V != 0,
            6 | 13 => false,
            _ => (v ^ x) & 128 != 0,
        };
        self.write(b, i, v);
        self.flags(v, overflow);
        if matches!(op, 4 | 15) { 8 } else { 6 }
    }

    // Program reads see the on-chip ROM and the external cartridge.
    // The MSC has no writable program bus or separate data memory.
    fn transfer(&mut self, b: &mut impl Bus, op: u8) -> u32 {
        let pair = self.fetch(b);
        let i = self.reg(pair >> 4);
        let p = self.reg(pair);
        let addr = self.pair(b, p);
        let auto = op & 1 != 0;
        let dst = if auto { self.read(b, i) } else { i };
        if op & 0x10 == 0 {
            let v = if op & 0x40 != 0 {
                b.program(addr)
            } else {
                0xff
            };
            self.write(b, dst, v);
        } else {
            self.read(b, dst);
        }
        if auto {
            self.write(b, i, dst.wrapping_add(1));
            self.set_pair(b, p, addr.wrapping_add(1));
            18
        } else {
            12
        }
    }

    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(super) fn execute(&mut self, b: &mut impl Bus, op: u8) -> u32 {
        let hi = op >> 4;
        let lo = op & 15;
        let i = self.reg(hi);
        match op {
            0x30 | 0xd4 | 0xd6 => {
                let dst = if op == 0xd6 {
                    self.word(b)
                } else {
                    let p = self.fetch(b);
                    self.pair(b, self.direct(p))
                };
                if op != 0x30 {
                    self.push_pc(b);
                }
                self.pc = dst;
                if op == 0x30 { 8 } else { 20 }
            }
            0x31 => {
                self.r[RP] = self.fetch(b) & 0xf0;
                6
            }
            0x82 | 0x83 | 0x92 | 0x93 | 0xc2 | 0xc3 | 0xd2 | 0xd3 => self.transfer(b, op),
            0xc7 | 0xd7 => {
                let xy = self.fetch(b);
                let base = self.fetch(b);
                let addr = self.direct(base).wrapping_add(self.read(b, self.reg(xy)));
                let reg = self.reg(xy >> 4);
                let (dst, src) = if op == 0xc7 { (reg, addr) } else { (addr, reg) };
                let v = self.read(b, src);
                self.write(b, dst, v);
                10
            }
            0xf3 | 0xf5 => {
                let (dst, src) = if op == 0xf3 {
                    let xy = self.fetch(b);
                    (self.read(b, self.reg(xy >> 4)), self.reg(xy))
                } else {
                    let s = self.fetch(b);
                    let d = self.fetch(b);
                    (self.read(b, self.direct(d)), self.direct(s))
                };
                let v = self.read(b, src);
                self.write(b, dst, v);
                if op == 0xf3 { 6 } else { 10 }
            }
            0x8f => {
                self.r[IMR] &= 0x7f;
                6
            }
            0x9f => {
                self.initialized = true;
                self.r[IMR] |= 0x80;
                6
            }
            0xaf | 0xbf => {
                if op == 0xbf {
                    self.r[FLAGS] = self.pop(b);
                    self.r[IMR] |= 0x80;
                }
                self.pc = u16::from_be_bytes([self.pop(b), self.pop(b)]);
                if op == 0xbf { 16 } else { 14 }
            }
            0xcf => {
                self.carry(false);
                6
            }
            0xdf => {
                self.carry(true);
                6
            }
            0xef => {
                self.r[FLAGS] ^= C;
                6
            }
            0xff => 6,
            _ => match lo {
                0 | 1 => {
                    let a = self.fetch(b);
                    let mut dst = self.direct(a);
                    if lo == 1 {
                        dst = self.read(b, dst);
                    }
                    self.unary(b, hi, dst) + if op == 0x71 { 2 } else { 0 }
                }
                8 | 9 | 12 => {
                    let arg = self.fetch(b);
                    let j = self.direct(arg);
                    let (dst, v) = match lo {
                        8 => (i, self.read(b, j)),
                        9 => (j, self.read(b, i)),
                        _ => (i, arg),
                    };
                    self.write(b, dst, v);
                    6
                }
                10 | 11 | 13 => {
                    let arg = self.fetch(b);
                    let dst = if lo == 13 {
                        u16::from_be_bytes([arg, self.fetch(b)])
                    } else {
                        self.pc.wrapping_add_signed(i16::from(arg as i8))
                    };
                    let take = if lo == 10 {
                        let n = self.read(b, i).wrapping_sub(1);
                        self.write(b, i, n);
                        n != 0
                    } else {
                        self.condition(hi)
                    };
                    if take {
                        self.pc = dst;
                        12
                    } else {
                        10
                    }
                }
                14 => self.unary(b, 2, i),
                2..=7 if matches!(hi, 0..=7 | 10 | 11) || matches!(op, 0xe3..=0xe7) => {
                    let x = self.fetch(b);
                    let first = self.direct(x);
                    let (dst, src) = match lo {
                        2 | 3 => {
                            let mut reg = self.reg(x);
                            if lo == 3 {
                                reg = self.read(b, reg);
                            }
                            (self.reg(x >> 4), self.read(b, reg))
                        }
                        4 | 5 => {
                            let reg = if lo == 5 { self.read(b, first) } else { first };
                            let v = self.read(b, reg);
                            let d = self.fetch(b);
                            (self.direct(d), v)
                        }
                        _ => {
                            let reg = if lo == 7 { self.read(b, first) } else { first };
                            (reg, self.fetch(b))
                        }
                    };
                    let v = if hi == 14 {
                        src
                    } else {
                        let l = self.read(b, dst);
                        self.alu(hi, l, src)
                    };
                    if !matches!(hi, 6 | 7 | 10) {
                        self.write(b, dst, v);
                    }
                    if lo < 4 && hi != 0 { 6 } else { 10 }
                }
                _ => 0,
            },
        }
    }
}
