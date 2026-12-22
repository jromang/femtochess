//! Pay once for consecutive hot blocks. Every other arrival, including
//! a jump to an interior PC, still goes through an ordinary block.
use super::{A, BASE, Builder, EA, FRAME, LEFT, LIMIT, RAM, Resume, TraceMode};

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

    pub(super) fn extend_budget(
        &mut self,
        previous: Option<Budget>,
        pc: u32,
        mode: TraceMode,
    ) -> Option<Budget> {
        let block = self.fixed_budget(pc)?;
        let Some(mut head) = previous.filter(|h| {
            h.cost + block.cost <= 128
                && self
                    .guards
                    .get(h.guard)
                    .is_some_and(|g| g.site == h.site + 1)
        }) else {
            return Some(block);
        };
        // Any branch to this PC must use a separate, fully checked entry.
        // Leave the slot empty for the ordinary linear pass.
        self.code[1 + pc as usize / 2] = 0;
        self.code[block.site] = 0x13;
        self.erase_guard(block.guard);
        head.cost += block.cost;
        self.code[head.site] = debit(head.cost);
        self.guards[head.guard].recovery.resume = Resume::Cold(head.pc);
        for guard in &mut self.guards[head.guard..block.guard] {
            guard.recovery.pending = guard.recovery.pending.wrapping_sub(block.cost);
        }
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
