//! A second translation: the parts of a finished one that run the most, copied together and worked
//! on again. The copy has the first one's instructions, with their checks and the code of their
//! exits. Where it goes to a part that is not copied, it enters the first translation there.
//!
//! Neither is changed once it is published.

use crate::code::{self, Binary, Code, Header, distance, position};
use crate::compact::Packed;
use crate::emitter::Emitter;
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
    let first = code.get(at).filter(|word| word.is_address())?;
    let Inst::Auipc { rd: high, value } = first.inst() else {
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

/// What is known of an instruction of the first translation, in two bytes: there are hundreds of
/// thousands of them. Its place in the copy, or one of two others.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Mark(u16);

impl Mark {
    /// Not in the copy.
    const UNSEEN: Self = Self(0x7fff);
    /// Set for an entry of the table that the copy does not have, whose number it is with.
    const COLD: u16 = 0x8000;

    fn cold(entry: usize) -> Result<Self, Error> {
        let entry = u16::try_from(entry).map_err(|_| Error::Entry(entry))?;
        Ok(Self(Self::COLD | entry))
    }

    fn place(place: usize) -> Self {
        Self(u16::try_from(place).unwrap_or(Self::UNSEEN.0))
    }

    fn entry(self) -> Option<u32> {
        (self.0 & Self::COLD != 0).then_some(u32::from(self.0 & !Self::COLD))
    }

    fn is_taken(self) -> bool {
        self.0 < Self::UNSEEN.0
    }
}

/// The part of a translation to copy.
struct Selection<'a> {
    code: &'a Code,
    marks: Vec<Mark>,
    /// The entries that the copy has, and where they are in the first translation.
    labels: Vec<(usize, usize)>,
    /// The instructions of the copy, in their order in the first translation.
    order: Vec<usize>,
    /// Those of them that go to an entry that the copy does not have, and the guest's place.
    cold: Vec<(usize, u32)>,
}

impl<'a> Selection<'a> {
    /// All that can run from the entries whose text is in one of the ranges of 64 bytes that
    /// `profile` names, up to the other entries: at most `most` instructions.
    fn new(code: &'a Code, layout: &Layout, profile: &[u16], most: usize) -> Result<Self, Error> {
        let per_range = 64 / layout.stride as usize;
        let mut labels = Vec::new();
        labels.try_reserve_exact(profile.len() * per_range)?;
        let mut marks = Vec::new();
        marks.try_reserve_exact(code.len())?;
        marks.resize(code.len(), Mark::UNSEEN);
        let starts = (0..code.entries()).step_by(per_range);
        for (range, start) in (0u32..).step_by(64).zip(starts) {
            let is_named = profile.iter().any(|&named| u32::from(named) == range);
            for entry in start..code.entries().min(start + per_range) {
                let at = code.entry(entry).ok_or(Error::Entry(entry))?;
                // What an MC68000 emitter did not translate goes straight to the exit, which needs
                // the program counter as it is.
                if at == layout.exit {
                    continue;
                }
                if is_named {
                    labels.push((entry, at));
                } else {
                    *marks.get_mut(at).ok_or(Error::Destination(at))? = Mark::cold(entry)?;
                }
            }
        }
        if labels.is_empty() {
            return Err(Error::NothingSelected);
        }
        let mut selection = Self {
            code,
            marks,
            labels,
            order: Vec::new(),
            cold: Vec::new(),
        };
        selection.order.try_reserve_exact(most)?;
        selection.cold.try_reserve_exact(most)?;
        selection.follow(layout, most)?;
        selection.order.sort_unstable();
        selection.cold.sort_unstable_by_key(|&(at, _)| at);
        for (place, &at) in selection.order.iter().enumerate() {
            selection.marks[at] = Mark::place(place);
        }
        Ok(selection)
    }

    fn follow(&mut self, layout: &Layout, most: usize) -> Result<(), Error> {
        let mut work = Vec::new();
        work.try_reserve_exact(self.labels.len() + 1 + most)?;
        work.push(layout.dispatch);
        work.extend(self.labels.iter().map(|&(_, at)| at));
        while let Some(at) = work.pop() {
            let mark = self.marks.get_mut(at).ok_or(Error::Destination(at))?;
            if mark.is_taken() {
                continue;
            }
            if self.order.len() == most {
                return Err(Error::TooLong(most));
            }
            self.order.push(at);
            if let Some(entry) = std::mem::replace(mark, Mark::place(0)).entry() {
                self.cold.push((at, entry * layout.stride));
                continue;
            }
            let word = self.code[at];
            if word.is_address() {
                let (to, link) = far_jump(self.code, at).ok_or(Error::Destination(at))?;
                work.push(to);
                if link != Reg::ZERO {
                    work.push(at + 2);
                }
                continue;
            }
            if let Some(bytes) = word.offset() {
                work.push(position(at, bytes).ok_or(Error::Destination(at))?);
            }
            if !word.is_final() {
                work.push(at + 1);
            }
        }
        Ok(())
    }

    /// Where instruction `at` is in the copy.
    fn index(&self, at: usize) -> Result<usize, Error> {
        let mark = self.marks.get(at).filter(|mark| mark.is_taken());
        mark.map(|mark| usize::from(mark.0))
            .ok_or(Error::Destination(at))
    }

    /// The copy. `first` has the address of each entry of the first translation.
    fn copy(&self, layout: &Layout, first: &[u32]) -> Result<Code, Error> {
        let count = self.order.len();
        let mut copy = Code::with_capacity(0, count)?;
        let mut stubs = Code::with_capacity(0, 4 * self.cold.len())?;
        let mut cold = self.cold.iter().peekable();
        for (from, &at) in self.order.iter().enumerate() {
            let word = self.code[at];
            if let Some(&(_, pc)) = cold.next_if(|&&(place, _)| place == at) {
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
                if self.marks.get(at + 1) != Some(&Mark::UNSEEN) {
                    return Err(Error::Destination(at + 1));
                }
                copy.push(code::jump(link, distance(from, self.index(to)?))?);
            } else if let Some(bytes) = word.offset() {
                let to = position(at, bytes).ok_or(Error::Destination(at))?;
                copy.push(word.with_offset(distance(from, self.index(to)?))?);
            } else {
                copy.push(word);
            }
        }
        copy.reserve(stubs.len())?;
        copy.append(stubs);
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
        let packed = Packed::plan(copy.into_body()?, entries.iter().copied(), |_, _| {})?;
        if packed.words() > kib * 256 {
            return Err(Error::TooLong(packed.words()));
        }
        let mut words = Vec::new();
        words.try_reserve_exact(packed.words())?;
        packed.write(&mut words)?;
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
        let end = code[self.exit..]
            .iter()
            .position(|&word| word == Word::RETURN);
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
        if matches!(entry.header, Header::Pairs(_)) {
            return Err(Error::PairedTable);
        }
        let base = image.wrapping_add(entry.header.base());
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
