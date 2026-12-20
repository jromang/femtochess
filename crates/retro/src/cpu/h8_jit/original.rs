//! Original 16-bit H8/300 addressing, peripherals and decoder.
use super::*;
use crate::cpu::h8::{DECODE, Op};
impl<const ADV: bool> Builder<'_, ADV> {
    fn absolute(&mut self, a: u32, store: bool, word: bool) -> Option<()> {
        let a = if word { a & !1 } else { a };
        let off = a.wrapping_sub(0xff80 - self.bank);
        if !word && a >= 0xff80 {
            let slot = match a {
                // Host inputs and DDR bits are stable until a write leaves
                // the block. The high byte marks a supplied snapshot.
                0xffba | 0xffbb | 0xffbe if !store && self.window == 16384 => {
                    self.i(0x4003, T, FRAME, 83);
                    self.guard(0, T, 0);
                    if a == 0xffbe { 82 } else { 80 + a - 0xffba }
                }
                0xffc8 if !store => 52,
                0xffd0 if !store => 53,
                0xffcc | 0xffd4 => {
                    // A running timer must synchronize with the board.
                    self.i(0x4003, T, FRAME, if a == 0xffcc { 52 } else { 53 });
                    self.i(0x7013, T, T, 7);
                    self.guard(1, T, 0);
                    if a == 0xffcc { 55 } else { 54 }
                }
                0xffd8..=0xffdb => 56 + a - 0xffd8,
                0xffe1 => 62,
                _ => return None,
            };
            self.ram(FRAME, slot, store, false);
        } else if off < self.bank {
            self.ram(RAM, off, store, word);
        } else if !store && (a as usize / 2) < self.rom.len() {
            let value = u32::from(self.rom[a as usize / 2]);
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
        let target = self.accessors[store as usize][word as usize];
        // x5 is the alternate RV32 link register. Preserve PC, which
        // already holds the destination for an indirect JSR.
        let [first, second] = jump(self.code.len(), target);
        if second == 0x13 {
            self.emit(first | X << 7);
        } else {
            self.emit(first);
            self.emit(second | X << 7);
        }
        self.guard(0, W, 0);
    }

    // One copy per width and direction, shared by ordinary MOVs, stack
    // operations and bit instructions. Return the resolved pointer in W
    // for read-modify-write, or zero to resume at this guest instruction.
    pub(super) fn emit_accessors(&mut self) {
        for store in [false, true] {
            for word in [false, true] {
                self.accessors[store as usize][word as usize] = self.code.len();
                self.accessor(store, word);
            }
        }
    }

    fn accessor(&mut self, store: bool, word: bool) {
        if word {
            self.i(0x7013, A, A, !1);
        }
        self.li(T, 0xff80 - self.bank);
        self.sub(W, A, T);
        self.i(0x5013, T, W, self.bank.trailing_zeros());
        let external = self.code.len();
        self.emit(0);
        self.add(W, W, RAM);
        self.ram(W, 0, store, word);
        self.i(0x67, 0, X, 0);
        self.patch(external, 1, T, 0);
        if !store {
            self.li(T, self.rom.len() as u32 * 2);
            let outside = self.code.len();
            self.emit(0);
            if !word {
                self.i(0x4013, A, A, 1);
            }
            self.add(W, A, ROM);
            self.i(if word { 0x5003 } else { 0x4003 }, R, W, 0);
            self.i(0x67, 0, X, 0);
            self.patch(outside, 7, A, T);
        }
        // External bank, bounded below by 0x8000 and above by the
        // internal RAM. A port write leaves the block before switching it.
        #[cfg(feature = "h8-jit-check")]
        let bank = {
            self.i(0x2003, W, FRAME, 76);
            W
        };
        #[cfg(not(feature = "h8-jit-check"))]
        let bank = 31;
        self.li(T, 0x8000);
        self.sub(A, A, T);
        self.li(T, self.window.min(0x7f80 - self.bank));
        self.skip(0, bank, 0, 1);
        self.skip(6, A, T, 2);
        self.mov(W, 0);
        self.i(0x67, 0, X, 0);
        self.add(W, bank, A);
        self.ram(W, 0, store, word);
        self.i(0x67, 0, X, 0);
    }
    fn adjust(&mut self, d: u32, s: u32, offset: u32) {
        let offset = offset as i16 as i32 as u32;
        if offset.wrapping_add(2048) < 4096 {
            self.imm(d, s, offset);
        } else {
            self.li(T, offset);
            self.add(d, s, T);
        }
        self.zx(d, d, true);
    }
    fn memory(&mut self, op: u32, n: u32) -> Option<u32> {
        let word = op & 1 != 0;
        let store = n & 128 != 0;
        let base = REG + ((n >> 4) & 7);
        let d = REG + (n & 7);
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
                4 if store => self.adjust(A, base, 0u32.wrapping_sub(delta)),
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
                self.adjust(
                    base,
                    base,
                    if store {
                        0u32.wrapping_sub(delta)
                    } else {
                        delta
                    },
                );
            }
        }
        if !store {
            if word { self.mov(d, R) } else { self.put(n) }
        }
        self.nz(R, word);
        Some(if mode == 0 { 4 } else { 6 })
    }
    fn control(&mut self, op: u32, n: u32) -> Option<()> {
        let sp = REG + 7;
        if op == 0x54 {
            if n != 0x70 {
                return None;
            }
            self.mov(A, sp);
            self.access(false, true);
            self.adjust(sp, sp, 2);
            self.mov(PC, R);
            self.charge(8);
            self.goto(self.dispatch);
            return Some(());
        }
        let (target, mut ticks) = match op {
            0x55 => (
                Some(self.next.wrapping_add_signed(n as i8 as i32) & 65535),
                4,
            ),
            0x59 | 0x5d => {
                self.mov(PC, REG + ((n >> 4) & 7));
                (None, 4)
            }
            0x5a | 0x5e => (Some(self.fetch()?), 6),
            0x5b | 0x5f => (Some(u32::from(*self.rom.get(n as usize / 2)?)), 8),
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
            self.link(to)
        } else {
            self.goto(self.dispatch)
        }
        Some(())
    }
    // ADD.B #1,RnL / ADDX.B #0,RnH / BCC .-4 increments a 16-bit
    // counter until carry. Leave the wrap and the last (possibly partial)
    // iteration to the normal path. ADD.B replaces every arithmetic flag.
    fn count_to_carry(&mut self, op: u32) {
        let i = self.next as usize / 2;
        if self.rom.get(i..i + 2) != Some(&[((op + 8) << 8) as u16, 0x44fa]) {
            return;
        }
        let reg = REG + (op & 7);
        self.imm(X, LEFT, u32::MAX);
        self.i(0x5013, X, X, 3); // (remaining - 1) / (2 + 2 + 4)
        self.li(Y, 65535);
        self.sub(Y, Y, reg);
        self.i(0x0a005033, X, X, Y); // minu
        self.add(reg, reg, X);
        #[cfg(feature = "h8-jit-check")]
        {
            self.i(0x20002033, Y, X, X); // sh1add
            self.add(STEPS, STEPS, Y);
        }
        self.i(0x1013, X, X, 3);
        self.sub(LEFT, LEFT, X);
    }

    pub(super) fn original(&mut self) -> Option<()> {
        let ins = self.fetch()?;
        let op = ins >> 8;
        let n = ins & 255;
        let h = n >> 4;
        let l = n & 15;
        let d = REG + (l & 7);
        let s = REG + (h & 7);
        use Op::*;
        let mut ticks = 2;
        match DECODE[op as usize] {
            Ccr if matches!(op, 4 | 6) => {
                // ORC and ANDC can keep the live flags through the following
                // block. Bits 4 and 6 are preserved by the native frame.
                let set = op == 4;
                let changed = if set { n } else { n ^ 255 };
                if changed & 0x50 != 0 {
                    return None;
                }
                // CCR defers IRQ recognition for one instruction. Only fold
                // the defer when that instruction starts before the deadline
                // and unmasking cannot expose an already pending interrupt.
                self.li(T, 2);
                self.guard(5, T, LEFT);
                if !set && changed & 128 != 0 {
                    self.i(0x4003, T, FRAME, 61);
                    self.guard(1, T, 0);
                }
                if changed & 128 != 0 {
                    self.li(T, n & 128);
                    self.store(T, FRAME, 60, 0);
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
            }
            Direct => {
                let store = op >= 0x30;
                if store {
                    self.byte(R, op)
                }
                self.absolute(0xff00 | n, store, false)?;
                if !store {
                    self.put(op);
                }
                self.nz(R, false);
                ticks = 4;
            }
            Branch => {
                self.charge(4);
                self.branch(
                    op & 15,
                    self.next.wrapping_add_signed(n as i8 as i32) & 65535,
                );
                return Some(());
            }
            ByteMove | Memory => ticks = self.memory(op, n)?,
            ArithmeticImm | ArithmeticByte | ArithmeticWord => {
                if (0x88..=0x8f).contains(&op) && n == 1 {
                    self.count_to_carry(op);
                }
                let word = matches!(op, 9 | 0x19 | 0x1d);
                let dest = if op >= 128 { op } else { l };
                if word {
                    self.mov(X, d);
                    self.mov(Y, s);
                } else {
                    self.byte(X, dest);
                    if op >= 128 {
                        self.li(Y, n);
                    } else {
                        self.byte(Y, h);
                    }
                }
                let sub = if op >= 128 {
                    op & 32 != 0
                } else {
                    op & 16 != 0
                };
                let extend = if op >= 128 {
                    op & 16 != 0
                } else {
                    op & 15 == 14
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
            LogicImm => {
                if op >= 0xf0 {
                    self.li(R, n);
                } else {
                    self.byte(R, op);
                    self.i(
                        match op >> 4 {
                            12 => 0x6013,
                            13 => 0x4013,
                            _ => 0x7013,
                        },
                        R,
                        R,
                        n,
                    );
                }
                self.nz(R, false);
                self.put(op);
            }
            Logic => {
                self.byte(R, h);
                if op != 0xc {
                    self.byte(X, l);
                    self.i(
                        match op {
                            0x14 => 0x6033,
                            0x15 => 0x4033,
                            _ => 0x7033,
                        },
                        R,
                        R,
                        X,
                    );
                }
                self.nz(R, false);
                self.put(l);
            }
            MoveWord => {
                if op == 0xd {
                    self.mov(d, s);
                } else {
                    ticks = 4;
                    let v = self.fetch()?;
                    self.li(d, v);
                }
                self.nz(d, true);
            }
            IncDec => {
                let inc = op == 0xa;
                self.byte(X, l);
                self.imm(R, X, if inc { 1 } else { 255 });
                self.zx(R, R, false);
                self.nz(R, false);
                self.i(0x4013, T, R, if inc { 128 } else { 127 });
                self.i(0x3013, V, T, 1);
                self.put(l);
            }
            AddsSubs => {
                let inc = 1 + (n >> 7);
                self.adjust(
                    d,
                    d,
                    if op == 0xb {
                        inc
                    } else {
                        0u32.wrapping_sub(inc)
                    },
                );
            }
            Unary => {
                if h == 0 {
                    self.byte(R, l);
                    self.i(0x4013, R, R, 255);
                    self.nz(R, false);
                } else {
                    self.mov(X, 0);
                    self.byte(Y, l);
                    self.math(false, true, false);
                }
                self.put(l);
            }
            Shift => self.shift(op, h, l),
            Multiply => {
                self.byte(X, h);
                self.zx(Y, d, false);
                self.i(0x02000033, d, X, Y);
                ticks = 14;
            }
            Divide => {
                // DIVXU.B leaves the dividend intact on a zero divisor.
                self.byte(X, h);
                self.i(0x1013, N, X, 0x604);
                self.mov(Z, X);
                self.skip(0, X, 0, 5);
                self.i(0x02005033, Y, d, X);
                self.i(0x02007033, R, d, X);
                self.zx(Y, Y, false);
                self.i(0x1013, R, R, 8);
                self.i(0x6033, d, R, Y);
                ticks = 14;
            }
            Decimal => {
                self.byte(X, l);
                self.mov(Y, H);
                self.mov(U, C);
                if op == 0x0f {
                    self.i(0x7013, T, X, 15);
                    self.i(0x3013, T, T, 10);
                    self.i(0x4013, T, T, 1);
                    self.i(0x6033, Y, Y, T);
                    self.i(0x3013, T, X, 0x9a);
                    self.i(0x4013, T, T, 1);
                    self.i(0x6033, U, U, T);
                }
                self.i(0x1013, U, U, 4);
                self.add(Y, Y, U);
                self.i(0x20002033, Y, Y, Y);
                self.i(0x1013, Y, Y, 1);
                if op == 0x1f {
                    self.sub(Y, 0, Y);
                    self.zx(Y, Y, false);
                }
                self.math(false, false, false);
                self.put(l);
            }
            Jump | Return => return self.control(op, n),
            TestBit | Bit => {
                self.byte(R, l);
                self.bit_op(op, h);
                if matches!(op,0x60..=0x62|0x67|0x70..=0x72) {
                    self.put(l);
                }
            }
            MemoryBit => {
                let ext = self.fetch()?;
                let write = op & 1 != 0;
                if op & 2 != 0 {
                    let a = 0xff00 | n;
                    if write && a >= 0xff80 {
                        return None;
                    }
                    self.absolute(a, false, false)?;
                    self.bit_op(ext >> 8, (ext >> 4) & 15);
                    if write {
                        self.absolute(a, true, false)?;
                    }
                } else {
                    // A read-modify-write must resolve to writable RAM before
                    // touching even the flags. access leaves its pointer in W.
                    self.mov(A, s);
                    if write {
                        self.li(T, self.rom.len() as u32 * 2);
                        self.guard(6, A, T);
                    }
                    self.access(false, false);
                    self.bit_op(ext >> 8, (ext >> 4) & 15);
                    if write {
                        self.ram(W, 0, true, false);
                    }
                }
                ticks = if write { 8 } else { 6 };
            }
            Nop if n == 0 => (),
            _ => return None,
        }
        self.charge(ticks);
        Some(())
    }
}
