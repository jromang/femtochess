//! What does not go on to the next instruction: branches, loops, jumps and returns.
use super::{
    BASE, Builder, CV, D, EA, Emitter, LEFT, NZ, P, Predicate, Reg, SP, STEPS, T, Test, V, ZERO,
    lower::Opcode, signed_byte, signed_half,
};

impl Builder<'_> {
    // Return the inverted condition for the even member of each Bcc pair.
    fn direct_condition(&mut self, cc: u32) -> Option<(Test, Reg, Reg)> {
        let (next, predicate) = self.predicate?;
        if next != self.pc {
            return None;
        }
        if matches!(predicate, Predicate::Logical | Predicate::MoveQuick(..)) {
            // Logical operations clear both carry and overflow.
            return match cc {
                2 | 3 => Some((Test::Eq, NZ, ZERO)),
                10..=13 => Some((Test::Lt, NZ, ZERO)),
                14 | 15 => Some((Test::Ge, ZERO, NZ)),
                _ => None,
            };
        }
        if matches!(cc, 10 | 11) {
            return Some((Test::Lt, NZ, ZERO));
        }
        let rhs = match predicate {
            Predicate::Compare => P,
            Predicate::Immediate(0) => ZERO,
            Predicate::Immediate(k) if matches!(cc, 2 | 3 | 12..=15) => {
                self.li(P, k);
                P
            }
            _ => return None,
        };
        match cc {
            2 | 3 => Some((Test::Geu, rhs, T)),
            4 | 5 => Some((Test::Ltu, T, rhs)),
            12 | 13 => Some((Test::Lt, T, rhs)),
            14 | 15 => Some((Test::Ge, rhs, T)),
            _ => None,
        }
    }

    pub(super) fn branch(&mut self, cc: u32, target: u32) -> Option<()> {
        if target & 1 != 0 || target >= self.end {
            return None;
        }
        if self.classic.is_some() {
            self.cost = 10
        }
        if cc == 1 {
            self.push_address(self.base + self.next)?;
        }
        self.charge();
        let cond = match cc {
            _ if let Some(cond) = self.direct_condition(cc) => cond,
            0 | 1 => {
                self.link(target);
                return Some(());
            }
            2 | 3 => {
                self.andi(T, CV, 1);
                self.seqz(V, NZ);
                self.or(T, T, V);
                (Test::Ne, T, ZERO)
            }
            4 | 5 => {
                self.andi(T, CV, 1);
                (Test::Ne, T, ZERO)
            }
            6 | 7 => (Test::Eq, NZ, ZERO),
            8 | 9 => {
                self.andi(T, CV, 2);
                (Test::Ne, T, ZERO)
            }
            10 | 11 => {
                self.xor(T, NZ, CV);
                (Test::Lt, T, ZERO)
            }
            12..=15 => {
                // Signed comparison: N xor V, optionally combined with Z.
                self.slli(T, CV, 30);
                self.xor(T, T, NZ);
                self.xor(T, T, CV);
                if cc >= 14 {
                    self.seqz(V, NZ);
                    self.sub(V, ZERO, V);
                    self.or(T, T, V);
                }
                (Test::Lt, T, ZERO)
            }
            _ => return None,
        };
        let (skip, a, b) = cond;
        self.conditional(skip.when(cc & 1 == 0), a, b, target);
        if self.classic.is_some() {
            // The untaken path takes 8 clocks with a byte displacement, 12 with a word.
            self.addi(LEFT, LEFT, if self.next - self.pc == 2 { 2 } else { -2 });
        }
        Some(())
    }

    // ADD.W/SUB.W Ds,Dd followed by DBRA Dc back to the arithmetic.
    // The entry guard already reserved four clocks. Keep one ordinary
    // arithmetic operation to establish all flags, including X, and leave
    // the terminal DBRA to the normal path. Only distinct registers qualify.
    pub(super) fn accumulate(&mut self, op: u32) {
        let (Some(branch), Some(0xfffc)) = (self.peek(self.pc + 2), self.peek(self.pc + 4)) else {
            return;
        };
        if branch & 0xfff8 != 0x51c8 {
            return;
        }
        let src = D.at(op);
        let dst = D.at(op >> 9);
        let count = D.at(branch);
        if src == dst || count == src || count == dst {
            return;
        }
        self.li(V, 12);
        self.divu(P, LEFT, V);
        self.zx(T, count, 1);
        self.minu(P, P, T);
        self.sub(count, count, P);
        self.mul(V, P, V);
        self.sub(LEFT, LEFT, V);
        if cfg!(feature = "m68k-jit-check") {
            self.lw(T, SP, 68);
            self.sh1add(T, P, T);
            self.sw(T, SP, 68);
        }
        self.mul(V, P, src);
        if op >> 12 == 9 {
            self.sub(V, dst, V)
        } else {
            self.add(V, dst, V)
        }
        self.merge(dst, V, 1);
    }

    /// Bcc, BRA and BSR.
    pub(super) fn conditional_branch(&mut self, i: Opcode) -> Option<()> {
        let disp = match i.op & 255 {
            0 => signed_half(self.fetch()?),
            255 => return None,
            _ => signed_byte(i.op),
        };
        let target = (self.pc + 2).wrapping_add_signed(disp);
        self.branch((i.op >> 8) & 15, target)
    }

    /// RTS, JSR (An), JMP (An) and JMP d8(PC,Xn), whose target is known only
    /// when they run.
    pub(super) fn indirect_jump(&mut self, i: Opcode) -> Option<()> {
        let is_return = i.op == 0x4e75;
        if is_return && self.anchor.is_some() {
            self.addr(31, 2)?;
            // The normal stack is long-aligned in data RAM.
            // Use the stricter store guard for a single LW.
            self.pointer(2, true);
            self.aligned = true;
            self.load_raw(2);
            if self.predict_return() {
                return Some(());
            }
            self.rev8(V, V);
        } else if is_return {
            self.read(31, 2)?;
        } else if i.op == 0x4efb {
            self.addr(59, 2)?;
            self.mov(V, EA);
        } else {
            self.mov(V, i.ar);
        }
        if self.base == 0 {
            self.mov(P, V);
        } else {
            self.sub(P, V, BASE);
        }
        if matches!(i.op, 0x4ed0..=0x4ed7 | 0x4efb) && self.predict_jump() {
            return Some(());
        }
        // Rotate bit zero into the high bits checked for range.
        self.rori(T, P, 1);
        if self.end.is_power_of_two() {
            self.srli(T, T, self.end.trailing_zeros() - 1);
            self.require(Test::Eq, T, ZERO);
        } else {
            // ROR 1 places an odd PC above any valid halfword index.
            self.li(EA, self.end / 2);
            self.require(Test::Ltu, T, EA);
        }
        if is_return {
            self.advance(31, 2);
        } else if i.op & 0xfff8 == 0x4e90 {
            // JSR (An) uses the old An even for JSR (A7).
            // Validate target and stack before committing either.
            self.push_address(self.base + self.next)?;
        }
        self.charge();
        self.jump_to(self.dispatch);
        Some(())
    }

    /// DBRA and DBEQ.
    pub(super) fn loop_branch(&mut self, i: Opcode) -> Option<()> {
        let r = i.r;
        let disp = signed_half(self.fetch()?);
        let target = (self.pc + 2).wrapping_add_signed(disp);
        if target >= self.end || target & 1 != 0 {
            return None;
        }
        if target == self.pc && i.op & 0x0f00 == 0x100 {
            self.wait_loop(r, target);
            return Some(());
        }
        self.charge();
        // DBEQ skips decrement and branch when Z is set.
        if i.op & 0x0f00 == 0x700 {
            if self.next >= self.end {
                return None;
            }
            self.conditional(Test::Ne, NZ, ZERO, self.next);
        }
        self.zx(P, r, 1);
        // Only the terminal decrement can borrow from bit 16.
        self.skip(Test::Eq, P, ZERO, 2);
        self.addi(r, r, -1);
        self.link(target);
        self.li(T, 65535);
        self.or(r, r, T);
        if self.classic.is_some() {
            self.addi(LEFT, LEFT, -4);
        }
        Some(())
    }

    // DBRA to itself. Include the step crossing the deadline.
    fn wait_loop(&mut self, r: Reg, target: u32) {
        self.addi(T, LEFT, -1);
        if self.classic.is_some() {
            self.li(V, 10);
            self.divu(T, T, V);
        } else {
            self.srli(T, T, 3);
        }
        self.zx(P, r, 1);
        self.minu(T, T, P);
        self.addi(T, T, 1);
        if self.anchor.is_none() && !self.cache_status() {
            self.add(STEPS, STEPS, T);
        } else if cfg!(feature = "m68k-jit-check") {
            self.lw(V, SP, 68);
            self.add(V, V, T);
            self.sw(V, SP, 68);
        }
        self.sub(V, r, T);
        if self.classic.is_some() {
            self.li(P, 10);
            self.mul(T, T, P);
        } else {
            self.slli(T, T, 3);
        }
        self.sub(LEFT, LEFT, T);
        self.merge(r, V, 1);
        self.sx(V, r, 1);
        self.addi(V, V, 1);
        self.conditional(Test::Eq, V, ZERO, target);
        if self.classic.is_some() {
            self.addi(LEFT, LEFT, -4);
        }
    }
}
