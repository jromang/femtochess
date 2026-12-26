//! Place hot blocks together, optionally sharing their deadline checks.
use crate::jit68k::Recorded;

use super::{Builder, Error, Reg, SideExits, Word, index};

/// Of a hundred times that a block ran, how many times the next one in the
/// order must have come before or after it for the two to be paid for at once.
const SHARED: u8 = 75;

impl Builder<'_> {
    /// Translates the blocks that were recorded, in their order, then the
    /// rest. Returns where the first part ends.
    pub(super) fn ordered_pass(
        &mut self,
        recorded: &Recorded,
        targets: &[bool],
    ) -> Result<usize, Error> {
        let order = recorded.block_order;
        // Where what follows each block placed here starts, as decoded from
        // this image, never from the profile.
        let mut ends: Vec<Option<u32>> = Vec::new();
        ends.try_reserve_exact(targets.len())?;
        ends.resize(targets.len(), None);
        self.outline = true;
        let mut previous = None;
        let mut covered = 0..0;
        for (i, &offset) in order.iter().enumerate() {
            let pc = u32::from(offset);
            if covered.contains(&pc) {
                continue;
            }
            covered = 0..0;
            if let Some((counter, target)) = super::budget::counted(self.text, pc) {
                self.counted_branch(pc, counter, target, previous.take())?;
                ends[index(pc)] = Some(pc + 4);
                if order.get(i + 1).copied() != Some(offset + 4) {
                    self.continue_at(pc + 4);
                }
                continue;
            }
            if let Some(sequence) = self.sequence(pc) {
                if let Some(head) = previous.take() {
                    self.finish_run(head);
                }
                let end = self.emit_sequence(pc, sequence)?;
                ends[index(pc)] = Some(end);
                // The sequence links both exits. Interior entries still
                // get ordinary translations in the missing-label pass.
                covered = pc..end;
                continue;
            }
            let start = self.code.len();
            self.predictions = recorded.targets(offset);
            let next = self.translate(pc, targets)?;
            self.predictions = &[];
            ends[index(pc)] = Some(next);
            let following = order.get(i + 1).copied().map(u32::from);
            let current = self.extend_budget(previous.take(), pc);
            if recorded.shares[i] >= SHARED
                && current.is_some()
                && let Some(dest) = following
                && self.follow(dest)
            {
                previous = current;
                continue;
            }
            if let Some(head) = current {
                self.finish_run(head);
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
        self.fallbacks(targets)?;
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
        if word.is_address() || *word == Word::UNRESOLVED {
            return Err(Error::Unresolved(at));
        }
        *word = word.renamed(compact);
    }
    Ok(())
}

fn compact(reg: Reg) -> Reg {
    /// Asked three times of each instruction: the pairs are looked up, not compared.
    const OTHERS: [Reg; 32] = {
        let mut others = [Reg::ZERO; 32];
        let mut at = 0;
        while at < 32 {
            others[at as usize] = Reg::new(match at {
                5 => 14,
                14 => 5,
                6 => 15,
                15 => 6,
                7 => 13,
                13 => 7,
                9 => 19,
                19 => 9,
                _ => at,
            });
            at += 1;
        }
        others
    };
    OTHERS[reg.index()]
}

#[cfg(test)]
mod tests {
    use super::super::Source;
    use super::*;
    use crate::jit68k::Target;
    use crate::rv32::Compiled;
    use femtochess_rv32::{Code, Emitter, Header, Test, Vector};

    /// Where in the image the entry of the text's first word is, in bytes after the table's start.
    fn first_entry(compiled: &Compiled) -> u32 {
        compiled.binary.words()[1]
    }

    #[test]
    fn only_the_search_that_was_recorded_is_reordered() {
        let text = vec![0xff; 0x4000];
        let source = Source {
            text: &text,
            ..Source::fidelity()
        };
        let entry = |source: Source<'_>| {
            let compiled = super::super::compile(source).expect("a synthetic window");
            // In bytes from the table, which has a word for each place of the text.
            first_entry(&compiled) - 2 * 0x4000
        };
        let base = source.base - 0x4000;
        // The first word of the text comes first in a linear translation.
        let ordered = entry(source);
        for other in [
            Source {
                anchor: None,
                ..source
            },
            Source {
                base,
                ram_base: base,
                ..source
            },
            Source {
                rom: false,
                ..source
            },
            Source {
                profile: &crate::jit68k::FAST_RAM,
                anchor: None,
                ..source
            },
        ] {
            assert!(ordered > 4 * entry(other));
        }
    }

    #[test]
    fn only_the_p4_copies_with_its_vector_unit() {
        let mut text = vec![0xff; 0x4000];
        text[..2].copy_from_slice(&[0x74, 3]);
        text[2..34].as_chunks_mut::<2>().0.fill([0x22, 0xd8]);
        text[34..38].copy_from_slice(&[0x51, 0xca, 0xff, 0xde]);
        let source = Source {
            text: &text,
            ..Source::fidelity()
        };
        let transfers = |target: Target| {
            target.select();
            let compiled = super::super::compile(source).expect("an image");
            let words = compiled.binary.words();
            let halves = bytemuck::cast_slice::<u32, u16>(words);
            halves
                .windows(2)
                .map(|half| u32::from(half[0]) | u32::from(half[1]) << 16)
                .filter(|w| matches!(w, 0x0313_809f | 0x8312_809f))
                .collect::<Vec<_>>()
        };
        assert!(transfers(Target::Rv32).is_empty());
        let expected = [0x0313_809f, 0x8312_809f].repeat(8);
        assert_eq!(transfers(Target::P4), expected);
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
