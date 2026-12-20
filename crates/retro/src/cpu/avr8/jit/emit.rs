use super::super::{Decoded, FLASH_WORDS, Op, PC_MASK, is_long, pointer, q6, rd4, rd5, sext12};
use crate::rv32::{Emitter, jal};

// x18..25 hold SREG bits, lowest first. x16 is the guest stack pointer.
// x10..12 are the common frame, RAM and ROM arguments.
const X: u32 = 5;
const Y: u32 = 6;
const R: u32 = 7;
const FRAME: u32 = 10;
const RAM: u32 = 11;
const ROM: u32 = 12;
const TABLE: u32 = 13;
const PC: u32 = 14;
const LEFT: u32 = 15;
const STACK: u32 = 16;
#[cfg(feature = "avr-jit-check")]
const COUNT: u32 = 17;
const C: u32 = 18;
const Z: u32 = 19;
const N: u32 = 20;
const V: u32 = 21;
const S: u32 = 22;
const H: u32 = 23;
const T: u32 = 28;
const U: u32 = 29;
const A: u32 = 30;
const P: u32 = 31;

struct Builder {
    code: Vec<u32>,
    links: Vec<(usize, u32)>,
    exit: usize,
    dispatch: usize,
    pc: u32,
}
impl Emitter for Builder {
    fn emit(&mut self, w: u32) {
        self.code.push(w)
    }
}
impl Builder {
    fn jump(&mut self, to: usize) {
        self.emit(jal((to as i32 - self.code.len() as i32) * 4))
    }
    fn link(&mut self, pc: u32) {
        self.links.push((self.code.len(), pc & PC_MASK));
        self.emit(0);
    }
    fn entry(&mut self) {
        self.emit(0x17 | TABLE << 7);
        self.emit(jal((FLASH_WORDS as i32 + 1) * 4));
        self.code.resize(2 + FLASH_WORDS, 0);
        self.imm(2, 2, (-32i32) as u32);
        for i in 0..8 {
            self.store(C + i, 2, 4 * i, 2);
            self.i(0x2003, C + i, FRAME, 4 * i);
        }
        self.i(0x5003, STACK, FRAME, 32);
        self.i(0x2003, PC, FRAME, 64);
        self.i(0x2003, LEFT, FRAME, 68);
        #[cfg(feature = "avr-jit-check")]
        self.mov(COUNT, 0);
        self.dispatch = self.code.len();
        // PC is a checked byte offset. RET masks its word address first.
        self.i(0x20002033, T, PC, TABLE);
        self.i(0x2003, T, T, 8);
        self.add(T, T, TABLE);
        self.i(0x67, 0, T, 0);
        self.exit = self.code.len();
        for i in 0..8 {
            self.store(C + i, FRAME, 4 * i, 2);
            self.i(0x2003, C + i, 2, 4 * i);
        }
        self.imm(2, 2, 32);
        self.store(STACK, FRAME, 32, 2);
        self.store(PC, FRAME, 64, 2);
        self.store(LEFT, FRAME, 68, 2);
        #[cfg(feature = "avr-jit-check")]
        self.store(COUNT, FRAME, 72, 2);
        self.emit(0x8067);
    }
    fn bail(&mut self) {
        self.li(PC, self.pc * 2);
        self.jump(self.exit);
    }
    fn guard(&mut self, cc: u32, a: u32, b: u32) {
        let start = self.code.len();
        self.bail();
        let size = self.code.len() - start;
        self.code.truncate(start);
        self.skip(cc, a, b, size as u32);
        self.bail();
    }
    fn charge(&mut self, n: u32) {
        self.imm(LEFT, LEFT, n.wrapping_neg());
        #[cfg(feature = "avr-jit-check")]
        self.imm(COUNT, COUNT, 1);
    }
    fn byte(&mut self, d: u32, index: u32) {
        self.i(0x4003, d, RAM, index);
    }
    fn pair(&mut self, d: u32, index: u32) {
        self.i(0x5003, d, RAM, index);
    }
    fn bit(&mut self, d: u32, s: u32, n: u32) {
        self.i(0x5013, d, s, 0x480 | n);
    }
    fn nzs(&mut self, bits: u32, keep: bool) {
        if bits == 8 {
            self.i(0x7013, R, R, 255);
        } else {
            self.i(0x08004033, R, R, 0);
        }
        self.i(0x5013, N, R, bits - 1);
        self.i(0x4033, S, N, V);
        if keep {
            self.i(0x3013, T, R, 1);
            self.i(0x7033, Z, Z, T);
        } else {
            self.i(0x3013, Z, R, 1);
        }
    }
    fn math(&mut self, sub: bool, carry: bool, bits: u32) {
        if sub {
            self.sub(R, X, Y)
        } else {
            self.add(R, X, Y)
        }
        if carry {
            if sub {
                self.sub(R, R, C)
            } else {
                self.add(R, R, C)
            }
        }
        self.bit(C, R, bits);
        self.i(0x4033, T, X, Y);
        if bits == 8 {
            self.i(0x4033, U, T, R);
            self.bit(H, U, 4);
        }
        self.i(0x4033, U, X, R);
        self.i(if sub { 0x7033 } else { 0x40007033 }, U, U, T);
        self.bit(V, U, bits - 1);
        self.nzs(bits, sub && carry);
    }
    // Require an entire byte range within 0x100..0x500 before issuing
    // either store of a call or changing a postincrement register.
    fn address(&mut self, base: u32, offset: i32, len: u32) {
        self.imm(A, base, offset as u32);
        self.imm(T, A, (-256i32) as u32);
        self.i(0x3013, T, T, 1025 - len);
        self.guard(1, T, 0);
        self.add(P, A, RAM);
    }
    fn transfer(&mut self, d: u32, store: bool) {
        if store {
            self.byte(R, d);
            self.store(R, P, 0, 0);
        } else {
            self.i(0x4003, R, P, 0);
            self.store(R, RAM, d, 0);
        }
    }
    fn call(&mut self, ret: u32) {
        self.address(STACK, -1, 2);
        let ret = ret & PC_MASK;
        self.li(T, ret & 255);
        self.store(T, P, 1, 0);
        self.li(T, ret >> 8);
        self.store(T, P, 0, 0);
        self.imm(STACK, STACK, (-2i32) as u32);
    }
    fn instruction(&mut self, decoded: Decoded, next: u16) -> Option<()> {
        use Op::*;
        let Decoded { op, kind, arg } = decoded;
        let d = rd5(op) as u32;
        let k = u32::from(arg);
        let n = u32::from(op & 15);
        let pc = self.pc + 1;
        let mut clocks = 1;
        match kind {
            Nop => (),
            Ldi => {
                self.li(R, k);
                self.store(R, RAM, rd4(op) as u32, 0);
            }
            Mov => {
                self.byte(R, k);
                self.store(R, RAM, d, 0);
            }
            Movw => {
                self.pair(R, n * 2);
                self.store(R, RAM, (d & 15) * 2, 1);
            }
            Cpi | Sbci | Subi | Ori | Andi | Cpc | Sbc | Add | Cp | Sub | Adc | And | Eor | Or => {
                let imm = matches!(kind, Cpi | Sbci | Subi | Ori | Andi);
                let d = if imm { rd4(op) as u32 } else { d };
                self.byte(X, d);
                if imm {
                    self.li(Y, k)
                } else {
                    self.byte(Y, k)
                }
                if matches!(kind, And | Andi | Or | Ori | Eor) {
                    self.i(
                        match kind {
                            And | Andi => 0x7033,
                            Eor => 0x4033,
                            _ => 0x6033,
                        },
                        R,
                        X,
                        Y,
                    );
                    self.mov(V, 0);
                    self.nzs(8, false);
                } else {
                    self.math(
                        !matches!(kind, Add | Adc),
                        matches!(kind, Cpc | Sbc | Sbci | Adc),
                        8,
                    );
                }
                if !matches!(kind, Cpi | Cp | Cpc) {
                    self.store(R, RAM, d, 0);
                }
            }
            Adiw | Sbiw => {
                let idx = 24 + (d & 3) * 2;
                self.pair(X, idx);
                self.li(Y, u32::from((op >> 2) & 48) + n);
                self.math(matches!(kind, Sbiw), false, 16);
                self.store(R, RAM, idx, 1);
                clocks = 2;
            }
            Brbc | Brbs | Cpse | Sbrc | Sbrs => {
                let words = 1 + u32::from(is_long(next));
                let (a, b, cc, target, extra) = match kind {
                    Brbc | Brbs => {
                        let offset = ((op << 6) as i16 >> 9) as i32;
                        (
                            C + u32::from(op & 7),
                            0,
                            u32::from(matches!(kind, Brbc)),
                            pc.wrapping_add_signed(offset),
                            1,
                        )
                    }
                    Cpse => {
                        self.byte(X, d);
                        self.byte(Y, k);
                        (X, Y, 1, pc + words, words)
                    }
                    _ => {
                        self.byte(X, d);
                        self.bit(X, X, n & 7);
                        (X, 0, u32::from(matches!(kind, Sbrc)), pc + words, words)
                    }
                };
                self.charge(1);
                self.skip(cc, a, b, 2);
                self.imm(LEFT, LEFT, extra.wrapping_neg());
                self.link(target);
                return Some(());
            }
            Rjmp | Rcall => {
                if matches!(kind, Rcall) {
                    self.call(pc);
                    clocks += 1;
                }
                self.charge(1 + clocks);
                self.link(pc.wrapping_add(sext12(op)));
                return Some(());
            }
            Ldd | Std => {
                self.pair(X, 30 - u32::from((op >> 2) & 2));
                self.address(X, i32::from(q6(op)), 1);
                self.transfer(d, matches!(kind, Std));
                clocks = 2;
            }
            Load | Store => {
                let store = matches!(kind, Store);
                match n {
                    0 => {
                        if !(0x100..0x500).contains(&next) {
                            return None;
                        }
                        self.imm(P, RAM, u32::from(next));
                        self.transfer(d, store);
                        self.charge(2);
                        self.link(pc + 1);
                        return Some(());
                    }
                    15 => {
                        let pop = i32::from(!store);
                        self.address(STACK, pop, 1);
                        self.transfer(d, store);
                        self.imm(STACK, STACK, if store { u32::MAX } else { 1 });
                    }
                    1 | 2 | 9 | 10 | 12..=14 => {
                        let idx = pointer(op) as u32;
                        self.pair(X, idx);
                        self.address(X, if n & 3 == 2 { -1 } else { 0 }, 1);
                        self.transfer(d, store);
                        if n & 3 != 0 {
                            if n & 3 == 1 {
                                self.imm(A, A, 1);
                            }
                            self.store(A, RAM, idx, 1);
                        }
                    }
                    4 | 5 if !store => {
                        self.pair(X, 30);
                        self.i(0x1013, T, X, 19);
                        self.i(0x5013, T, T, 19);
                        self.add(P, ROM, T);
                        self.i(0x4003, R, P, 0);
                        self.store(R, RAM, d, 0);
                        if n == 5 {
                            self.imm(X, X, 1);
                            self.store(X, RAM, 30, 1);
                        }
                        clocks = 2;
                    }
                    _ => return None,
                }
                // ST X,Rr is one cycle in this core, unlike LD Rd,X.
                clocks += u32::from(!store || n != 12);
            }
            Unary if op == 0x9508 => {
                self.address(STACK, 1, 2);
                self.i(0x4003, T, P, 0);
                self.i(0x7013, T, T, 15);
                self.i(0x1013, T, T, 8);
                self.i(0x4003, PC, P, 1);
                self.add(PC, PC, T);
                self.add(PC, PC, PC);
                self.imm(STACK, STACK, 2);
                self.charge(4);
                self.jump(self.dispatch);
                return Some(());
            }
            Unary if n >= 12 => {
                if n >= 14 {
                    self.call(pc + 1);
                }
                self.charge(if n >= 14 { 4 } else { 3 });
                self.link(u32::from(next));
                return Some(());
            }
            Unary if matches!(n, 0 | 1 | 2 | 3 | 5 | 6 | 7 | 10) => {
                self.byte(X, d);
                match n {
                    0 => {
                        self.i(0x4013, R, X, 255);
                        self.li(C, 1);
                        self.mov(V, 0);
                        self.nzs(8, false);
                    }
                    1 => {
                        self.mov(Y, X);
                        self.mov(X, 0);
                        self.math(true, false, 8);
                    }
                    2 => {
                        self.i(0x5013, T, X, 4);
                        self.i(0x1013, R, X, 4);
                        self.add(R, R, T);
                    }
                    3 | 10 => {
                        self.imm(R, X, if n == 3 { 1 } else { u32::MAX });
                        self.i(0x4013, T, R, if n == 3 { 128 } else { 127 });
                        self.i(0x3013, V, T, 1);
                        self.nzs(8, false);
                    }
                    _ => {
                        if n == 5 {
                            self.i(0x7013, T, X, 128);
                        } else if n == 7 {
                            self.i(0x1013, T, C, 7);
                        } else {
                            self.mov(T, 0);
                        }
                        self.i(0x5013, R, X, 1);
                        self.add(R, R, T);
                        self.bit(C, X, 0);
                        self.bit(V, R, 7);
                        self.i(0x4033, V, V, C);
                        self.nzs(8, false);
                    }
                }
                self.store(R, RAM, d, 0);
            }
            Mul => {
                self.byte(X, d);
                self.byte(Y, k);
                self.i(0x02000033, R, X, Y);
                self.store(R, RAM, 0, 1);
                self.bit(C, R, 15);
                self.i(0x3013, Z, R, 1);
                clocks = 2;
            }
            _ => return None,
        }
        self.charge(clocks);
        Some(())
    }
}
pub(super) fn compile(flash: &[Decoded; FLASH_WORDS]) -> Option<crate::rv32::Compiled> {
    let mut b = Builder {
        code: Vec::new(),
        links: Vec::new(),
        exit: 0,
        dispatch: 0,
        pc: 0,
    };
    b.code.try_reserve_exact(FLASH_WORDS * 32).ok()?;
    b.entry();
    for (i, &ins) in flash.iter().enumerate() {
        let start = b.code.len();
        b.pc = i as u32;
        b.code[2 + i] = start as u32 * 4;
        b.guard(4, 0, LEFT);
        if b.instruction(ins, flash[(i + 1) & (FLASH_WORDS - 1)].op)
            .is_none()
        {
            b.code.truncate(start);
            b.bail();
        }
    }
    b.link(0);
    if b.code.len() >= 0x40000 {
        return None;
    }
    for (site, pc) in b.links {
        b.code[site] = jal(b.code[pc as usize + 2] as i32 - 4 * site as i32);
    }
    let seed = crate::rv32::hot::Layout {
        table: 2..2 + FLASH_WORDS,
        table_base: 0,
        stride: 2,
        pc: PC,
        scratch: T,
        dispatch: b.dispatch,
        exit: b.exit,
    }
    .capture(&b.code);
    Some((b.code, seed))
}
