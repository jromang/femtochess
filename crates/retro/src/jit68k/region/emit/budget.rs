//! Pay once for consecutive hot blocks. Every other arrival, including
//! a jump to an interior PC, still goes through an ordinary block.
use super::{
    A, BASE, Builder, D, EA, Emitter, FRAME, LEFT, LIMIT, MAX_WORDS, P, RAM, Resume, T, TraceMode,
};

#[derive(Clone, Copy)]
pub(super) struct Budget {
    site: usize,
    guard: usize,
    cost: u32,
    pc: u32,
}

fn debit(cost: u32) -> u32 {
    0x13 | LEFT << 7 | LEFT << 15 | cost.wrapping_neg() << 20
}

// A DBRA has fixed cost except for the self-loop shortcut. Check the
// displacement in the current image before using any placement hint.
pub(super) fn counted(text: &[u8], pc: u32) -> Option<(u32, u32)> {
    let &[0x51, op @ 0xc8..=0xcf, hi, lo, ..] = text.get(pc as usize..)? else {
        return None;
    };
    let disp = i32::from(i16::from_be_bytes([hi, lo]));
    let target = (pc + 2).wrapping_add_signed(disp);
    (target != pc && target.is_multiple_of(2) && target < text.len() as u32)
        .then_some((D + u32::from(op & 7), target))
}

impl Builder<'_> {
    // Removing a guard moves the indices used by subsequent ROM retries.
    pub(super) fn erase_guard(&mut self, index: usize) {
        let guard = self.guards.remove(index);
        self.code[guard.site] = 0x13;
        for g in &mut self.guards[index..] {
            if let Some(probe) = &mut g.recovery.rom_probe {
                *probe -= 1;
            }
        }
    }

    fn fixed_budget(&self, pc: u32) -> Option<Budget> {
        let site = 1 + self.code[1 + pc as usize / 2] as usize / 4;
        if !self.prepay || self.code[site] != debit(self.cost) {
            return None;
        }
        let guard = self.guards.iter().rposition(|g| g.site == site + 1)?;
        // Variable trip counts (including the arithmetic/DBRA shortcut)
        // may inspect or spend the remaining clocks inside a block.
        for &w in &self.code[site + 2..] {
            if matches!(w & 127, 3 | 0x13 | 0x23 | 0x33 | 0x63 | 0x67) && w >> 15 & 31 == LEFT
                || matches!(w & 127, 0x23 | 0x33 | 0x63) && w >> 20 & 31 == LEFT
                || matches!(w & 127, 3 | 0x13 | 0x33 | 0x37) && w >> 7 & 31 == LEFT
            {
                return None;
            }
        }
        Some(Budget {
            site,
            guard,
            cost: self.cost,
            pc,
        })
    }

    fn can_extend(&self, head: Budget, extra: u32, mode: TraceMode) -> bool {
        let limit = if mode == TraceMode::LongBudget || mode.long_counted() {
            384
        } else {
            128
        };
        head.cost + extra <= limit
            && self
                .guards
                .get(head.guard)
                .is_some_and(|g| g.site == head.site + 1)
    }

    fn reserve_suffix(&mut self, head: &mut Budget, extra: u32, end: usize) {
        head.cost += extra;
        self.code[head.site] = debit(head.cost);
        self.guards[head.guard].recovery.resume = Resume::Cold(head.pc);
        for guard in &mut self.guards[head.guard..end] {
            guard.recovery.pending = guard.recovery.pending.wrapping_sub(extra);
        }
    }

    pub(super) fn counted_branch(
        &mut self,
        pc: u32,
        counter: u32,
        target: u32,
        previous: Option<Budget>,
        mode: TraceMode,
    ) -> Option<()> {
        if self.code.len() + 1024 > MAX_WORDS {
            return None;
        }
        let shared = previous.filter(|&head| self.can_extend(head, 8, mode));
        if let Some(mut head) = shared {
            // Reserve the DBRA only on the edge that reaches it. Every
            // earlier exit refunds eight more clocks. Leave its dispatch
            // slot empty for an independent entry in the linear pass.
            self.reserve_suffix(&mut head, 8, self.guards.len());
        }
        if let Some(head) = previous {
            self.finish_run(head, mode);
        }
        self.flush_exits()?;
        if shared.is_none() {
            self.code[1 + pc as usize / 2] = ((self.code.len() - 1) * 4) as u32;
            self.pending = 0;
            self.prior = 0;
            // A standalone DBRA can start with one clock remaining.
            self.require_or_resume(4, 0, LEFT, Resume::Interpret(pc));
            self.imm(LEFT, LEFT, (-8i32) as u32);
        }
        self.steps(1);
        // Test the old low word after decrementing the whole register.
        // On the last trip restore the borrow from the high word.
        self.zx(P, counter, 1);
        self.imm(counter, counter, u32::MAX);
        self.conditional(0, P, 0, target);
        self.li(T, 1 << 16);
        self.add(counter, counter, T);
        Some(())
    }

    pub(super) fn extend_budget(
        &mut self,
        previous: Option<Budget>,
        pc: u32,
        variant: TraceMode,
    ) -> Option<Budget> {
        let block = self.fixed_budget(pc)?;
        let Some(mut head) = previous.filter(|&h| self.can_extend(h, block.cost, variant)) else {
            return Some(block);
        };
        // Any branch to this PC must use a separate, fully checked entry.
        // Leave the slot empty for the ordinary linear pass.
        self.code[1 + pc as usize / 2] = 0;
        self.code[block.site] = 0x13;
        self.erase_guard(block.guard);
        self.reserve_suffix(&mut head, block.cost, block.guard);
        let mode = variant.placement();
        if mode != TraceMode::Budget {
            self.defer_clear(head.site + 2, head.guard + 1);
            self.reuse_checks(head);
            if matches!(
                mode,
                TraceMode::Pairs
                    | TraceMode::Mono
                    | TraceMode::Multi
                    | TraceMode::Split
                    | TraceMode::Islands
                    | TraceMode::Cluster
                    | TraceMode::Fanout
                    | TraceMode::Fused
            ) {
                self.pair_reads(head.site + 2, head.guard + 1);
            }
            if matches!(mode, TraceMode::Delayed | TraceMode::Fused) {
                self.defer_bytes(head.site + 2, head.guard + 1);
            }
        }
        Some(head)
    }

    pub(super) fn finish_run(&mut self, head: Budget, mode: TraceMode) {
        let mode = match mode {
            TraceMode::Scan | TraceMode::Probe | TraceMode::Walk => TraceMode::Sink,
            other => other,
        };
        if mode.forward() || matches!(mode, TraceMode::Sink | TraceMode::Narrow | TraceMode::Live) {
            // Unlike Delayed and Fused, run once after pairing all reads.
            #[cfg(any(test, feature = "board-bench", feature = "rv32-bench"))]
            if matches!(mode, TraceMode::LateByte | TraceMode::LateTest) {
                self.defer_bytes(head.site + 2, head.guard + 1);
            }
            super::live::optimize(
                &mut self.code,
                &mut self.guards[head.guard + 1..],
                head.site + 2,
                mode,
                &mut self.replay_words,
            );
        }
    }

    // Only the predicted edge reaches the next body. Preserve side exits
    // with an initially empty refund. Each appended block adds its cost.
    pub(super) fn budget_edge(&mut self, dest: u32, targets: &[bool], mode: TraceMode) -> bool {
        let start = self.guards.len();
        if !self.follow(dest, targets, mode, &mut None) {
            return false;
        }
        for g in &mut self.guards[start..] {
            g.recovery.pending = 0;
            g.recovery.prior = 0;
        }
        true
    }

    // A previous successful byte-range test remains valid until the
    // address register changes. A ROM retry can rejoin, so it proves
    // nothing about RAM. Stop at internal branches and indirect jumps.
    fn reuse_checks(&mut self, head: Budget) {
        let mut valid = 0u32;
        let mut address = None;
        let mut i = head.guard + 1;
        for at in head.site + 2..self.code.len() {
            let w = self.code[at];
            let op = w & 127;
            if op == 0x63 && self.guards.get(i).is_some_and(|g| g.site == at) {
                let key = if w == 0x63 | FRAME << 15 {
                    Some(FRAME)
                } else if w == 0x7063 | EA << 15 | LIMIT << 20
                    && self.guards[i].recovery.rom_probe.is_none()
                {
                    address
                } else {
                    None
                };
                if let Some(reg) = key {
                    if valid & (1 << reg) != 0 {
                        self.erase_guard(i);
                        continue;
                    }
                    valid |= 1 << reg;
                }
                i += 1;
            } else if matches!(op, 3 | 0x13 | 0x33 | 0x37) {
                let rd = w >> 7 & 31;
                valid &= !(1 << rd);
                if address == Some(rd) {
                    address = None;
                }
                if rd == EA {
                    let reg = w >> 15 & 31;
                    address = (reg >= A && w == 0x40000033 | EA << 7 | reg << 15 | BASE << 20)
                        .then_some(reg);
                }
                if matches!(rd, BASE | LIMIT | RAM) {
                    break;
                }
            } else if op != 0x23 {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_dbra_with_an_aligned_in_bank_target_is_fixed_cost() {
        let decode = |branch: u16, disp: i16| {
            let code = [0xffff, branch, disp as u16, 0xffff].map(u16::to_be_bytes);
            counted(code.as_flattened(), 2)
        };
        assert_eq!(decode(0x51c8, -4), Some((D, 0)));
        assert_eq!(decode(0x51cf, 2), Some((D + 7, 6)));
        assert_eq!(decode(0x57c8, 2), None);
        for disp in [-6, -2, 1, 4] {
            assert_eq!(decode(0x51c8, disp), None);
        }
        assert_eq!(counted(&[0x51, 0xc8, 0], 0), None);
    }
}
