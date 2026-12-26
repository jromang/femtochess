//! The code of the whole flash, one instruction of the guest after the other.
// A constant or a distance that does not fit must be an error, not another one.
#![cfg_attr(
    not(test),
    warn(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss
    )
)]

use super::super::{Decoded, FLASH_WORDS, Op, PC_MASK, is_long, pointer, q6, rd4, rd5, sext12};
use crate::rv32::{Compiled, Seed};
use femtochess_rv32::{Alu, Bank, Code, Emitter, Error, Header, Layout, Reg, Test, Word};

// x18..25 hold SREG bits, lowest first. x16 is the guest stack pointer.
// x10..12 are the common frame, RAM and ROM arguments.
const ZERO: Reg = Reg::ZERO;
const SP: Reg = Reg::SP;
const X: Reg = Reg::new(5);
const Y: Reg = Reg::new(6);
const R: Reg = Reg::new(7);
const FRAME: Reg = Reg::new(10);
const RAM: Reg = Reg::new(11);
const ROM: Reg = Reg::new(12);
const TABLE: Reg = Reg::new(13);
const PC: Reg = Reg::new(14);
const LEFT: Reg = Reg::new(15);
const STACK: Reg = Reg::new(16);
#[cfg(feature = "avr-jit-check")]
const COUNT: Reg = Reg::new(17);
const SREG: Bank = Bank::new(C, 8);
const C: Reg = Reg::new(18);
const Z: Reg = Reg::new(19);
const N: Reg = Reg::new(20);
const V: Reg = Reg::new(21);
const S: Reg = Reg::new(22);
const H: Reg = Reg::new(23);
const T: Reg = Reg::new(28);
const U: Reg = Reg::new(29);
const A: Reg = Reg::new(30);
const P: Reg = Reg::new(31);

const HEADER: Header = Header::Address(TABLE);

struct Builder {
    code: Code,
    /// The jumps to resolve, and the entries that they go to.
    links: Vec<(usize, u32)>,
    exit: usize,
    dispatch: usize,
    pc: u32,
}
impl Emitter for Builder {
    fn code(&mut self) -> &mut Code {
        &mut self.code
    }
}
impl Builder {
    fn link(&mut self, pc: u32) {
        self.links.push((self.code.len(), pc & PC_MASK));
        self.code.push(Word::UNRESOLVED);
    }
    fn entry(&mut self) {
        self.addi(SP, SP, -32);
        for (i, bit) in SREG.iter() {
            self.sw(bit, SP, 4 * i);
            self.lw(bit, FRAME, 4 * i);
        }
        self.lhu(STACK, FRAME, 32);
        self.lw(PC, FRAME, 64);
        self.lw(LEFT, FRAME, 68);
        #[cfg(feature = "avr-jit-check")]
        self.mov(COUNT, ZERO);
        self.dispatch = self.code.len();
        // PC is a checked byte offset. RET masks its word address first.
        self.sh1add(T, PC, TABLE);
        self.lw(T, T, 8);
        self.add(T, T, TABLE);
        self.jump_register(T);
        self.exit = self.code.len();
        for (i, bit) in SREG.iter() {
            self.sw(bit, FRAME, 4 * i);
            self.lw(bit, SP, 4 * i);
        }
        self.addi(SP, SP, 32);
        self.sw(STACK, FRAME, 32);
        self.sw(PC, FRAME, 64);
        self.sw(LEFT, FRAME, 68);
        #[cfg(feature = "avr-jit-check")]
        self.sw(COUNT, FRAME, 72);
        self.ret();
    }
    fn bail(&mut self) {
        self.li(PC, self.pc * 2);
        self.jump_to(self.exit);
    }
    /// Leaves for the interpreter unless `test` passes.
    fn guard(&mut self, test: Test, a: Reg, b: Reg) {
        let over = self.code.hole();
        self.bail();
        self.code.branch_here(over, test, a, b);
    }
    fn charge(&mut self, n: u32) {
        self.addi(LEFT, LEFT, n.wrapping_neg());
        #[cfg(feature = "avr-jit-check")]
        self.addi(COUNT, COUNT, 1);
    }
    fn byte(&mut self, d: Reg, index: u32) {
        self.lbu(d, RAM, index);
    }
    fn pair(&mut self, d: Reg, index: u32) {
        self.lhu(d, RAM, index);
    }
    fn nzs(&mut self, bits: u32, keep: bool) {
        if bits == 8 {
            self.andi(R, R, 255);
        } else {
            self.zext_h(R, R);
        }
        self.srli(N, R, bits - 1);
        self.xor(S, N, V);
        if keep {
            self.seqz(T, R);
            self.and(Z, Z, T);
        } else {
            self.seqz(Z, R);
        }
    }
    fn math(&mut self, sub: bool, carry: bool, bits: u32) {
        if sub {
            self.sub(R, X, Y);
        } else {
            self.add(R, X, Y);
        }
        if carry {
            if sub {
                self.sub(R, R, C);
            } else {
                self.add(R, R, C);
            }
        }
        self.bexti(C, R, bits);
        self.xor(T, X, Y);
        if bits == 8 {
            self.xor(U, T, R);
            self.bexti(H, U, 4);
        }
        self.xor(U, X, R);
        self.op(if sub { Alu::And } else { Alu::Andn }, U, U, T);
        self.bexti(V, U, bits - 1);
        self.nzs(bits, sub && carry);
    }
    // Require an entire byte range within 0x100..0x500 before issuing
    // either store of a call or changing a postincrement register.
    fn address(&mut self, base: Reg, offset: i32, len: u32) {
        self.addi(A, base, offset);
        self.addi(T, A, -256);
        self.sltiu(T, T, 1025 - len);
        self.guard(Test::Ne, T, ZERO);
        self.add(P, A, RAM);
    }
    fn transfer(&mut self, d: u32, store: bool) {
        if store {
            self.byte(R, d);
            self.sb(R, P, 0);
        } else {
            self.lbu(R, P, 0);
            self.sb(R, RAM, d);
        }
    }
    fn call(&mut self, ret: u32) {
        self.address(STACK, -1, 2);
        let ret = ret & PC_MASK;
        self.li(T, ret & 255);
        self.sb(T, P, 1);
        self.li(T, ret >> 8);
        self.sb(T, P, 0);
        self.addi(STACK, STACK, -2);
    }
    /// Translates an instruction, of which `next` is the second word if it has one.
    fn instruction(&mut self, decoded: Decoded, next: u16) -> Option<()> {
        let Decoded { op, kind, arg } = decoded;
        // The places of the registers, which are the start of the RAM.
        let place = |register: usize| u32::try_from(register).ok();
        let d = place(rd5(op))?;
        let high = place(rd4(op))?;
        let k = u32::from(arg);
        let n = u32::from(op & 15);
        let clocks = match kind {
            Op::Nop => 1,
            Op::Ldi => {
                self.li(R, k);
                self.sb(R, RAM, high);
                1
            }
            Op::Mov => {
                self.byte(R, k);
                self.sb(R, RAM, d);
                1
            }
            Op::Movw => {
                self.pair(R, n * 2);
                self.sh(R, RAM, (d & 15) * 2);
                1
            }
            Op::Cpi | Op::Sbci | Op::Subi | Op::Ori | Op::Andi => {
                self.byte(X, high);
                self.li(Y, k);
                self.arithmetic(kind, high);
                1
            }
            Op::Cpc
            | Op::Sbc
            | Op::Add
            | Op::Cp
            | Op::Sub
            | Op::Adc
            | Op::And
            | Op::Eor
            | Op::Or => {
                self.byte(X, d);
                self.byte(Y, k);
                self.arithmetic(kind, d);
                1
            }
            Op::Adiw | Op::Sbiw => {
                let idx = 24 + (d & 3) * 2;
                self.pair(X, idx);
                self.li(Y, u32::from((op >> 2) & 48) + n);
                self.math(matches!(kind, Op::Sbiw), false, 16);
                self.sh(R, RAM, idx);
                2
            }
            Op::Ldd | Op::Std => {
                self.pair(X, 30 - u32::from((op >> 2) & 2));
                self.address(X, i32::from(q6(op)), 1);
                self.transfer(d, matches!(kind, Op::Std));
                2
            }
            Op::Load | Op::Store if n == 0 => {
                if !(0x100..0x500).contains(&next) {
                    return None;
                }
                self.addi(P, RAM, u32::from(next));
                self.transfer(d, matches!(kind, Op::Store));
                self.charge(2);
                self.link(self.pc + 2);
                return Some(());
            }
            Op::Load | Op::Store => {
                self.indirect(n, d, place(pointer(op))?, matches!(kind, Op::Store))?
            }
            Op::Unary if op != 0x9508 && matches!(n, 0..=3 | 5..=7 | 10) => {
                self.byte(X, d);
                self.unary(n);
                self.sb(R, RAM, d);
                1
            }
            Op::Mul => {
                self.byte(X, d);
                self.byte(Y, k);
                self.mul(R, X, Y);
                self.sh(R, RAM, 0);
                self.bexti(C, R, 15);
                self.seqz(Z, R);
                2
            }
            _ => return self.jump(decoded, next, d),
        };
        self.charge(clocks);
        Some(())
    }

    /// The branches, the skips, the jumps, the calls and RET.
    fn jump(&mut self, Decoded { op, kind, arg }: Decoded, next: u16, d: u32) -> Option<()> {
        let n = u32::from(op & 15);
        let pc = self.pc + 1;
        match kind {
            Op::Brbc | Op::Brbs => {
                let offset = i32::from((op << 6).cast_signed() >> 9);
                let stay = Test::Ne.when(matches!(kind, Op::Brbc));
                let to = pc.wrapping_add_signed(offset);
                self.taken_unless(stay, SREG.at(u32::from(op)), ZERO, to, 1);
            }
            Op::Cpse | Op::Sbrc | Op::Sbrs => {
                let words = 1 + u32::from(is_long(next));
                self.byte(X, d);
                if matches!(kind, Op::Cpse) {
                    self.byte(Y, u32::from(arg));
                    self.taken_unless(Test::Ne, X, Y, pc + words, words);
                } else {
                    self.bexti(X, X, n & 7);
                    let stay = Test::Ne.when(matches!(kind, Op::Sbrc));
                    self.taken_unless(stay, X, ZERO, pc + words, words);
                }
            }
            Op::Rjmp | Op::Rcall => {
                let is_call = matches!(kind, Op::Rcall);
                if is_call {
                    self.call(pc);
                }
                self.charge(if is_call { 3 } else { 2 });
                self.link(pc.wrapping_add(sext12(op)));
            }
            Op::Unary if op == 0x9508 => {
                self.address(STACK, 1, 2);
                self.lbu(T, P, 0);
                self.andi(T, T, 15);
                self.slli(T, T, 8);
                self.lbu(PC, P, 1);
                self.add(PC, PC, T);
                self.add(PC, PC, PC);
                self.addi(STACK, STACK, 2);
                self.charge(4);
                self.jump_to(self.dispatch);
            }
            Op::Unary if n >= 12 => {
                if n >= 14 {
                    self.call(pc + 1);
                }
                self.charge(if n >= 14 { 4 } else { 3 });
                self.link(u32::from(next));
            }
            _ => return None,
        }
        Some(())
    }

    /// Goes to `to`, `more` clocks later, unless `stay` passes.
    fn taken_unless(&mut self, stay: Test, a: Reg, b: Reg, to: u32, more: u32) {
        self.charge(1);
        self.skip(stay, a, b, 2);
        self.addi(LEFT, LEFT, more.wrapping_neg());
        self.link(to);
    }

    /// X and Y, for the register `d`.
    fn arithmetic(&mut self, kind: Op, d: u32) {
        let logic = match kind {
            Op::And | Op::Andi => Some(Alu::And),
            Op::Eor => Some(Alu::Xor),
            Op::Or | Op::Ori => Some(Alu::Or),
            _ => None,
        };
        if let Some(logic) = logic {
            self.op(logic, R, X, Y);
            self.mov(V, ZERO);
            self.nzs(8, false);
        } else {
            self.math(
                !matches!(kind, Op::Add | Op::Adc),
                matches!(kind, Op::Cpc | Op::Sbc | Op::Sbci | Op::Adc),
                8,
            );
        }
        if !matches!(kind, Op::Cpi | Op::Cp | Op::Cpc) {
            self.sb(R, RAM, d);
        }
    }

    /// A load or a store through a pointer, which is at `idx`. Returns its clocks.
    fn indirect(&mut self, n: u32, d: u32, idx: u32, store: bool) -> Option<u32> {
        match n {
            15 => {
                self.address(STACK, i32::from(!store), 1);
                self.transfer(d, store);
                self.addi(STACK, STACK, if store { -1 } else { 1 });
            }
            1 | 2 | 9 | 10 | 12..=14 => {
                self.pair(X, idx);
                self.address(X, if n & 3 == 2 { -1 } else { 0 }, 1);
                self.transfer(d, store);
                if n & 3 != 0 {
                    if n & 3 == 1 {
                        self.addi(A, A, 1);
                    }
                    self.sh(A, RAM, idx);
                }
            }
            4 | 5 if !store => {
                // LPM.
                self.pair(X, 30);
                self.slli(T, X, 19);
                self.srli(T, T, 19);
                self.add(P, ROM, T);
                self.lbu(R, P, 0);
                self.sb(R, RAM, d);
                if n == 5 {
                    self.addi(X, X, 1);
                    self.sh(X, RAM, 30);
                }
                return Some(3);
            }
            _ => return None,
        }
        // ST X,Rr is one cycle in this core, unlike LD Rd,X.
        Some(if store && n == 12 { 1 } else { 2 })
    }

    /// X to R: COM, NEG, SWAP, INC, ASR, LSR, ROR and DEC.
    fn unary(&mut self, n: u32) {
        match n {
            0 => {
                self.xori(R, X, 255);
                self.li(C, 1);
                self.mov(V, ZERO);
                self.nzs(8, false);
            }
            1 => {
                self.mov(Y, X);
                self.mov(X, ZERO);
                self.math(true, false, 8);
            }
            2 => {
                self.srli(T, X, 4);
                self.slli(R, X, 4);
                self.add(R, R, T);
            }
            3 | 10 => {
                self.addi(R, X, if n == 3 { 1 } else { -1 });
                self.xori(T, R, if n == 3 { 128 } else { 127 });
                self.seqz(V, T);
                self.nzs(8, false);
            }
            _ => {
                match n {
                    5 => self.andi(T, X, 128),
                    7 => self.slli(T, C, 7),
                    _ => self.mov(T, ZERO),
                }
                self.srli(R, X, 1);
                self.add(R, R, T);
                self.bexti(C, X, 0);
                self.bexti(V, R, 7);
                self.xor(V, V, C);
                self.nzs(8, false);
            }
        }
    }
}
pub(super) fn compile(flash: &[Decoded; FLASH_WORDS]) -> Result<Compiled, Error> {
    let mut b = Builder {
        code: Code::with_capacity(FLASH_WORDS, FLASH_WORDS * 31)?,
        links: Vec::new(),
        exit: 0,
        dispatch: 0,
        pc: 0,
    };
    b.entry();
    for (i, (pc, &ins)) in (0..).zip(flash).enumerate() {
        let start = b.code.len();
        b.pc = pc;
        b.code.set_entry(i, Some(start));
        b.guard(Test::Lt, ZERO, LEFT);
        if b.instruction(ins, flash[(i + 1) & (FLASH_WORDS - 1)].op)
            .is_none()
        {
            b.code.truncate(start);
            b.bail();
        }
    }
    b.link(0);
    let size = b.code.image_words(HEADER);
    if size >= 0x40000 {
        return Err(Error::TooLong(size));
    }
    for (site, pc) in b.links {
        let entry = pc as usize;
        let to = b.code.entry(entry).ok_or(Error::Entry(entry))?;
        b.code.set_jump(site, to);
    }
    let layout = Layout {
        header: HEADER,
        stride: 2,
        pc: Some(PC),
        scratch: T,
        dispatch: b.dispatch,
        exit: b.exit,
    };
    let seed = Seed::new(&b.code, layout);
    let binary = b.code.finish(HEADER)?;
    Ok(Compiled { binary, seed })
}
