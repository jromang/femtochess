//! Z8601 execution for the Fidelity MSC. The board uses the internal stack,
//! program ROM, ports and internal timers (IRQ4/5). No external data RAM,
//! serial device or external interrupt sources are connected here.
//! References: Zilog Z8 CPU User Manual UM0016 and MAME src/devices/cpu/z8
//! (Curt Coder, AJR, BSD-3-Clause). Instruction times are CPU cycles. The
//! oscillator runs twice as fast.

pub(crate) trait Bus {
    fn program(&self, address: u16) -> u8;
    fn read_sensors(&self) -> u8;
    fn output(&mut self, port: u8, value: u8);
}

const C: u8 = 128;
const Z: u8 = 64;
const S: u8 = 32;
const V: u8 = 16;
const D: u8 = 8;
const H: u8 = 4;
const TMR: usize = 0xf1;
const T0: usize = 0xf4;
const PRE: usize = 0xf5;
const IRQ: usize = 0xfa;
const IMR: usize = 0xfb;
const FLAGS: usize = 0xfc;
const RP: usize = 0xfd;
const SP: usize = 0xff;

#[derive(Clone)]
pub(crate) struct Cpu {
    pc: u16,
    r: [u8; 256],
    clocks: u64,
    timer: [u32; 2],
    initialized: bool,
}

impl Cpu {
    pub(crate) fn new() -> Self {
        let mut r = [0; 256];
        r[3] = 0xf0;
        r[0xf6] = 0xff;
        r[0xf8] = 0x4d;
        Self {
            pc: 12,
            r,
            clocks: 0,
            timer: [0; 2],
            initialized: false,
        }
    }
    pub(crate) fn cycles(&self) -> u64 {
        self.clocks
    }

    // T0 and T1 have a divide-by-four stage, a 6-bit prescaler
    // and an 8-bit down counter. A zero load denotes the full range.
    fn divider(&self, t: usize) -> u32 {
        let p = self.r[PRE - 2 * t] >> 2;
        if p == 0 { 256 } else { 4 * u32::from(p) }
    }
    fn period(&self, t: usize) -> u32 {
        self.divider(t) * (1 + u32::from(self.r[T0 - 2 * t].wrapping_sub(1)))
    }
    fn advance(&mut self, n: u32) {
        self.clocks += u64::from(n) * 2;
        for t in 0..2 {
            let enable = 2 << (2 * t);
            if self.r[TMR] & enable == 0 || (t == 1 && self.r[PRE - 2] & 2 == 0) {
                continue;
            }
            if self.timer[t] > n {
                self.timer[t] -= n;
                continue;
            }
            if self.initialized {
                self.r[IRQ] |= 0x10 << t;
            }
            if self.r[PRE - 2 * t] & 1 != 0 {
                let period = self.period(t);
                self.timer[t] = period - (n - self.timer[t]) % period;
            } else {
                self.timer[t] = 0;
                self.r[TMR] &= !enable;
            }
        }
    }

    #[inline]
    fn read(&self, b: &mut impl Bus, i: u8) -> u8 {
        match i {
            0 => b.read_sensors() | 15,
            1 => 0xff,
            2 => self.r[2] | self.r[0xf6],
            3 => (self.r[3] & 0xf0) | (b.read_sensors() & 15),
            0x80..=0xf0 | 0xf3 | 0xf5..=0xf9 => 0xff,
            0xf4 => self.timer[0].div_ceil(self.divider(0)) as u8,
            0xf2 => self.timer[1].div_ceil(self.divider(1)) as u8,
            _ => self.r[i as usize],
        }
    }

    #[inline]
    fn write(&mut self, b: &mut impl Bus, i: u8, v: u8) {
        match i {
            0x80..=0xf0 => return,
            2 => b.output(2, v | self.r[0xf6]),
            3 => b.output(3, v & 0xf0),
            0xf1 => {
                if v & 1 != 0 {
                    self.timer[0] = self.period(0);
                }
                if v & 4 != 0 {
                    self.timer[1] = self.period(1);
                }
                self.r[TMR] = v & !5;
                return;
            }
            0xfa if !self.initialized => return,
            _ => {}
        }
        self.r[i as usize] = v;
    }

    #[inline]
    fn reg(&self, i: u8) -> u8 {
        (self.r[RP] & 0xf0) | (i & 15)
    }
    #[inline]
    fn direct(&self, i: u8) -> u8 {
        if i >> 4 == 14 { self.reg(i) } else { i }
    }
    #[inline]
    fn fetch(&mut self, b: &impl Bus) -> u8 {
        let v = b.program(self.pc);
        self.pc = self.pc.wrapping_add(1);
        v
    }
    fn word(&mut self, b: &impl Bus) -> u16 {
        u16::from_be_bytes([self.fetch(b), self.fetch(b)])
    }
    fn pair(&self, b: &mut impl Bus, i: u8) -> u16 {
        u16::from_be_bytes([self.read(b, i), self.read(b, i.wrapping_add(1))])
    }
    fn set_pair(&mut self, b: &mut impl Bus, i: u8, w: u16) {
        let [h, l] = w.to_be_bytes();
        self.write(b, i, h);
        self.write(b, i.wrapping_add(1), l);
    }
    fn push(&mut self, b: &mut impl Bus, v: u8) {
        self.r[SP] = self.r[SP].wrapping_sub(1);
        self.write(b, self.r[SP], v);
    }
    fn push_pc(&mut self, b: &mut impl Bus) {
        let [h, l] = self.pc.to_be_bytes();
        self.push(b, l);
        self.push(b, h);
    }
    fn pop(&mut self, b: &mut impl Bus) -> u8 {
        let v = self.read(b, self.r[SP]);
        self.r[SP] = self.r[SP].wrapping_add(1);
        v
    }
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
    fn alu(&mut self, op: u8, l: u8, r: u8) -> u8 {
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
    fn execute(&mut self, b: &mut impl Bus, op: u8) -> u32 {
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

    /// One instruction or IRQ entry. Reserved opcodes stop the machine.
    pub(crate) fn step(&mut self, b: &mut impl Bus) -> bool {
        let pending = self.r[IMR] & self.r[IRQ] & 0x30;
        let n = if self.r[IMR] & 0x80 != 0 && pending != 0 {
            let vector = if pending & 0x10 != 0 { 8 } else { 10 };
            self.r[IMR] &= 0x7f;
            self.r[IRQ] &= !(1 << (vector / 2));
            self.push_pc(b);
            self.push(b, self.r[FLAGS]);
            self.pc = u16::from_be_bytes([b.program(vector), b.program(vector + 1)]);
            27
        } else {
            let op = self.fetch(b);
            self.execute(b, op)
        };
        self.advance(n);
        n != 0
    }
}

#[cfg(test)]
mod tests {
    mod conformance;

    use super::*;

    struct Board([u8; 4096]);

    impl Bus for Board {
        fn program(&self, address: u16) -> u8 {
            self.0[usize::from(address) & 4095]
        }
        fn read_sensors(&self) -> u8 {
            0xa5
        }
        fn output(&mut self, _: u8, _: u8) {}
    }

    fn program(code: &[u8]) -> (Cpu, Board) {
        let mut board = Board([0xff; 4096]);
        board.0[12..12 + code.len()].copy_from_slice(code);
        (Cpu::new(), board)
    }

    #[test]
    fn arithmetic_and_comparison_flags() {
        let mut cpu = Cpu::new();
        for op in [0, 1, 2, 3, 10] {
            for carry in [0, C] {
                for a in 0..=255u8 {
                    for b in 0..=255u8 {
                        cpu.r[FLAGS] = carry | D | H;
                        let c = i16::from(op & 1 != 0 && carry != 0);
                        let sign = if op >= 2 { -1 } else { 1 };
                        let wide = i16::from(a) + sign * (i16::from(b) + c);
                        let signed = i16::from(a as i8) + sign * (i16::from(b as i8) + c);
                        let low = i16::from(a & 15) + sign * (i16::from(b & 15) + c);
                        assert_eq!(cpu.alu(op, a, b), wide as u8);
                        let f = cpu.r[FLAGS];
                        assert_eq!(f & C != 0, !(0..=255).contains(&wide));
                        assert_eq!(f & V != 0, !(-128..=127).contains(&signed));
                        assert_eq!(f & Z != 0, wide as u8 == 0);
                        assert_eq!(f & S != 0, (wide as i8) < 0);
                        assert_eq!(f & D != 0, op >= 2);
                        assert_eq!(f & H != 0, op == 10 || !(0..=15).contains(&low));
                    }
                }
            }
        }
    }

    #[test]
    fn register_bank_indexing_and_program_reads() {
        let (mut cpu, mut b) = program(&[
            0x31, 0x20, // SRP #20
            0x0c, 0x08, 0x1c, 0xff, // RR0 = 08ff
            0x2c, 0x30, // R2 points at register 30
            0xc3, 0x20, // LDCI @R2,@RR0
            0xc7, 0x32, 0xff, // LD R3,ff(R2), wrapping to 30
            0x48, 0xe3, // LD R4,R3 through the working register window
            0x58, 0x00, 0x68, 0x03, // split input ports
        ]);
        b.0[0x8ff] = 0x42;
        for _ in 0..9 {
            assert!(cpu.step(&mut b));
        }
        assert_eq!(&cpu.r[0x20..0x27], &[9, 0, 0x31, 0x42, 0x42, 0xaf, 0xf5]);
        assert_eq!(cpu.r[0x30], 0x42);
        assert_eq!(cpu.cycles(), 2 * (7 * 6 + 18 + 10));
    }

    #[test]
    fn call_loop_and_return_use_the_internal_stack() {
        let (mut cpu, mut b) = program(&[
            0xd6, 0x00, 0x10, // CALL 0010
            0x0f, // reserved
            0x4c, 2, 0x4a, 0xfe, // LD R4,#2 and DJNZ R4 back to itself
            0xaf, // RET
        ]);
        cpu.r[SP] = 0x80;
        for _ in 0..5 {
            assert!(cpu.step(&mut b));
        }
        assert_eq!((cpu.pc, cpu.r[4], cpu.r[SP]), (15, 0, 0x80));
        assert_eq!(cpu.cycles(), 2 * (20 + 6 + 12 + 10 + 14));
        assert!(!cpu.step(&mut b));
    }

    #[test]
    fn timer_interrupts_save_flags_and_return_to_the_next_instruction() {
        for t in 0..2 {
            let (mut cpu, mut b) = program(&[0x9f, 0xff]); // EI, NOP
            let vector = 8 + 2 * t;
            b.0[vector..vector + 2].copy_from_slice(&[0x08, 0x00]);
            b.0[0x800] = 0xbf; // IRET
            cpu.r[SP] = 0x80;
            cpu.r[FLAGS] = S | C;
            cpu.r[IMR] = 0x10 << t;
            cpu.write(&mut b, IRQ as u8, 0x30);
            assert_eq!(cpu.r[IRQ], 0);
            cpu.r[PRE - 2 * t] = 6; // internal, divide by four, single pass
            cpu.r[T0 - 2 * t] = 3;
            cpu.write(&mut b, TMR as u8, 3 << (2 * t));
            assert!(cpu.step(&mut b));
            assert_eq!(cpu.r[IRQ], 0);
            assert!(cpu.step(&mut b));
            assert_eq!(cpu.r[IRQ], 0x10 << t);
            assert!(cpu.step(&mut b));
            assert_eq!((cpu.pc, cpu.r[SP], cpu.r[IRQ]), (0x800, 0x7d, 0));
            cpu.r[FLAGS] = 0;
            assert!(cpu.step(&mut b));
            assert_eq!((cpu.pc, cpu.r[SP], cpu.r[FLAGS]), (14, 0x80, S | C));
            assert_eq!(cpu.cycles(), 2 * (6 + 6 + 27 + 16));
        }
    }
}
