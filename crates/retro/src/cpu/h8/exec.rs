//! The H8/300's instructions.

use super::{Board, Cpu};
use crate::cpu::Halt;
use crate::cpu::h8_flags::{self, C, H, N, V, Z};

// LLVM lowers a sparse opcode match to a long sequence of range
// checks on RV32. Classify the first byte once at compile time.
#[derive(Clone, Copy)]
pub(in crate::cpu) enum Op {
    Direct,
    Branch,
    Memory,
    ByteMove,
    ArithmeticImm,
    LogicImm,
    Nop,
    Sleep,
    Stc,
    Ccr,
    ArithmeticByte,
    ArithmeticWord,
    IncDec,
    AddsSubs,
    Logic,
    Unary,
    MoveWord,
    Decimal,
    Shift,
    Multiply,
    Divide,
    Return,
    Jump,
    TestBit,
    Bit,
    Eepmov,
    MemoryBit,
    Invalid,
}
pub(in crate::cpu) const DECODE: [Op; 256] = {
    use Op::{
        AddsSubs, ArithmeticByte, ArithmeticImm, ArithmeticWord, Bit, Branch, ByteMove, Ccr,
        Decimal, Direct, Divide, Eepmov, IncDec, Invalid, Jump, Logic, LogicImm, Memory, MemoryBit,
        MoveWord, Multiply, Nop, Return, Shift, Sleep, Stc, TestBit, Unary,
    };
    let mut table = [Invalid; 256];
    let mut i = 0;
    while i < 256 {
        table[i] = match i as u8 {
            0x20..=0x3f => Direct,
            0x40..=0x4f => Branch,
            0x68 | 0x6e => ByteMove,
            0x69..=0x6d | 0x6f => Memory,
            0x80..=0xbf => ArithmeticImm,
            0xc0..=0xff => LogicImm,
            0 => Nop,
            1 => Sleep,
            2 => Stc,
            3..=7 => Ccr,
            0x08 | 0x0e | 0x18 | 0x1c | 0x1e => ArithmeticByte,
            0x09 | 0x19 | 0x1d => ArithmeticWord,
            0x0a | 0x1a => IncDec,
            0x0b | 0x1b => AddsSubs,
            0x0c | 0x14..=0x16 => Logic,
            0x17 => Unary,
            0x0d | 0x79 => MoveWord,
            0x0f | 0x1f => Decimal,
            0x10..=0x13 => Shift,
            0x50 => Multiply,
            0x51 => Divide,
            0x54 | 0x56 => Return,
            0x55 | 0x59..=0x5b | 0x5d..=0x5f => Jump,
            0x63 | 0x73 => TestBit,
            0x60..=0x62 | 0x67 | 0x70..=0x72 | 0x74..=0x77 => Bit,
            0x7b => Eepmov,
            0x7c..=0x7f => MemoryBit,
            _ => Invalid,
        };
        i += 1;
    }
    table
};

impl Cpu {
    // 0..7 name the high halves of R0..R7 and 8..15 the low halves.
    pub(super) fn byte(&self, n: u8) -> u8 {
        let r = self.r[(n & 7) as usize];
        if n & 8 == 0 { (r >> 8) as u8 } else { r as u8 }
    }
    fn put(&mut self, n: u8, x: u8) {
        let r = &mut self.r[(n & 7) as usize];
        *r = if n & 8 == 0 {
            *r & 255 | u16::from(x) << 8
        } else {
            *r & 0xff00 | u16::from(x)
        }
    }
    fn flag(&mut self, mask: u8, on: bool) {
        self.ccr = if on {
            self.ccr | mask
        } else {
            self.ccr & !mask
        }
    }
    fn nz(&mut self, x: u16, word: bool) {
        let negative = (x >> if word { 12 } else { 4 }) as u8 & N;
        self.ccr = self.ccr & !(N | Z | V) | negative | (u8::from(x == 0) << 2);
    }
    #[inline(always)]
    pub(super) fn arithmetic(
        &mut self,
        x: u16,
        y: u16,
        word: bool,
        sub: bool,
        extend: bool,
    ) -> u16 {
        let sign = if word { 0x8000 } else { 0x80 };
        let carry = if extend { u32::from(self.ccr & C) } else { 0 };
        // In multi-byte addition or subtraction Z stays clear if any byte was nonzero.
        let sticky = extend && self.ccr & Z == 0;
        let rhs = u32::from(y) + carry;
        let raw = if sub {
            u32::from(x).wrapping_sub(rhs)
        } else {
            u32::from(x) + rhs
        };
        let result = raw as u16 & (sign | (sign - 1));
        // Combine the flag bits once. The carry into bit 4 (byte) or
        // bit 12 (word) is the XOR of both operands and the result there.
        let shift = if word { 15 } else { 7 };
        let overflow = (x ^ result) & (if sub { x ^ y } else { !(x ^ y) });
        self.ccr = self.ccr & !(H | N | Z | V | C)
            | (((x ^ y ^ result) >> (shift - 3)) as u8 & 1) << 5
            | ((result >> (shift - 3)) as u8 & N)
            | (u8::from(result == 0 && !sticky) << 2)
            | ((overflow >> (shift - 1)) as u8 & V)
            | ((raw >> (shift + 1)) as u8 & C);
        result
    }
    pub(super) fn condition(&self, op: u8) -> bool {
        h8_flags::condition(self.ccr, op)
    }
    fn bit(&mut self, op: u8, h: u8, x: u8) -> u8 {
        let index = if op <= 0x63 { self.byte(h) } else { h };
        h8_flags::bit(&mut self.ccr, op, h, index, x)
    }
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    #[inline(always)]
    pub(super) fn step(&mut self, b: &mut dyn Board) -> Result<u32, Halt> {
        let instruction = self.fetch(b);
        let op = (instruction >> 8) as u8;
        let n = instruction as u8;
        let h = n >> 4;
        let l = n & 15;
        let d = (l & 7) as usize;
        let s = (h & 7) as usize;
        let mut ticks = 2;
        use Op::{
            AddsSubs, ArithmeticByte, ArithmeticImm, ArithmeticWord, Bit, Branch, ByteMove, Ccr,
            Decimal, Direct, Divide, Eepmov, IncDec, Invalid, Jump, Logic, LogicImm, Memory,
            MemoryBit, MoveWord, Multiply, Nop, Return, Shift, Sleep, Stc, TestBit, Unary,
        };
        match DECODE[op as usize] {
            Direct => {
                let a = 0xff00 | u16::from(n);
                let v = if op < 0x30 {
                    let v = self.read(b, a);
                    self.put(op, v);
                    v
                } else {
                    let v = self.byte(op);
                    self.write(b, a, v);
                    v
                };
                self.nz(v.into(), false);
                return Ok(4);
            }
            Branch => {
                if self.condition(op) {
                    self.pc = self.pc.wrapping_add_signed(i16::from(n as i8));
                }
                return Ok(4);
            }
            // Register indirect MOV.B, with or without displacement, is
            // common in board scans. No predecrement or postincrement here.
            ByteMove => {
                let a = if op == 0x68 {
                    self.r[s]
                } else {
                    self.r[s].wrapping_add(self.fetch(b))
                };
                let v = if n & 128 == 0 {
                    let v = self.read(b, a);
                    self.put(l, v);
                    v
                } else {
                    let v = self.byte(l);
                    self.write(b, a, v);
                    v
                };
                self.nz(v.into(), false);
                return Ok(if op == 0x68 { 4 } else { 6 });
            }
            Memory => {
                let word = op & 1 != 0;
                let store = n & 128 != 0;
                let source = self.r[d];
                let x = self.byte(l);
                ticks = 4;
                let a = match op & 6 {
                    0 => self.r[s],
                    2 => {
                        ticks += 2;
                        self.fetch(b)
                    }
                    4 => {
                        ticks += 2;
                        let a = self.r[s];
                        let size = 1 + u16::from(word);
                        if store {
                            self.r[s] = a.wrapping_sub(size);
                            self.r[s]
                        } else {
                            self.r[s] = a.wrapping_add(size);
                            a
                        }
                    }
                    _ => {
                        ticks += 2;
                        self.r[s].wrapping_add(self.fetch(b))
                    }
                };
                let v = if store {
                    if word {
                        self.store(b, a, source);
                        source
                    } else {
                        self.write(b, a, x);
                        x.into()
                    }
                } else if word {
                    self.r[d] = self.word(b, a);
                    self.r[d]
                } else {
                    let v = self.read(b, a);
                    self.put(l, v);
                    v.into()
                };
                self.nz(v, word);
            }
            // ADD, ADDX, CMP, SUBX encode the destination in the opcode.
            ArithmeticImm => {
                let x = self.byte(op);
                let v = self.arithmetic(x.into(), n.into(), false, op & 32 != 0, op & 16 != 0);
                if op >> 4 != 10 {
                    self.put(op, v as u8);
                }
            }
            LogicImm => {
                let v = match op >> 4 {
                    12 => self.byte(op) | n,
                    13 => self.byte(op) ^ n,
                    14 => self.byte(op) & n,
                    _ => n,
                };
                self.nz(v.into(), false);
                self.put(op, v);
            }
            Nop => {
                if n != 0 {
                    return Err(Halt::Crashed);
                }
            }
            Sleep => {
                if n != 0x80 {
                    return Err(Halt::Crashed);
                }
                self.sleep = true;
                self.next = 0;
            }
            Stc => self.put(l, self.ccr),
            Ccr => {
                self.ccr = match op {
                    3 => self.byte(l),
                    4 => self.ccr | n,
                    5 => self.ccr ^ n,
                    6 => self.ccr & n,
                    _ => n,
                };
                self.defer = true;
                self.next = 0;
            }
            ArithmeticByte => {
                let v = self.arithmetic(
                    self.byte(l).into(),
                    self.byte(h).into(),
                    false,
                    op & 16 != 0,
                    op & 15 == 14,
                );
                if op != 0x1c {
                    self.put(l, v as u8);
                }
            }
            ArithmeticWord => {
                let v = self.arithmetic(self.r[d], self.r[s], true, op != 9, false);
                if op != 0x1d {
                    self.r[d] = v;
                }
            }
            IncDec => {
                let v = self.byte(l).wrapping_add(if op == 0xa { 1 } else { 255 });
                self.nz(v.into(), false);
                self.flag(V, v == if op == 0xa { 128 } else { 127 });
                self.put(l, v);
            }
            AddsSubs => {
                let delta = 1 + u16::from(n >> 7);
                self.r[d] = if op == 0xb {
                    self.r[d].wrapping_add(delta)
                } else {
                    self.r[d].wrapping_sub(delta)
                }
            }
            Logic => {
                let v = match op {
                    0xc => self.byte(h),
                    0x14 => self.byte(l) | self.byte(h),
                    0x15 => self.byte(l) ^ self.byte(h),
                    _ => self.byte(l) & self.byte(h),
                };
                self.nz(v.into(), false);
                self.put(l, v);
            }
            Unary => {
                let v = if h == 0 {
                    let v = !self.byte(l);
                    self.nz(v.into(), false);
                    u16::from(v)
                } else {
                    self.arithmetic(0, self.byte(l).into(), false, true, false)
                };
                self.put(l, v as u8);
            }
            MoveWord => {
                let v = if op == 0xd {
                    self.r[s]
                } else {
                    ticks = 4;
                    self.fetch(b)
                };
                self.nz(v, true);
                self.r[d] = v;
            }
            Decimal => {
                let x = self.byte(l);
                let sub = op == 31;
                let lo = self.ccr & H != 0 || (!sub && x & 15 > 9);
                let hi = self.ccr & C != 0 || (!sub && x > 0x99);
                let adjust = 6 * u8::from(lo) + 96 * u8::from(hi);
                let v = self.arithmetic(
                    x.into(),
                    if sub { adjust.wrapping_neg() } else { adjust }.into(),
                    false,
                    false,
                    false,
                );
                self.put(l, v as u8);
            }
            Shift => {
                let x = self.byte(l);
                let c = self.ccr & C;
                let v = match (op, h != 0) {
                    (0x10, _) => x << 1,
                    (0x11, false) => x >> 1,
                    (0x11, true) => ((x as i8) >> 1) as u8,
                    (0x12, true) => x.rotate_left(1),
                    (0x12, false) => x << 1 | c,
                    (_, true) => x.rotate_right(1),
                    _ => x >> 1 | c << 7,
                };
                self.nz(v.into(), false);
                self.flag(C, x & if op & 1 == 0 { 128 } else { 1 } != 0);
                self.flag(V, op == 0x10 && h != 0 && (v ^ x) & 128 != 0);
                self.put(l, v);
            }
            Multiply => {
                self.r[d] = (self.r[d] & 255) * u16::from(self.byte(h));
                ticks = 14;
            }
            Divide => {
                let y = self.byte(h);
                self.flag(N, y & 128 != 0);
                self.flag(Z, y == 0);
                if y != 0 {
                    let a = self.r[d];
                    self.r[d] = (a % u16::from(y)) << 8 | (a / u16::from(y)) & 255;
                }
                ticks = 14;
            }
            Return => {
                if n != 0x70 {
                    return Err(Halt::Crashed);
                }
                ticks = 8;
                if op == 0x56 {
                    self.ccr = (self.pop(b) >> 8) as u8;
                    self.next = 0;
                    ticks += 2;
                }
                self.pc = self.pop(b);
            }
            Jump => {
                ticks = 4;
                let a = match op {
                    0x55 => self.pc.wrapping_add_signed(i16::from(n as i8)),
                    0x59 | 0x5d => self.r[s],
                    0x5a | 0x5e => {
                        ticks += 2;
                        self.fetch(b)
                    }
                    _ => {
                        ticks += 4;
                        self.word(b, n.into())
                    }
                };
                if op & 4 != 0 {
                    self.push(b, self.pc);
                    ticks += 2;
                }
                self.pc = a;
            }
            TestBit => {
                let index = if op == 0x63 { self.byte(h) } else { h };
                self.flag(Z, self.byte(l) & (1 << (index & 7)) == 0);
            }
            Bit => {
                let v = self.bit(op, h, self.byte(l));
                self.put(l, v);
            }
            Eepmov => {
                if n != 0x5c || self.fetch(b) != 0x598f {
                    return Err(Halt::Crashed);
                }
                ticks = 4;
                while self.r[4] & 255 != 0 {
                    let v = self.read(b, self.r[5]);
                    self.write(b, self.r[6], v);
                    self.r[4] -= 1;
                    self.r[5] = self.r[5].wrapping_add(1);
                    self.r[6] = self.r[6].wrapping_add(1);
                    ticks += 4;
                }
            }
            MemoryBit => {
                let a = if op & 2 != 0 {
                    0xff00 | u16::from(n)
                } else {
                    self.r[s]
                };
                let [kind, arg] = self.fetch(b).to_be_bytes();
                let data = self.read(b, a);
                let v = self.bit(kind, arg >> 4, data);
                ticks = 6;
                if op & 1 != 0 {
                    self.write(b, a, v);
                    ticks += 2;
                }
            }
            Invalid => return Err(Halt::Crashed),
        }
        Ok(ticks)
    }
}
