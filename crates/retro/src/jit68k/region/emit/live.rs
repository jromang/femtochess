//! Only a prepaid run has a single entry across guest branches. A failed
//! guard must still see the state just before its original instruction.
mod width;

use super::{Code, Guard, Inst, Recovery, Reg, Word, single_entry};

const ZERO: u32 = Reg::ZERO.bit();

// Most guards have no work to replay. Store only an index and length
// in the recovery key and allocate the instructions once per image.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Replay {
    offset: u16,
    count: u8,
}

impl Replay {
    pub(super) fn len(self) -> usize {
        usize::from(self.count)
    }

    fn push(&mut self, words: &mut Vec<Word>, word: Word) -> bool {
        // Use the six words otherwise reserved for the ROM retry. A
        // retry can rejoin the path, so it never has delayed operations.
        if self.count == 6 || words.try_reserve(1).is_err() {
            return false;
        }
        if self.count == 0 {
            let Ok(offset) = u16::try_from(words.len()) else {
                return false;
            };
            self.offset = offset;
        }
        words.push(word);
        self.count += 1;
        true
    }

    pub(super) fn emit(self, words: &[Word], code: &mut Code) {
        if self.count != 0 {
            let start = usize::from(self.offset);
            code.extend(words[start..start + self.len()].iter().rev().copied());
        }
    }
}

// Walk backwards up to each guard. A pure operation can run on the
// taken edge alone if its result dies on fallthrough and none of the
// instructions left behind clobbers its operands or destination.
fn sink(code: &mut [Word], guards: &mut [Guard<Recovery>], start: usize, words: &mut Vec<Word>) {
    let mut live = u32::MAX;
    // Each preceding guard must also preserve the values used by
    // this guard's replay, even when the hot path never reads them.
    let mut incoming = u32::MAX;
    let mut writes = 0;
    let mut replay = None;
    let mut branches = guards.iter_mut().rev();
    for i in (start..code.len()).rev() {
        let word = code[i];
        let uses = word.reads();
        let written = word.writes();
        if matches!(word.inst(), Inst::Branch { .. }) {
            let Some(g) = branches.next() else { return };
            if g.site != i {
                return;
            }
            replay = if g.recovery.rom_probe.is_none() {
                Some(&mut g.recovery.replay)
            } else {
                None
            };
            writes = 0;
            live = incoming | uses;
            incoming = u32::MAX;
        } else if written & !ZERO == 0 {
            // A store, or nothing at all.
            live |= uses;
            incoming |= uses;
        } else {
            incoming = (incoming & !written) | uses;
            if word.is_pure()
                && live & written == 0
                && writes & (uses | written) == 0
                && replay.as_mut().is_some_and(|r| r.push(words, word))
            {
                code[i] = Word::NOP;
            } else {
                writes |= written;
                live = (live & !written) | uses;
            }
        }
    }
}

pub(super) fn optimize(
    code: &mut [Word],
    guards: &mut [Guard<Recovery>],
    start: usize,
    words: &mut Vec<Word>,
) {
    // Relative branches and jump targets inside the run require their
    // own dataflow. Keep the whole run intact in that case.
    let end = single_entry(code, start);
    if code[end..]
        .iter()
        .any(|word| word.offset().is_some_and(|bytes| bytes < 0))
    {
        return;
    }
    let code = &mut code[..end];
    let n = guards.partition_point(|g| g.site < end);
    let guards = &mut guards[..n];
    let mut branches = guards.iter();
    for (i, word) in code.iter().enumerate().skip(start) {
        let is_guard =
            word.is_open_branch() && branches.next().is_some_and(|guard| guard.site == i);
        if !word.is_plain() && !is_guard {
            return;
        }
    }
    if branches.next().is_some() {
        return;
    }
    width::forward(&mut code[start..], guards);
    sink(code, guards, start, words);
}

#[cfg(test)]
mod tests;
