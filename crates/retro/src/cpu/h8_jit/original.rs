//! Original 16-bit H8/300 addressing, peripherals and decoder.
#[cfg(feature = "h8-jit-check")]
use super::STEPS;
#[cfg(not(feature = "h8-jit-check"))]
use super::WINDOW;
use super::{
    A, Alu, AluImm, Builder, C, Emitter, FRAME, H, Imm, LEFT, Load, N, PC, R, RAM, REG, ROM, Reg,
    T, Test, U, V, W, X, Y, Z, ZERO, index,
};
use crate::cpu::h8::{DECODE, Op};
use crate::rv32::{signed_byte, signed_half};
impl<const ADV: bool> Builder<'_, ADV> {
    fn absolute(&mut self, a: u32, store: bool, word: bool) -> Option<()> {
        let a = if word { a & !1 } else { a };
        let off = a.wrapping_sub(0xff80 - self.bank);
        if !word && a >= 0xff80 {
            let slot = match a {
                // Host inputs and DDR bits are stable until a write leaves
                // the block. The high byte marks a supplied snapshot.
                0xffba | 0xffbb | 0xffbe if !store && self.window == 16384 => {
                    self.lbu(T, FRAME, 83);
                    self.guard(Test::Eq, T, ZERO);
                    if a == 0xffbe { 82 } else { 80 + a - 0xffba }
                }
                0xffc8 if !store => 52,
                0xffd0 if !store => 53,
                0xffcc | 0xffd4 => {
                    // A running timer must synchronize with the board.
                    self.lbu(T, FRAME, if a == 0xffcc { 52 } else { 53 });
                    self.andi(T, T, 7);
                    self.guard(Test::Ne, T, ZERO);
                    if a == 0xffcc { 55 } else { 54 }
                }
                0xffd8..=0xffdb => 56 + a - 0xffd8,
                0xffe1 => 62,
                _ => return None,
            };
            self.ram(FRAME, slot, store, false);
        } else if off < self.bank {
            self.ram(RAM, off, store, word);
        } else if !store && let Some(&value) = self.rom.get(index(a)) {
            let value = u32::from(value);
            self.li(
                R,
                if word {
                    value
                } else {
                    (value >> ((!a & 1) * 8)) & 255
                },
            );
        } else {
            return None;
        }
        Some(())
    }
    // A is a 16-bit guest address. A failed check must leave registers,
    // flags, memory and elapsed clocks at the previous instruction.
    fn access(&mut self, store: bool, word: bool) {
        let target = self.accessors[usize::from(store)][usize::from(word)];
        // x5 is the alternate RV32 link register. Preserve PC, which
        // already holds the destination for an indirect JSR.
        self.goto(X, T, target);
        self.guard(Test::Eq, W, ZERO);
    }

    // One copy per width and direction, shared by ordinary MOVs, stack
    // operations and bit instructions. Return the resolved pointer in W
    // for read-modify-write, or zero to resume at this guest instruction.
    pub(super) fn emit_accessors(&mut self) {
        for store in [false, true] {
            for word in [false, true] {
                self.accessors[usize::from(store)][usize::from(word)] = self.code.len();
                self.accessor(store, word);
            }
        }
    }

    fn accessor(&mut self, store: bool, word: bool) {
        if word {
            self.andi(A, A, !1);
        }
        self.li(T, 0xff80 - self.bank);
        self.sub(W, A, T);
        self.srli(T, W, self.bank.trailing_zeros());
        let external = self.code.hole();
        self.add(W, W, RAM);
        self.ram(W, 0, store, word);
        self.jump_register(X);
        self.code.branch_here(external, Test::Ne, T, ZERO);
        if !store {
            self.li(T, self.text);
            let outside = self.code.hole();
            if !word {
                self.xori(A, A, 1);
            }
            self.add(W, A, ROM);
            self.op_load(if word { Load::Lhu } else { Load::Lbu }, R, W, 0);
            self.jump_register(X);
            self.code.branch_here(outside, Test::Geu, A, T);
        }
        // External bank, bounded below by 0x8000 and above by the
        // internal RAM. A port write leaves the block before switching it.
        #[cfg(feature = "h8-jit-check")]
        let bank = {
            self.lw(W, FRAME, 76);
            W
        };
        #[cfg(not(feature = "h8-jit-check"))]
        let bank = WINDOW;
        self.li(T, 0x8000);
        self.sub(A, A, T);
        self.li(T, self.window.min(0x7f80 - self.bank));
        self.skip(Test::Eq, bank, ZERO, 1);
        self.skip(Test::Ltu, A, T, 2);
        self.mov(W, ZERO);
        self.jump_register(X);
        self.add(W, bank, A);
        self.ram(W, 0, store, word);
        self.jump_register(X);
    }
    fn adjust(&mut self, d: Reg, s: Reg, offset: u32) {
        let offset = signed_half(offset);
        if Imm::fits(offset) {
            self.addi(d, s, offset);
        } else {
            self.li(T, offset);
            self.add(d, s, T);
        }
        self.zx(d, d, true);
    }
    fn memory(&mut self, op: u32, n: u32) -> Option<u32> {
        let word = op & 1 != 0;
        let store = n & 128 != 0;
        let base = REG.at(n >> 4);
        let d = REG.at(n);
        let delta = 1 + u32::from(word);
        if store {
            if word {
                self.mov(R, d);
            } else {
                self.byte(R, n);
            }
        }
        let mode = op & 6;
        if mode == 2 {
            let addr = self.fetch()?;
            self.absolute(addr, store, word)?;
        } else {
            match mode {
                4 if store => self.adjust(A, base, delta.wrapping_neg()),
                6 => {
                    let offset = self.fetch()?;
                    self.adjust(A, base, offset);
                }
                _ => self.mov(A, base),
            }
            self.access(store, word);
            if mode == 4 {
                // Commit only after the access. The destination of a
                // postincrementing load may alias the address register.
                self.adjust(base, base, if store { delta.wrapping_neg() } else { delta });
            }
        }
        if !store {
            if word { self.mov(d, R) } else { self.put(n) }
        }
        self.nz(R, word);
        Some(if mode == 0 { 4 } else { 6 })
    }
    fn control(&mut self, op: u32, n: u32) -> Option<()> {
        let sp = REG.at(7);
        if op == 0x54 {
            if n != 0x70 {
                return None;
            }
            self.mov(A, sp);
            self.access(false, true);
            self.adjust(sp, sp, 2);
            self.mov(PC, R);
            self.charge(8);
            self.jump(self.dispatch);
            return Some(());
        }
        let (target, mut ticks) = match op {
            0x55 => (
                Some(self.next.wrapping_add_signed(signed_byte(n)) & 65535),
                4,
            ),
            0x59 | 0x5d => {
                self.mov(PC, REG.at(n >> 4));
                (None, 4)
            }
            0x5a | 0x5e => (Some(self.fetch()?), 6),
            0x5b | 0x5f => (Some(u32::from(*self.rom.get(index(n))?)), 8),
            _ => return None,
        };
        if op & 4 != 0 {
            self.adjust(A, sp, 65534);
            self.li(R, self.next);
            self.access(true, true);
            self.adjust(sp, sp, 65534);
            ticks += 2;
        }
        self.charge(ticks);
        if let Some(to) = target {
            self.link(to);
        } else {
            self.jump(self.dispatch);
        }
        Some(())
    }
    // ADD.B #1,RnL / ADDX.B #0,RnH / BCC .-4 increments a 16-bit
    // counter until carry. Leave the wrap and the last (possibly partial)
    // iteration to the normal path. ADD.B replaces every arithmetic flag.
    fn count_to_carry(&mut self, op: u32) {
        let next = self.rom.get(index(self.next)..);
        let Some(&[carry, 0x44fa, ..]) = next else {
            return;
        };
        if u32::from(carry) != (op + 8) << 8 {
            return;
        }
        let reg = REG.at(op);
        self.addi(X, LEFT, -1);
        self.srli(X, X, 3); // (remaining - 1) / (2 + 2 + 4)
        self.li(Y, 65535);
        self.sub(Y, Y, reg);
        self.minu(X, X, Y);
        self.add(reg, reg, X);
        #[cfg(feature = "h8-jit-check")]
        {
            self.sh1add(Y, X, X);
            self.add(STEPS, STEPS, Y);
        }
        self.slli(X, X, 3);
        self.sub(LEFT, LEFT, X);
    }

    pub(super) fn original(&mut self) -> Option<()> {
        let ins = self.fetch()?;
        let op = ins >> 8;
        let n = ins & 255;
        let ticks = match DECODE[op as usize] {
            Op::Ccr if matches!(op, 4 | 6) => {
                self.flags_immediate(op == 4, n)?;
                2
            }
            Op::Direct => {
                self.direct(op, n)?;
                4
            }
            Op::Branch => {
                self.charge(4);
                let to = self.next.wrapping_add_signed(signed_byte(n)) & 65535;
                self.branch(op & 15, to);
                return Some(());
            }
            Op::ByteMove | Op::Memory => self.memory(op, n)?,
            Op::ArithmeticImm | Op::ArithmeticByte | Op::ArithmeticWord => {
                self.arithmetic(op, n);
                2
            }
            Op::LogicImm | Op::Logic => {
                self.logic(op, n);
                2
            }
            Op::MoveWord => self.move_word(op, n)?,
            Op::IncDec | Op::AddsSubs | Op::Unary | Op::Decimal => {
                self.one_register(op, n);
                2
            }
            Op::Shift => {
                self.shift(op, n >> 4, n & 15);
                2
            }
            Op::Multiply | Op::Divide => {
                self.product(op, n);
                14
            }
            Op::Jump | Op::Return => return self.control(op, n),
            Op::TestBit | Op::Bit => {
                self.byte(R, n);
                self.bit_op(op, n >> 4);
                if matches!(op, 0x60..=0x62 | 0x67 | 0x70..=0x72) {
                    self.put(n);
                }
                2
            }
            Op::MemoryBit => self.memory_bit(op, n)?,
            Op::Nop if n == 0 => 2,
            _ => return None,
        };
        self.charge(ticks);
        Some(())
    }

    // ORC and ANDC can keep the live flags through the following
    // block. Bits 4 and 6 are preserved by the native frame.
    fn flags_immediate(&mut self, set: bool, n: u32) -> Option<()> {
        let changed = if set { n } else { n ^ 255 };
        if changed & 0x50 != 0 {
            return None;
        }
        // CCR defers IRQ recognition for one instruction. Only fold
        // the defer when that instruction starts before the deadline
        // and unmasking cannot expose an already pending interrupt.
        self.li(T, 2);
        self.guard(Test::Ge, T, LEFT);
        if !set && changed & 128 != 0 {
            self.lbu(T, FRAME, 61);
            self.guard(Test::Ne, T, ZERO);
        }
        if changed & 128 != 0 {
            self.li(T, n & 128);
            self.sb(T, FRAME, 60);
        }
        // N is the sign bit of a result and Z is inverted.
        for (bit, reg, value) in [
            (1, C, u32::from(set)),
            (2, V, u32::from(set)),
            (4, Z, u32::from(!set)),
            (8, N, if set { u32::MAX } else { 0 }),
            (32, H, u32::from(set)),
        ] {
            if changed & bit != 0 {
                self.li(reg, value);
            }
        }
        Some(())
    }

    fn direct(&mut self, op: u32, n: u32) -> Option<()> {
        let store = op >= 0x30;
        if store {
            self.byte(R, op);
        }
        self.absolute(0xff00 | n, store, false)?;
        if !store {
            self.put(op);
        }
        self.nz(R, false);
        Some(())
    }

    fn arithmetic(&mut self, op: u32, n: u32) {
        if (0x88..=0x8f).contains(&op) && n == 1 {
            self.count_to_carry(op);
        }
        let immediate = op >= 128;
        let word = matches!(op, 9 | 0x19 | 0x1d);
        let (d, dest) = (REG.at(n), if immediate { op } else { n });
        if word {
            self.mov(X, d);
            self.mov(Y, REG.at(n >> 4));
        } else {
            self.byte(X, dest);
            if immediate {
                self.li(Y, n);
            } else {
                self.byte(Y, n >> 4);
            }
        }
        let (sub, extend) = if immediate {
            (op & 32 != 0, op & 16 != 0)
        } else {
            (op & 16 != 0, op & 15 == 14)
        };
        self.math(word, sub, extend);
        if !matches!(op, 0x1c | 0x1d | 0xa0..=0xaf) {
            if word {
                self.mov(d, R);
            } else {
                self.put(dest);
            }
        }
    }

    fn logic(&mut self, op: u32, n: u32) {
        let dest = if op >= 128 { op } else { n };
        if op >= 0xf0 {
            self.li(R, n);
        } else if op >= 128 {
            self.byte(R, op);
            let logic = match op >> 4 {
                12 => AluImm::Ori,
                13 => AluImm::Xori,
                _ => AluImm::Andi,
            };
            self.op_imm(logic, R, R, n);
        } else {
            self.byte(R, n >> 4);
            if op != 0xc {
                self.byte(X, n);
                let logic = match op {
                    0x14 => Alu::Or,
                    0x15 => Alu::Xor,
                    _ => Alu::And,
                };
                self.op(logic, R, R, X);
            }
        }
        self.nz(R, false);
        self.put(dest);
    }

    fn move_word(&mut self, op: u32, n: u32) -> Option<u32> {
        let d = REG.at(n);
        let ticks = if op == 0xd {
            self.mov(d, REG.at(n >> 4));
            2
        } else {
            let v = self.fetch()?;
            self.li(d, v);
            4
        };
        self.nz(d, true);
        Some(ticks)
    }

    /// INC, DEC, ADDS, SUBS, NOT, NEG, DAA and DAS.
    fn one_register(&mut self, op: u32, n: u32) {
        match op {
            0x0a | 0x1a => {
                let inc = op == 0xa;
                self.byte(X, n);
                self.addi(R, X, if inc { 1 } else { 255 });
                self.zx(R, R, false);
                self.nz(R, false);
                self.xori(T, R, if inc { 128 } else { 127 });
                self.seqz(V, T);
                self.put(n);
            }
            0x0b | 0x1b => {
                let step = 1 + (n >> 7);
                let step = if op == 0xb { step } else { step.wrapping_neg() };
                self.adjust(REG.at(n), REG.at(n), step);
            }
            0x0f | 0x1f => self.decimal(op == 0x1f, n),
            _ if n >> 4 == 0 => {
                self.byte(R, n);
                self.xori(R, R, 255);
                self.nz(R, false);
                self.put(n);
            }
            _ => {
                self.mov(X, ZERO);
                self.byte(Y, n);
                self.math(false, true, false);
                self.put(n);
            }
        }
    }

    fn decimal(&mut self, sub: bool, n: u32) {
        self.byte(X, n);
        self.mov(Y, H);
        self.mov(U, C);
        if !sub {
            self.andi(T, X, 15);
            self.sltiu(T, T, 10);
            self.xori(T, T, 1);
            self.or(Y, Y, T);
            self.sltiu(T, X, 0x9a);
            self.xori(T, T, 1);
            self.or(U, U, T);
        }
        self.slli(U, U, 4);
        self.add(Y, Y, U);
        self.sh1add(Y, Y, Y);
        self.slli(Y, Y, 1);
        if sub {
            self.sub(Y, ZERO, Y);
            self.zx(Y, Y, false);
        }
        self.math(false, false, false);
        self.put(n);
    }

    /// MULXU.B and DIVXU.B.
    fn product(&mut self, op: u32, n: u32) {
        let d = REG.at(n);
        self.byte(X, n >> 4);
        if op == 0x50 {
            self.zx(Y, d, false);
            self.mul(d, X, Y);
            return;
        }
        // DIVXU.B leaves the dividend intact on a zero divisor.
        self.sext_b(N, X);
        self.mov(Z, X);
        self.skip(Test::Eq, X, ZERO, 5);
        self.divu(Y, d, X);
        self.remu(R, d, X);
        self.zx(Y, Y, false);
        self.slli(R, R, 8);
        self.or(d, R, Y);
    }

    fn memory_bit(&mut self, op: u32, n: u32) -> Option<u32> {
        let ext = self.fetch()?;
        let write = op & 1 != 0;
        let (bit_op, bit) = (ext >> 8, (ext >> 4) & 15);
        if op & 2 != 0 {
            let a = 0xff00 | n;
            if write && a >= 0xff80 {
                return None;
            }
            self.absolute(a, false, false)?;
            self.bit_op(bit_op, bit);
            if write {
                self.absolute(a, true, false)?;
            }
        } else {
            // A read-modify-write must resolve to writable RAM before
            // touching even the flags. access leaves its pointer in W.
            self.mov(A, REG.at(n >> 4));
            if write {
                self.li(T, self.text);
                self.guard(Test::Ltu, A, T);
            }
            self.access(false, false);
            self.bit_op(bit_op, bit);
            if write {
                self.ram(W, 0, true, false);
            }
        }
        Some(if write { 8 } else { 6 })
    }
}
