//! Pay once for consecutive hot blocks. Every other arrival, including
//! a jump to an interior PC, still goes through an ordinary block.
use super::{
    A, Alu, BASE, Builder, D, EA, Emitter, Error, FRAME, Inst, LEFT, LIMIT, P, RAM, Reg, Resume, T,
    Test, TraceMode, Word, ZERO, index, signed_half,
};

#[derive(Clone, Copy)]
pub(super) struct Budget {
    site: usize,
    guard: usize,
    cost: u32,
    pc: u32,
}

/// The instruction that pays for a block.
pub(super) fn debit(cost: u32) -> Result<Inst, Error> {
    Inst::addi(LEFT, LEFT, cost.wrapping_neg())
}

fn same(word: Word, inst: Result<Inst, Error>) -> bool {
    inst.is_ok_and(|inst| word == inst.into())
}

// A DBRA has fixed cost except for the self-loop shortcut. Check the
// displacement in the current image before using any placement hint.
pub(super) fn counted(text: &[u8], pc: u32) -> Option<(Reg, u32)> {
    let &[0x51, op @ 0xc8..=0xcf, hi, lo, ..] = text.get(pc as usize..)? else {
        return None;
    };
    let disp = signed_half(u32::from(u16::from_be_bytes([hi, lo])));
    let target = (pc + 2).wrapping_add_signed(disp);
    (target != pc && target.is_multiple_of(2) && (target as usize) < text.len())
        .then_some((D.at(u32::from(op)), target))
}

impl Builder<'_> {
    // Removing a guard moves the indices used by subsequent ROM retries.
    pub(super) fn erase_guard(&mut self, index: usize) {
        let guard = self.guards.remove(index);
        self.code[guard.site] = Word::NOP;
        for g in &mut self.guards[index..] {
            if let Some(probe) = &mut g.recovery.rom_probe {
                *probe -= 1;
            }
        }
    }

    fn fixed_budget(&self, pc: u32) -> Option<Budget> {
        let site = self.code.entry(index(pc))?;
        if !self.prepay || !same(self.code[site], debit(self.cost)) {
            return None;
        }
        let guard = self.guards.iter().rposition(|g| g.site == site + 1)?;
        // Variable trip counts (including the arithmetic/DBRA shortcut)
        // may inspect or spend the remaining clocks inside a block.
        if self.code[site + 2..]
            .iter()
            .any(|word| (word.reads() | word.writes()) & LEFT.bit() != 0)
        {
            return None;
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
        self.code.replace(head.site, debit(head.cost));
        self.guards[head.guard].recovery.resume = Resume::Cold(head.pc);
        for guard in &mut self.guards[head.guard..end] {
            guard.recovery.pending = guard.recovery.pending.wrapping_sub(extra);
        }
    }

    pub(super) fn counted_branch(
        &mut self,
        pc: u32,
        counter: Reg,
        target: u32,
        previous: Option<Budget>,
        mode: TraceMode,
    ) -> Result<(), Error> {
        self.room(1024)?;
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
        self.flush_exits();
        if shared.is_none() {
            self.code.set_entry(index(pc), Some(self.code.len()));
            self.pending = 0;
            self.prior = 0;
            // A standalone DBRA can start with one clock remaining.
            self.require_or_resume(Test::Lt, ZERO, LEFT, Resume::Interpret(pc));
            self.addi(LEFT, LEFT, -8);
        }
        self.steps(1);
        // Test the old low word after decrementing the whole register.
        // On the last trip restore the borrow from the high word.
        self.zx(P, counter, 1);
        self.addi(counter, counter, -1);
        self.conditional(Test::Eq, P, ZERO, target);
        self.li(T, 1 << 16);
        self.add(counter, counter, T);
        Ok(())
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
        self.code.set_entry(index(pc), None);
        self.code[block.site] = Word::NOP;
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
            let word = self.code[at];
            if matches!(word.inst(), Inst::Branch { .. })
                && let Some(guard) = self.guards.get(i).filter(|g| g.site == at)
            {
                let key = match word.inst() {
                    Inst::Branch {
                        test: Test::Eq,
                        rs1: FRAME,
                        rs2: ZERO,
                        ..
                    } => Some(FRAME),
                    Inst::Branch {
                        test: Test::Geu,
                        rs1: EA,
                        rs2: LIMIT,
                        ..
                    } if guard.recovery.rom_probe.is_none() => address,
                    _ => None,
                };
                if let Some(reg) = key {
                    if valid & reg.bit() != 0 {
                        self.erase_guard(i);
                        continue;
                    }
                    valid |= reg.bit();
                }
                i += 1;
            } else if word.is_plain() {
                let written = word.writes();
                valid &= !written;
                if address.is_some_and(|reg| written & reg.bit() != 0) {
                    address = None;
                }
                if written & EA.bit() != 0 {
                    address = match word.inst() {
                        Inst::Alu {
                            op: Alu::Sub,
                            rs1,
                            rs2: BASE,
                            ..
                        } if A.contains(rs1) => Some(rs1),
                        _ => None,
                    };
                }
                if written & (BASE.bit() | LIMIT.bit() | RAM.bit()) != 0 {
                    break;
                }
            } else {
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
        assert_eq!(decode(0x51c8, -4), Some((D.at(0), 0)));
        assert_eq!(decode(0x51cf, 2), Some((D.at(7), 6)));
        assert_eq!(decode(0x57c8, 2), None);
        for disp in [-6, -2, 1, 4] {
            assert_eq!(decode(0x51c8, disp), None);
        }
        assert_eq!(counted(&[0x51, 0xc8, 0], 0), None);
    }
}
