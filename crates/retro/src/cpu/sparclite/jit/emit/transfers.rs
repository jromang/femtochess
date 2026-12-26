//! Branches, calls and jumps, with the instruction in their delay slot, and the loops that wait.
#[cfg(feature = "sparc-jit-check")]
use super::COUNT;
use super::{
    BASE, Builder, CALLER, CY, Emitter, FRAME, GLOBAL, LEFT, NZ, OV, PC, Reg, T, TEXT, Test, X, Y,
    ZERO, branch_distance, movable_slot, small,
};

impl Builder {
    // RV32 condition for the untaken path. The original flags remain
    // live for the delay slot and subsequent branches.
    fn untaken(&mut self, cond: u32) -> (Test, Reg) {
        let (test, r) = match cond & 7 {
            0 => (Test::Eq, ZERO),
            1 => (Test::Ne, NZ),
            2 | 3 => {
                self.xor(X, NZ, OV);
                if cond & 7 == 2 {
                    self.seqz(Y, NZ);
                    self.sub(Y, ZERO, Y);
                    self.or(X, X, Y);
                }
                (Test::Ge, X)
            }
            4 => {
                self.seqz(X, NZ);
                self.or(X, X, CY);
                (Test::Eq, X)
            }
            5 => (Test::Eq, CY),
            6 => (Test::Ge, NZ),
            _ => (Test::Ge, OV),
        };
        (test.when(cond & 8 == 0), r)
    }

    // A poll is one or two loads of ordinary RAM, each followed by a
    // comparison and a branch. The second load may be in the first
    // branch's delay slot. The sole destination is overwritten on every
    // iteration and cannot alias the base. IRQ and host activity cannot
    // change during this slice. Execute the first iteration, then charge
    // whole identical iterations. Leave partial iterations to step().
    pub(super) fn poll(&mut self, code: &[u32]) -> bool {
        if code.len() < 8 {
            return false;
        }
        let reg = code[0] >> 25 & 31;
        if reg == 3 || reg == 0 {
            return false;
        }
        let test = |load: u32, cmp: u32, branch: u32| {
            let op = load >> 19 & 63;
            load >> 30 == 3
                && matches!(op, 0..=2)
                && load >> 14 & 31 == 3
                && load >> 25 & 31 == reg
                && small(load).is_some_and(|k| {
                    k & (match op {
                        0 => 3,
                        1 => 0,
                        _ => 1,
                    }) == 0
                })
                && cmp >> 25 == 64
                && matches!(cmp >> 19 & 63, 17 | 20)
                && cmp >> 14 & 31 == reg
                && cmp & 8192 != 0
                && branch >> 30 == 0
                && branch >> 22 & 7 == 2
                && matches!(branch >> 25 & 15, 1 | 9)
        };
        if !test(code[0], code[1], code[2]) {
            return false;
        }
        let dual = code[3] != 0x01000000;
        // What the last branch goes back over, and all of the loop.
        let (back, last) = if dual {
            (5, &code[5..])
        } else {
            (2, &code[2..])
        };
        let steps = back + 2;
        let branch = last[0];
        if last[1] != 0x01000000 || branch & 0x3fffff != 0x400000 - back {
            return false;
        }
        let alt = self
            .pc
            .wrapping_add(8)
            .wrapping_add(branch_distance(code[2]));
        if dual && (!test(code[3], code[4], branch) || code[2] & (1 << 29) != 0 || alt >= TEXT) {
            return false;
        }
        let cycles = if dual { 9 } else { 5 };
        self.li(T, cycles);
        self.guard(Test::Ge, LEFT, T);
        self.guard(Test::Ne, GLOBAL, ZERO);
        self.simple(code[0]);
        self.simple(code[1]);
        if dual {
            self.simple(code[3]);
            let (untaken, r) = self.untaken(code[2] >> 25);
            let over = self.code.hole();
            self.charge(6, 4);
            self.link(alt);
            self.code.branch_here(over, untaken, r, ZERO);
            self.simple(code[4]);
        }
        let (untaken, r) = self.untaken(branch >> 25);
        let over = self.code.hole();
        self.li(X, cycles);
        #[cfg(feature = "sparc-jit-check")]
        {
            self.divu(Y, LEFT, X);
            self.li(T, steps);
            self.mul(Y, Y, T);
            self.add(COUNT, COUNT, Y);
        }
        self.remu(LEFT, LEFT, X);
        self.link(self.pc);
        self.code.branch_here(over, untaken, r, ZERO);
        self.charge(cycles, steps - ((branch >> 29) & 1));
        self.link(self.pc + 4 * steps);
        true
    }

    pub(super) fn fixed_branch(&mut self, w: u32, dest: u32, after: u32, slot: u32) {
        let annul = w & (1 << 29) != 0;
        if !annul && slot != 0x01000000 {
            debug_assert!(movable_slot(slot));
            let cost = self.simple(slot);
            debug_assert_eq!(cost, Some(1));
        }
        let (untaken, r) = self.untaken(w >> 25 & 15);
        let over = self.code.hole();
        // Only a taken branch executes an annulled delay slot. Its
        // operands may overwrite the flags consulted by the branch.
        if annul && slot != 0x01000000 {
            let cost = self.simple(slot);
            debug_assert_eq!(cost, Some(1));
        }
        self.link(dest);
        self.code.branch_here(over, untaken, r, ZERO);
        #[cfg(feature = "sparc-jit-check")]
        if w & (1 << 29) != 0 {
            self.addi(COUNT, COUNT, -1);
        }
        self.link(after);
    }

    pub(super) fn translate(&mut self, w: u32, delay: Option<u32>) -> bool {
        let branch = w >> 30 == 0 && w >> 22 & 7 == 2;
        let call = w >> 30 == 1;
        let jump = w >> 30 == 2 && (w >> 19) & 63 == 56 && w >> 25 & 31 == 0;
        if !branch && !call && !jump {
            let Some(cost) = self.simple(w) else {
                return false;
            };
            self.charge(cost, 1);
            return true;
        }
        let cond = if branch { w >> 25 & 15 } else { 8 };
        let annul = branch && w & (1 << 29) != 0;
        let off = if branch { branch_distance(w) } else { w << 2 };
        let dest = self.pc.wrapping_add(off);
        if (!jump && dest >= TEXT) || self.pc + 8 >= TEXT {
            return false;
        }
        // An empty delay slot costs one cycle even when annulled.
        if branch && delay == Some(0x01000000) && cond != 8 {
            self.li(T, 1);
            self.guard(Test::Lt, T, LEFT);
            self.charge(2, 2);
            self.fixed_branch(w, dest, self.pc + 8, 0x01000000);
            return true;
        }
        let (untaken, r) = self.untaken(cond);
        let over = (cond != 8).then(|| self.code.hole());
        if jump {
            let a = self.read(w >> 14 & 31, X);
            let b = self.operand(w);
            self.add(PC, a, b);
            self.li(T, BASE);
            self.sub(PC, PC, T);
            self.andi(Y, PC, 3);
            self.guard(Test::Eq, Y, ZERO);
        }
        if annul && cond == 8 {
            self.charge(2, 1);
        } else {
            // A linked transfer includes its delay instruction. When a
            // deadline falls between them the interpreter owns both PCs.
            let Some(slot) = delay else { return false };

            let cost = if jump { 2 } else { 1 };
            self.li(T, cost);
            self.guard(Test::Lt, T, LEFT);
            if call {
                self.sw(CALLER, FRAME, 44);
                self.li(CALLER, BASE + self.pc);
            }
            self.in_call = call;
            self.in_jump = jump;
            let extra = self.simple(slot);
            self.in_jump = false;
            self.in_call = false;
            let Some(extra) = extra else { return false };
            self.charge(cost + extra, 2);
        }
        if jump {
            self.jump_to(self.dispatch);
        } else {
            self.link(dest);
        }
        if let Some(over) = over {
            self.code.branch_here(over, untaken, r, ZERO);
            if annul {
                self.charge(2, 1);
                self.link(self.pc + 8);
            } else {
                self.charge(1, 1);
            }
        }
        true
    }
}
