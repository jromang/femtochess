//! A second translation: the parts of a finished one that run the most, copied together and worked
//! on again. The copy has the first one's instructions, with their checks and the code of their
//! exits. Where it goes to a part that is not copied, it enters the first translation there.
//!
//! Neither is changed once it is published.

use crate::code::{self, Binary, Code, Header, distance, position};
use crate::compact::Packed;
use crate::emitter::Emitter;
use crate::imm::Imm;
use crate::inst::{Inst, Word};
use crate::values::{self, Stats};
use crate::{Error, Reg};

/// How an emitter lays out its code.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub header: Header,
    /// The bytes of the guest's text for each entry of the table.
    pub stride: u32,
    /// Where the guest's program counter is when the code goes to an entry without the table, if
    /// it must be there.
    pub pc: Option<Reg>,
    /// Free when the code goes to an entry through the table.
    pub scratch: Reg,
    /// Where the code goes to an entry through the table.
    pub dispatch: usize,
    /// The end of the code, which gives the registers back.
    pub exit: usize,
}

/// A second translation, for a place of its own.
#[derive(Debug)]
pub struct Hot {
    words: Vec<u32>,
    /// The entries of the table that it has, and where in it, in bytes.
    labels: Vec<(usize, u32)>,
    pub stats: Stats,
}

/// Where the pair of instructions at `at`, an `auipc` and a `jalr` through its register, goes to,
/// and the register in which it leaves the address of what follows it. A single jump takes its
/// place in the copy, which is small enough.
fn far_jump(code: &[Word], at: usize) -> Option<(usize, Reg)> {
    let Inst::Auipc { rd: high, value } = code.get(at)?.inst() else {
        return None;
    };
    let Inst::Jalr { rd, base, offset } = code.get(at + 1)?.inst() else {
        return None;
    };
    if base != high {
        return None;
    }
    let bytes = value.value().wrapping_add_signed(offset.value());
    Some((position(at, bytes.cast_signed())?, rd))
}

/// The entries of a table that a copy does not have: where they are in the code, and which.
struct Cold(Vec<(usize, u32)>);

impl Cold {
    fn at(&self, at: usize) -> Option<u32> {
        let next = self.0.partition_point(|&(place, _)| place <= at);
        let (place, entry) = *self.0.get(next.checked_sub(1)?)?;
        (place == at).then_some(entry)
    }
}

/// A set of instructions by their places, a bit for each.
struct Places(Vec<u64>);

impl Places {
    fn new(len: usize) -> Result<Self, Error> {
        let mut bits = Vec::new();
        bits.try_reserve_exact(len.div_ceil(64))?;
        bits.resize(len.div_ceil(64), 0);
        Ok(Self(bits))
    }

    fn contains(&self, at: usize) -> bool {
        self.0
            .get(at / 64)
            .is_some_and(|bits| bits >> (at % 64) & 1 != 0)
    }

    /// Whether `at` was not there before.
    fn insert(&mut self, at: usize) -> bool {
        let is_new = !self.contains(at);
        if let Some(bits) = self.0.get_mut(at / 64) {
            *bits |= 1 << (at % 64);
        }
        is_new
    }
}

/// The part of a translation to copy.
struct Selection<'a> {
    code: &'a Code,
    cold: Cold,
    taken: Places,
    /// The entries that the copy has, and where they are in the first translation.
    labels: Vec<(usize, usize)>,
    /// The instructions of the copy, in their order in the first translation.
    order: Vec<usize>,
}

impl<'a> Selection<'a> {
    /// All that can run from the entries whose text is in one of the ranges of 64 bytes that
    /// `profile` names, up to the other entries: at most `most` instructions.
    fn new(code: &'a Code, layout: &Layout, profile: &[u16], most: usize) -> Result<Self, Error> {
        let mut labels = Vec::new();
        labels.try_reserve_exact(profile.len() * (64 / layout.stride as usize))?;
        let mut cold = Vec::new();
        cold.try_reserve_exact(code.entries())?;
        for (entry, pc) in (0..code.entries()).zip((0..).step_by(layout.stride as usize)) {
            let at = code.entry(entry).ok_or(Error::Entry(entry))?;
            // What an MC68000 emitter did not translate goes straight to the exit, which needs the
            // program counter as it is.
            if at == layout.exit {
                continue;
            }
            if profile.iter().any(|&range| u32::from(range) == pc & !63) {
                labels.push((entry, at));
            } else {
                cold.push((at, pc));
            }
        }
        if labels.is_empty() {
            return Err(Error::NothingSelected);
        }
        cold.sort_by_key(|&(at, _)| at);
        let mut selection = Self {
            code,
            cold: Cold(cold),
            taken: Places::new(code.len())?,
            labels,
            order: Vec::new(),
        };
        selection.order.try_reserve_exact(most)?;
        selection.follow(layout.dispatch, most)?;
        selection.order.sort_unstable();
        Ok(selection)
    }

    fn follow(&mut self, dispatch: usize, most: usize) -> Result<(), Error> {
        let mut work = Vec::new();
        work.try_reserve_exact(self.labels.len() + 1 + most)?;
        work.push(dispatch);
        work.extend(self.labels.iter().map(|&(_, at)| at));
        while let Some(at) = work.pop() {
            let word = *self.code.get(at).ok_or(Error::Destination(at))?;
            if !self.taken.insert(at) {
                continue;
            }
            if self.order.len() == most {
                return Err(Error::TooLong(most));
            }
            self.order.push(at);
            if self.cold.at(at).is_some() {
                continue;
            }
            match word.inst() {
                Inst::Auipc { .. } => {
                    let (to, link) = far_jump(self.code, at).ok_or(Error::Destination(at))?;
                    work.push(to);
                    if link != Reg::ZERO {
                        work.push(at + 2);
                    }
                }
                inst => {
                    if let Some(bytes) = word.offset() {
                        work.push(position(at, bytes).ok_or(Error::Destination(at))?);
                    }
                    if !matches!(
                        inst,
                        Inst::Jal { rd: Reg::ZERO, .. } | Inst::Jalr { rd: Reg::ZERO, .. }
                    ) {
                        work.push(at + 1);
                    }
                }
            }
        }
        Ok(())
    }

    /// Where instruction `at` is in the copy.
    fn index(&self, at: usize) -> Result<usize, Error> {
        self.order
            .binary_search(&at)
            .map_err(|_| Error::Destination(at))
    }

    /// The copy. `first` has the address of each entry of the first translation.
    fn copy(&self, layout: &Layout, first: &[u32]) -> Result<Code, Error> {
        let count = self.order.len();
        let mut copy = Code::with_capacity(0, count)?;
        let mut stubs = Code::default();
        for (from, &at) in self.order.iter().enumerate() {
            if let Some(pc) = self.cold.at(at) {
                let stub = code::jump(Reg::ZERO, distance(from, count + stubs.len()))?;
                copy.push(stub);
                if let Some(register) = layout.pc {
                    stubs.li(register, pc);
                }
                let entry = (pc / layout.stride) as usize;
                let address = *first.get(entry).ok_or(Error::Entry(entry))?;
                stubs.jump_far(layout.scratch, address);
            } else if let Some((to, link)) = far_jump(self.code, at) {
                // Nothing can go to the second one alone.
                if self.taken.contains(at + 1) || self.cold.at(at + 1).is_some() {
                    return Err(Error::Destination(at + 1));
                }
                copy.push(code::jump(link, distance(from, self.index(to)?))?);
            } else {
                let word = self.code[at];
                copy.push(match word.offset() {
                    Some(bytes) => {
                        let to = position(at, bytes).ok_or(Error::Destination(at))?;
                        word.with_offset(distance(from, self.index(to)?))?
                    }
                    None => word,
                });
            }
        }
        copy.reserve(stubs.len())?;
        copy.extend(stubs.iter().copied());
        Ok(copy)
    }
}

impl Layout {
    /// The second translation of the ranges of 64 bytes of the guest's text that `profile` names,
    /// in at most `kib` KiB. `first` has the address of each entry of the first one, `code`.
    pub fn second(
        &self,
        code: &Code,
        first: &[u32],
        profile: &[u16],
        kib: usize,
    ) -> Result<Hot, Error> {
        if code.entries() >= 0x8000 {
            return Err(Error::TooLong(code.entries()));
        }
        // Half of the instructions of the first one, or more, are compressed.
        let selection = Selection::new(code, self, profile, kib * 512)?;
        let mut copy = selection.copy(self, first)?;
        let mut entries = Vec::new();
        entries.try_reserve_exact(selection.labels.len() + 1)?;
        entries.push(selection.index(self.dispatch)?);
        for &(_, at) in &selection.labels {
            entries.push(selection.index(at)?);
        }
        let stats = values::optimize(&mut copy, entries.iter().copied())?;
        let packed = Packed::plan(&mut copy, entries.iter().copied(), |_, _| {})?;
        if packed.words() > kib * 256 {
            return Err(Error::TooLong(packed.words()));
        }
        let mut words = Vec::new();
        words.try_reserve_exact(packed.words())?;
        packed.write(&copy, &mut words)?;
        let labels = selection.labels.iter().zip(&entries[1..]);
        Ok(Hot {
            words,
            labels: labels
                .map(|(&(entry, _), &at)| (entry, packed.offset(at)))
                .collect(),
            stats,
        })
    }

    /// The code that enters a second translation: the first one's own, with its header, up to the
    /// return of its end. Its table has the addresses of the first translation, for
    /// [`Hot::install`] to replace those that the second one has.
    pub fn entry(&self, code: &Code, first: &[u32]) -> Result<Binary, Error> {
        const RETURN: Inst = Inst::Jalr {
            rd: Reg::ZERO,
            base: Reg::RA,
            offset: Imm::ZERO,
        };
        let end = code[self.exit..]
            .iter()
            .position(|word| word.inst() == RETURN);
        let end = end.ok_or(Error::Destination(self.exit))?;
        code.finish_entry(self.header, self.exit + end + 1, first)
    }
}

impl Hot {
    pub fn words(&self) -> &[u32] {
        &self.words
    }

    /// The entries of the table that it has, and where in it, in bytes.
    pub fn labels(&self) -> impl Iterator<Item = (usize, u32)> {
        self.labels.iter().copied()
    }

    /// Completes the table of `entry`, which goes to the address `image`. The hot code is at
    /// `own`, or else at the end of the image, where it is put.
    pub fn install(&self, entry: &mut Binary, image: u32, own: Option<u32>) -> Result<(), Error> {
        let base = image.wrapping_add(entry.base);
        let address = if let Some(address) = own {
            address
        } else {
            let end = u32::try_from(size_of_val(entry.words.as_slice()));
            let end = end.map_err(|_| Error::TooLong(entry.words.len()))?;
            entry.words.try_reserve_exact(self.words.len())?;
            entry.words.extend_from_slice(&self.words);
            image.wrapping_add(end)
        };
        let table = &mut entry.words[entry.table.clone()];
        for slot in &mut *table {
            *slot = slot.wrapping_sub(base);
        }
        for &(index, offset) in &self.labels {
            table[index] = address.wrapping_sub(base).wrapping_add(offset);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
