//! Place hot blocks together, optionally sharing their deadline checks.
use super::{
    Builder, SideExits, TraceMode,
    order::{ORDER, SHARE},
};

impl Builder<'_> {
    pub(super) fn ordered_pass(&mut self, targets: &[bool], mode: TraceMode) -> Option<usize> {
        // Remember the end decoded from this image, never from the profile.
        let mut ends = Vec::new();
        ends.try_reserve_exact(targets.len()).ok()?;
        ends.resize(targets.len(), 0u16);
        let variant = mode;
        let mode = variant.placement();
        let scans = if variant.forward() {
            TraceMode::Walk
        } else {
            variant
        };
        let threshold = match mode {
            TraceMode::Budget
            | TraceMode::Reuse
            | TraceMode::Pairs
            | TraceMode::Mono
            | TraceMode::Multi
            | TraceMode::Split
            | TraceMode::Islands
            | TraceMode::Cluster
            | TraceMode::Fanout
            | TraceMode::Delayed
            | TraceMode::Fused => 75,
            TraceMode::WideBudget => 50,
            _ => 101,
        };
        self.outline = matches!(mode, TraceMode::Islands | TraceMode::Cluster);
        self.split_misses = matches!(mode, TraceMode::Split | TraceMode::Cluster);
        let mut previous = None;
        let mut covered = 0..0;
        for (i, &offset) in ORDER.iter().enumerate() {
            let pc = u32::from(offset);
            if covered.contains(&pc) {
                continue;
            }
            covered = 0..0;
            if (variant == TraceMode::Counted || variant.long_counted())
                && let Some((counter, target)) = super::budget::counted(self.text, pc)
            {
                self.counted_branch(pc, counter, target, previous.take(), variant)?;
                ends[usize::from(offset) / 2] = (pc + 4) as u16;
                if ORDER.get(i + 1).copied() != Some(offset + 4) {
                    self.continue_at(pc + 4);
                }
                continue;
            }
            if let Some(sequence) = self.sequence(pc, scans) {
                if let Some(head) = previous.take() {
                    self.finish_run(head, variant);
                }
                let end = self.emit_sequence(pc, sequence)?;
                ends[usize::from(offset) / 2] = end as u16;
                // The sequence links both exits. Interior entries still
                // get ordinary translations in the missing-label pass.
                covered = pc..end;
                continue;
            }
            let start = self.code.len();
            self.predictions = super::returns::targets(mode, offset);
            let next = self.translate(pc, targets)?;
            self.predictions = &[];
            ends[usize::from(offset) / 2] = next as u16;
            let following = ORDER.get(i + 1).copied().map(u32::from);
            if threshold <= 100 {
                let current = self.extend_budget(previous.take(), pc, variant);
                if SHARE[i] >= threshold
                    && current.is_some()
                    && let Some(dest) = following
                    && self.budget_edge(dest, targets, mode)
                {
                    previous = current;
                    continue;
                }
                if let Some(head) = current {
                    self.finish_run(head, variant);
                }
            }
            if Some(next) == following {
                continue;
            }
            // If the taken edge now falls through, reverse just the final
            // Bcc. Its unresolved jump now goes to the old fallthrough.
            if let Some((site, target, true)) = self.links.last_mut()
                && *site > start
                && *site + 1 == self.code.len()
                && Some(*target) == following
                && next < self.text.len() as u32
            {
                self.code[*site - 1] ^= 0x1000;
                *target = next;
            } else {
                self.continue_at(next);
            }
        }
        self.exits(true)?;
        let ordered_end = self.code.len();
        self.outline = false;
        self.split_misses = false;
        // Fill all the gaps using exactly the ordinary linear scan. Link
        // into a placed run once, even if it contains many guest blocks.
        let mut pc = 0;
        let mut falls_through = false;
        while pc < self.text.len() as u32 {
            let end = ends[pc as usize / 2];
            if end != 0 && self.code[1 + pc as usize / 2] != 0 {
                if falls_through {
                    self.link(pc);
                }
                pc = u32::from(end);
                falls_through = false;
            } else {
                pc = self.translate(pc, targets)?;
                falls_through = true;
            }
        }
        self.bail(self.text.len() as u32);
        if !self.deferred.is_empty() {
            // Resolve pending short branches before appending distant code.
            self.exits(true)?;
        }
        // The preceding bail prevents fallthrough into the recovery code.
        // Leave normal branch and ROM retry destinations in place.
        for (site, recovery) in std::mem::take(&mut self.deferred) {
            if self.code.len() + Self::MAX_EXIT_WORDS > super::MAX_WORDS {
                return None;
            }
            self.code[site] = super::jal((self.code.len() - site) as i32 * 4);
            self.recover(recovery);
        }
        if threshold <= 100 {
            self.fallbacks(targets)?;
        }
        Some(ordered_end)
    }
}

// Use the RV32C bank for the address, base, value and D3. The mapping is
// a bijection. The prologue has consumed the arguments and saved the ABI
// registers before this range, and the epilogue restores them afterwards.
// PC and T keep their roles for tier handoffs and indirect jumps.
pub(super) fn dense(words: &mut [u32]) -> Option<()> {
    for w in words {
        let field = |shift: u32| {
            let r = (*w >> shift) & 31;
            let to = match r {
                5 => 14,
                14 => 5,
                6 => 15,
                15 => 6,
                7 => 13,
                13 => 7,
                9 => 19,
                19 => 9,
                _ => r,
            };
            (r ^ to) << shift
        };
        *w ^= match *w & 127 {
            0x33 => field(7) | field(15) | field(20),
            0x03 | 0x13 | 0x67 => field(7) | field(15),
            0x23 | 0x63 => field(15) | field(20),
            0x37 | 0x6f => field(7),
            // P4 loads and stores for q0..q3 use dense EA (a5) and V (a3).
            0x1f if matches!(*w & !(3 << 10), super::LOAD_Q0 | super::STORE_Q0) => 0,
            _ => return None,
        };
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rv32::{compact, jal};

    #[test]
    fn default_layout_only_reorders_the_fidelity_search_window() {
        let text = vec![0xff; 0x4000];
        let entry = |base, anchor, rom| {
            super::super::compile(&text, base, base, rom, anchor, 0, None)
                .expect("synthetic 68040 window")
                .0[1]
        };
        let base = 0x101_8000;
        let anchor = Some(base + 0x4ce0);
        // The prologue itself depends on the map. Compare the PC zero
        // offset with a linear translation of exactly the same window.
        let offsets = || {
            [
                entry(base, anchor, true),
                entry(base, None, true),
                entry(base - 0x4000, anchor, true),
                entry(base, anchor, false),
            ]
        };
        let default = offsets();
        TraceMode::Baseline.select();
        let linear = offsets();
        TraceMode::DEFAULT.select();
        assert!(default[0] > linear[0]);
        assert_eq!(default[1..], linear[1..]);
    }

    #[test]
    fn miss_and_recovery_paths_shrink_the_ordered_prefix() {
        use TraceMode::{Cluster, Islands, Multi, Split};
        let mut text = vec![0xff; 0x4000];
        for &entry in ORDER {
            if !super::super::returns::targets(Multi, entry).is_empty() {
                let i = usize::from(entry);
                text[i..i + 2].copy_from_slice(&0x4e75u16.to_be_bytes());
            }
        }
        // PC zero starts the ordinary linear scan after the hot blocks.
        assert!(!ORDER.contains(&0));
        let prefix = |mode: TraceMode| {
            let saved = TraceMode::current();
            mode.select();
            let base = 0x101_8000;
            let image =
                super::super::compile(&text, base, base, true, Some(base + 0x4ce0), 0, None);
            saved.select();
            image.unwrap().0[1]
        };
        let [multi, split, islands, cluster] = [Multi, Split, Islands, Cluster].map(prefix);
        assert!(split < multi && islands < multi);
        assert!(cluster < split && cluster < islands);
    }

    #[test]
    fn hints_are_unique_even_labels_in_the_ram_window() {
        assert_eq!(SHARE.len(), ORDER.len());
        assert_eq!(SHARE.last(), Some(&0));
        assert!(SHARE.iter().all(|&share| share <= 100));
        let mut seen = [false; 8192];
        for &offset in ORDER {
            assert_eq!(offset % 2, 0);
            let slot = &mut seen[usize::from(offset) / 2];
            assert!(!*slot);
            *slot = true;
        }
    }

    #[cfg(not(target_arch = "riscv32"))]
    #[test]
    fn p4_copy_loops_preserve_the_scalar_layout() {
        use TraceMode::{Burst, CompactBurst, LongCounted, Stream};
        let mut text = vec![0xff; 0x4000];
        text[..2].copy_from_slice(&[0x74, 3]);
        text[2..34].as_chunks_mut::<2>().0.fill([0x22, 0xd8]);
        text[34..38].copy_from_slice(&[0x51, 0xca, 0xff, 0xde]);
        let base = 0x101_8000;
        let size = |mode: TraceMode| {
            let saved = TraceMode::current();
            mode.select();
            let (mut code, _) = super::super::compile(
                &text,
                base,
                base,
                true,
                Some(base + 0x4ce0),
                super::super::HASH_BYTES,
                None,
            )
            .unwrap();
            saved.select();
            if !cfg!(target_feature = "c") {
                compact::relax(&mut code, text.len() / 2).unwrap();
            }
            let bytes: &[u8] = bytemuck::cast_slice(&code);
            let block = &bytes[4 + code[1] as usize..4 + code[20] as usize];
            let transfers: Vec<_> = block
                .windows(4)
                .step_by(2)
                .map(|w| u32::from_le_bytes(w.try_into().unwrap()))
                .filter(|w| matches!(w & !(3 << 10), 0x0313_809f | 0x8312_809f))
                .collect();
            let burst = [
                0x0313_809f,
                0x0313_849f,
                0x0313_889f,
                0x0313_8c9f,
                0x8312_809f,
                0x8312_849f,
                0x8312_889f,
                0x8312_8c9f,
            ];
            match mode {
                Stream => assert_eq!(transfers, [burst[0], burst[4]].repeat(8)),
                Burst | CompactBurst => assert_eq!(transfers, burst.repeat(2)),
                _ => assert!(transfers.is_empty()),
            }
            block.len()
        };
        let [scalar, stream, burst, compact] = [LongCounted, Stream, Burst, CompactBurst].map(size);
        assert_eq!([stream, burst, compact + 8], [scalar; 3]);
    }

    #[test]
    fn p4_postincrements_use_the_same_pointers_as_scalar_copies() {
        use super::super::{EA, LOAD_Q0, STORE_Q0, V};
        let mut code = [0x13 | EA << 15, 0x13 | V << 15, LOAD_Q0, STORE_Q0];
        dense(&mut code).unwrap();
        assert_eq!(code[0] >> 15, 15);
        assert_eq!(code[1] >> 15, 13);
        assert_eq!(code[2..], [0x0313_809f, 0x8312_809f]);
        assert_eq!(dense(&mut [LOAD_Q0 ^ (1 << 20)]), None);
    }

    #[test]
    fn renamed_registers_compress_without_changing_immediates() {
        let sub = 0x40000033 | 6 << 7 | 6 << 15 | 5 << 20;
        let combine = 0x6033 | 19 << 7 | 19 << 15 | 7 << 20;
        let branch = compact::branch(0x7063 | 6 << 15 | 15 << 20, (-312i32) as u32);
        let load = 0x4003 | 7 << 7 | 6 << 15 | 0x805 << 20;
        let store = 0x2023 | 7 << 20 | 6 << 15 | 14 << 7;
        let jump = jal(-812);
        let original = [sub, combine, branch, load, store, jump];
        let mut code = original;
        dense(&mut code).unwrap();
        let packed_words = |ops: &[u32]| {
            let mut image = vec![jal(4), ops[0], ops[1], 0x8067];
            compact::relax(&mut image, 0).unwrap();
            image.len()
        };
        assert_eq!(packed_words(&original), 4);
        assert_eq!(packed_words(&code), 3);
        assert_eq!(
            code[2],
            compact::branch(0x7063 | 15 << 15 | 6 << 20, (-312i32) as u32)
        );
        assert_eq!(code[3], 0x4003 | 13 << 7 | 15 << 15 | 0x805 << 20);
        assert_eq!(code[4], 0x2023 | 13 << 20 | 15 << 15 | 14 << 7);
        assert_eq!(code[5], jump);
        dense(&mut code).unwrap();
        assert_eq!(original, code);
        assert_eq!(dense(&mut [0xffff_ffff]), None);
    }
}
