//! Place hot blocks together, optionally sharing their deadline checks.
use super::{
    Builder, Error, Inst, Reg, SideExits, TraceMode, Word, index,
    order::{ORDER, SHARE},
};

impl Builder<'_> {
    pub(super) fn ordered_pass(
        &mut self,
        targets: &[bool],
        mode: TraceMode,
    ) -> Result<usize, Error> {
        // Where what follows each block placed here starts, as decoded from
        // this image, never from the profile.
        let mut ends: Vec<Option<u32>> = Vec::new();
        ends.try_reserve_exact(targets.len())?;
        ends.resize(targets.len(), None);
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
                ends[index(pc)] = Some(pc + 4);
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
                ends[index(pc)] = Some(end);
                // The sequence links both exits. Interior entries still
                // get ordinary translations in the missing-label pass.
                covered = pc..end;
                continue;
            }
            let start = self.code.len();
            self.predictions = super::returns::targets(mode, offset);
            let next = self.translate(pc, targets)?;
            self.predictions = &[];
            ends[index(pc)] = Some(next);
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
                && next < self.end
            {
                self.code[*site - 1] = self.code[*site - 1].inverted();
                *target = next;
            } else {
                self.continue_at(next);
            }
        }
        self.exits(true);
        let ordered_end = self.code.len();
        self.outline = false;
        self.split_misses = false;
        // Fill all the gaps using exactly the ordinary linear scan. Link
        // into a placed run once, even if it contains many guest blocks.
        let mut pc = 0;
        let mut falls_through = false;
        while pc < self.end {
            if let Some(end) = ends[index(pc)]
                && self.code.entry(index(pc)).is_some()
            {
                if falls_through {
                    self.link(pc);
                }
                pc = end;
                falls_through = false;
            } else {
                pc = self.translate(pc, targets)?;
                falls_through = true;
            }
        }
        self.bail(self.end);
        if !self.deferred.is_empty() {
            // Resolve pending short branches before appending distant code.
            self.exits(true);
        }
        // The preceding bail prevents fallthrough into the recovery code.
        // Leave normal branch and ROM retry destinations in place.
        for (site, recovery) in std::mem::take(&mut self.deferred) {
            self.room(Self::MAX_EXIT_WORDS)?;
            self.code.set_jump(site, self.code.len());
            self.recover(recovery);
        }
        if threshold <= 100 {
            self.fallbacks(targets)?;
        }
        Ok(ordered_end)
    }
}

// Use the RV32C bank for the address, base, value and D3. The mapping is
// a bijection. The prologue has consumed the arguments and saved the ABI
// registers before this range, and the epilogue restores them afterwards.
// PC and T keep their roles for tier handoffs and indirect jumps.
pub(super) fn dense(words: &mut [Word]) -> Result<(), Error> {
    for (at, word) in words.iter_mut().enumerate() {
        // The table's address and the calls are not among these instructions.
        if matches!(word.inst(), Inst::Auipc { .. } | Inst::Unresolved) {
            return Err(Error::Unresolved(at));
        }
        *word = word.renamed(compact);
    }
    Ok(())
}

fn compact(reg: Reg) -> Reg {
    const PAIRS: [(Reg, Reg); 4] = [
        (Reg::new(5), Reg::new(14)),
        (Reg::new(6), Reg::new(15)),
        (Reg::new(7), Reg::new(13)),
        (Reg::new(9), Reg::new(19)),
    ];
    for (one, other) in PAIRS {
        if reg == one {
            return other;
        }
        if reg == other {
            return one;
        }
    }
    reg
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rv32::Compiled;
    use femtochess_rv32::{Code, Emitter, Header, Test, Vector};

    /// Where in the image the entry of the text's first word is, in bytes after the table's start.
    fn first_entry(compiled: &Compiled) -> u32 {
        compiled.binary.words()[1]
    }

    #[test]
    fn default_layout_only_reorders_the_fidelity_search_window() {
        let text = vec![0xff; 0x4000];
        let entry = |base, anchor, rom| {
            first_entry(
                &super::super::compile(&text, base, base, rom, anchor, 0, None)
                    .expect("synthetic 68040 window"),
            )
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
            first_entry(&image.expect("an image"))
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
            let compiled = super::super::compile(
                &text,
                base,
                base,
                true,
                Some(base + 0x4ce0),
                super::super::HASH_BYTES,
                None,
            )
            .expect("an image");
            saved.select();
            let code = compiled.binary.words();
            let bytes: &[u8] = bytemuck::cast_slice(code);
            let block = &bytes[4 + code[1] as usize..4 + code[20] as usize];
            let transfers: Vec<_> = block
                .windows(4)
                .step_by(2)
                .map(|w| u32::from_le_bytes(w.try_into().expect("four bytes")))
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
        use super::super::{EA, V};
        let mut code = Code::default();
        code.lw(Reg::RA, EA, 0);
        code.lw(Reg::RA, V, 0);
        for q in Vector::ALL {
            code.vector_load(q);
            code.vector_store(q);
        }
        let transfers = code[2..].to_vec();
        dense(&mut code).expect("known instructions");
        // a5 and a3, the pointers of the only transfers there are.
        let mut expected = Code::default();
        expected.lw(Reg::RA, Reg::new(15), 0);
        expected.lw(Reg::RA, Reg::new(13), 0);
        assert_eq!(code[..2], expected[..]);
        assert_eq!(code[2..], transfers);
    }

    #[test]
    fn renamed_registers_compress_without_changing_immediates() {
        let x = Reg::new;
        let write = |code: &mut Code, [base, address, value, pointer, count]: [Reg; 5]| {
            code.sub(address, address, base);
            code.or(count, count, value);
            code.branch_to(Test::Geu, address, pointer, 0);
            code.lbu(value, address, -2043);
            code.sw(value, address, 14);
            code.jump_to(0);
        };
        let mut code = Code::default();
        write(&mut code, [5, 6, 7, 15, 19].map(x));
        let original = code.to_vec();
        dense(&mut code).expect("known instructions");
        let mut expected = Code::default();
        write(&mut expected, [14, 15, 13, 6, 9].map(x));
        assert_eq!(code[..], expected[..]);
        let packed_words = |ops: &[Word]| {
            let mut image = Code::default();
            image.extend(ops[..2].iter().copied());
            image.ret();
            let image = image.finish_compact(Header::Jump, |_, _| {});
            image.expect("linked code").words().len()
        };
        assert_eq!(packed_words(&original), 4);
        assert_eq!(packed_words(&code), 3);
        dense(&mut code).expect("known instructions");
        assert_eq!(code[..], original);
        assert!(dense(&mut [Word::UNRESOLVED]).is_err());
    }
}
