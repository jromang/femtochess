//! Code as it is written, and as the processor gets it.

use crate::compact::Packed;
use crate::imm::{BranchOffset, Imm, JumpOffset, Upper};
use crate::inst::{Inst, Test, Word};
use crate::{Error, Reg};
use std::num::NonZeroU32;
use std::ops::{Deref, DerefMut, Range};

/// The instruction that is `bytes` after instruction `at`, both before compression, where each has
/// four bytes.
#[inline]
pub(crate) fn position(at: usize, bytes: i32) -> Option<usize> {
    if bytes & 3 != 0 {
        return None;
    }
    at.checked_add_signed(isize::try_from(bytes / 4).ok()?)
}

/// The distance in bytes between two instructions before compression.
#[inline]
pub(crate) fn distance(from: usize, to: usize) -> i32 {
    let at = |place: usize| i32::try_from(place).unwrap_or(i32::MAX / 8);
    (at(to) - at(from)).saturating_mul(4)
}

/// Where an instruction of the guest starts in the code, in four bytes with "nowhere".
#[derive(Clone, Copy, Debug, Default)]
struct Entry(Option<NonZeroU32>);

impl Entry {
    fn at(place: usize) -> Self {
        Self(u32::try_from(place + 1).ok().and_then(NonZeroU32::new))
    }

    fn place(self) -> Option<usize> {
        self.0.map(|next| next.get() as usize - 1)
    }
}

/// An instruction left out until its destination is known. Code with one is not finished.
#[derive(Debug)]
#[must_use = "a hole has to be filled"]
pub struct Hole(usize);

/// The code of a translation being written: its instructions, and a table of where each place of
/// the guest's text starts in them. It is a slice of [`Word`]s for the passes that go over it.
///
/// What cannot be encoded is an [`Error`]. The first is kept, and is what
/// [`finish`](Self::finish) returns: whoever writes the code has no result to look at for each
/// instruction. An error goes with its instruction if the code is [cut](Self::truncate) before it.
#[derive(Debug, Default)]
pub struct Code {
    table: Vec<Entry>,
    body: Vec<Word>,
    error: Option<(usize, Error)>,
}

impl Deref for Code {
    type Target = [Word];
    fn deref(&self) -> &[Word] {
        &self.body
    }
}

impl DerefMut for Code {
    fn deref_mut(&mut self) -> &mut [Word] {
        &mut self.body
    }
}

impl Code {
    /// Room for `words` instructions and a table of `entries`, none of which is anywhere yet.
    pub fn with_capacity(entries: usize, words: usize) -> Result<Self, Error> {
        let mut table = Vec::new();
        table.try_reserve_exact(entries)?;
        table.resize(entries, Entry::default());
        let mut body = Vec::new();
        body.try_reserve_exact(words)?;
        Ok(Self {
            table,
            body,
            error: None,
        })
    }

    /// Room for `words` more.
    pub fn reserve(&mut self, words: usize) -> Result<(), Error> {
        Ok(self.body.try_reserve(words)?)
    }

    /// The same code again, if there is room for it.
    pub fn duplicate(&self) -> Result<Self, Error> {
        let mut table = Vec::new();
        table.try_reserve_exact(self.table.len())?;
        table.extend_from_slice(&self.table);
        let mut body = Vec::new();
        body.try_reserve_exact(self.body.len())?;
        body.extend_from_slice(&self.body);
        Ok(Self {
            table,
            body,
            error: self.error,
        })
    }

    #[inline]
    pub fn push(&mut self, inst: impl Into<Word>) {
        self.body.push(inst.into());
    }

    #[inline]
    pub fn extend(&mut self, words: impl IntoIterator<Item = Word>) {
        self.body.extend(words);
    }

    /// Puts other code at the end. Its jumps stay inside it.
    pub fn append(&mut self, other: Self) {
        let start = self.body.len();
        self.body.extend(other.body);
        if let Some((at, error)) = other.error {
            self.fail(start + at, error);
        }
    }

    pub fn pop(&mut self) {
        self.truncate(self.body.len().saturating_sub(1));
    }

    /// Keeps the first `len` instructions.
    pub fn truncate(&mut self, len: usize) {
        self.body.truncate(len);
        if self.error.is_some_and(|(at, _)| at >= len) {
            self.error = None;
        }
    }

    /// Puts an instruction at the end, or keeps the reason why there is none.
    #[inline]
    pub(crate) fn push_checked(&mut self, word: Result<Word, Error>) {
        match word {
            Ok(word) => self.body.push(word),
            Err(error) => self.refuse(error),
        }
    }

    #[cold]
    #[inline(never)]
    fn refuse(&mut self, error: Error) {
        self.body.push(Word::UNRESOLVED);
        self.fail(self.body.len() - 1, error);
    }

    #[inline]
    fn set_checked(&mut self, at: usize, word: Result<Word, Error>) {
        match word {
            Ok(word) => self.body[at] = word,
            Err(error) => self.fail(at, error),
        }
    }

    /// Puts another instruction at `at`.
    pub fn replace(&mut self, at: usize, inst: Result<Inst, Error>) {
        self.set_checked(at, inst.map(Inst::encode));
    }

    /// A direct jump at instruction `at`, to instruction `to`, which a branch before it skips. If
    /// `to` is near, that branch goes there itself, and the jump is no more.
    pub fn set_skipped_jump(&mut self, at: usize, to: usize) {
        let direct = at.checked_sub(1).map(|skip| {
            let direct = self.body[skip].inverted();
            (skip, direct.with_offset(distance(skip, to)))
        });
        if let Some((skip, Ok(direct))) = direct {
            self.body[skip] = direct;
            self.body[at] = Word::NOP;
        } else {
            self.set_jump(at, to);
        }
    }

    pub(crate) fn fail(&mut self, at: usize, error: Error) {
        self.error.get_or_insert((at, error));
    }

    /// A direct jump at instruction `at`, to instruction `to`.
    pub fn set_jump(&mut self, at: usize, to: usize) {
        self.set_checked(at, jump(Reg::ZERO, distance(at, to)));
    }

    /// The two instructions at `at` go to instruction `to`, however far it is.
    pub fn set_goto(&mut self, at: usize, to: usize, scratch: Reg) {
        let (first, second) = goto(Reg::ZERO, scratch, distance(at, to));
        self.body[at] = first;
        self.body[at + 1] = second.unwrap_or(Word::NOP);
    }

    /// The branch at instruction `at` goes to instruction `to`.
    #[inline]
    pub fn set_destination(&mut self, at: usize, to: usize) {
        self.set_checked(at, self.body[at].with_offset(distance(at, to)));
    }

    /// Leaves out an instruction, to be filled in with one of the three that follow.
    #[inline]
    pub fn hole(&mut self) -> Hole {
        self.push(Word::UNRESOLVED);
        Hole(self.body.len() - 1)
    }

    /// The instruction left out is a jump to the next one that is written.
    #[inline]
    pub fn jump_here(&mut self, Hole(at): Hole) {
        self.set_jump(at, self.body.len());
    }

    /// The instruction left out is a branch to the next one that is written.
    #[inline]
    pub fn branch_here(&mut self, Hole(at): Hole, test: Test, rs1: Reg, rs2: Reg) {
        let offset = BranchOffset::new(distance(at, self.body.len()));
        self.set_checked(
            at,
            offset.map(|offset| Word::branch(test, rs1, rs2, offset)),
        );
    }

    /// How many places of the guest's text the table has.
    pub fn entries(&self) -> usize {
        self.table.len()
    }

    /// Where the guest's place `index` starts, if it is translated.
    #[inline]
    pub fn entry(&self, index: usize) -> Option<usize> {
        self.table.get(index).and_then(|entry| entry.place())
    }

    /// The guest's place `index` starts at instruction `at`, or nowhere yet.
    #[inline]
    pub fn set_entry(&mut self, index: usize, at: Option<usize>) {
        self.table[index] = at.map_or_else(Entry::default, Entry::at);
    }

    /// The size of the image in words, as long as nothing is compressed.
    pub fn image_words(&self, header: Header) -> usize {
        header.words() + header.table_words(self.table.len()) + self.body.len()
    }

    /// The code with its header and its table, as it is.
    pub fn finish(self, header: Header) -> Result<Binary, Error> {
        self.check()?;
        let bytes = |at: usize| u32::try_from(4 * at).map_err(|_| Error::Destination(at));
        let mut binary = Binary::new(&header, self.table.len(), self.body.len())?;
        for (index, entry) in self.table.iter().enumerate() {
            let at = entry.place().ok_or(Error::Entry(index))?;
            binary.push_entry(index, bytes(at)?)?;
        }
        binary
            .words
            .extend(self.body.iter().map(|word| word.bits()));
        Ok(binary)
    }

    /// The code [optimized and compressed](crate::compact). `reorder` may move independent
    /// instructions between two places that something jumps to: it gets, for each instruction,
    /// a number other than zero if it is one of these places.
    pub fn finish_compact(
        self,
        header: Header,
        reorder: impl FnOnce(&mut [Word], &[u32]),
    ) -> Result<Binary, Error> {
        self.check()?;
        let entries = self.table.iter().filter_map(|entry| entry.place());
        let packed = Packed::plan(self.body, entries, reorder)?;
        let mut binary = Binary::new(&header, self.table.len(), packed.words())?;
        for (index, entry) in self.table.iter().enumerate() {
            let at = entry.place().ok_or(Error::Entry(index))?;
            binary.push_entry(index, packed.offset(at))?;
        }
        packed.write(&mut binary.words)?;
        Ok(binary)
    }

    /// The first `len` instructions, compressed, behind a table of absolute addresses.
    pub(crate) fn finish_entry(
        &self,
        header: Header,
        len: usize,
        table: &[u32],
    ) -> Result<Binary, Error> {
        if matches!(header, Header::Pairs(_)) {
            return Err(Error::PairedTable);
        }
        let mut body = Vec::new();
        body.try_reserve_exact(len)?;
        body.extend_from_slice(self.body.get(..len).ok_or(Error::Destination(len))?);
        let packed = Packed::plan(body, std::iter::empty(), |_, _| {})?;
        let mut binary = Binary::new(&header, table.len(), packed.words())?;
        binary.words.extend_from_slice(table);
        packed.write(&mut binary.words)?;
        Ok(binary)
    }

    /// The instructions alone, once they are known to be complete.
    pub(crate) fn into_body(self) -> Result<Vec<Word>, Error> {
        self.check()?;
        Ok(self.body)
    }

    fn check(&self) -> Result<(), Error> {
        if let Some((_, error)) = self.error {
            return Err(error);
        }
        // Counted, without a branch for each: an image has hundreds of thousands of them.
        let is_open = |word: &&Word| **word == Word::UNRESOLVED;
        if self.body.iter().filter(is_open).count() == 0 {
            return Ok(());
        }
        match self.body.iter().position(|&word| word == Word::UNRESOLVED) {
            Some(at) => Err(Error::Unresolved(at)),
            None => Ok(()),
        }
    }
}

#[inline]
pub(crate) fn jump(rd: Reg, bytes: i32) -> Result<Word, Error> {
    Ok(Word::jal(rd, JumpOffset::new(bytes)?))
}

/// What goes `bytes` far, and leaves the address of what follows it in `link`: a jump, or two
/// instructions that use `scratch` if a jump does not reach.
#[inline]
pub(crate) fn goto(link: Reg, scratch: Reg, bytes: i32) -> (Word, Option<Word>) {
    if let Ok(near) = jump(link, bytes) {
        return (near, None);
    }
    let bytes = bytes.cast_unsigned();
    let address = Inst::Auipc {
        rd: scratch,
        value: Upper::nearest(bytes),
    };
    let jump = Inst::Jalr {
        rd: link,
        base: scratch,
        offset: Imm::lowest(bytes),
    };
    (address.encode(), Some(jump.encode()))
}

#[inline]
pub(crate) const fn open_branch(test: Test, rs1: Reg, rs2: Reg) -> Word {
    Word::branch(test, rs1, rs2, BranchOffset::ZERO)
}

/// What stands before the table of an image, for its first instruction to run and for the others
/// to find the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Header {
    /// Nothing: the code has no table, and starts with its first instruction.
    None,
    /// A jump over the table. The entries count from the table's own address.
    Jump,
    /// The image's address in a register, then the jump. The entries count from that address.
    Address(Reg),
    /// Like Address, with two unsigned 16-bit byte offsets per table word.
    /// Only for a single translation whose entries all fit in 64 KiB.
    Pairs(Reg),
}

impl Header {
    const fn table_words(self, entries: usize) -> usize {
        if matches!(self, Self::Pairs(_)) {
            entries.div_ceil(2)
        } else {
            entries
        }
    }

    fn write(self, entries: usize, words: &mut Vec<u32>) -> Result<(), Error> {
        match self {
            Self::None => return Ok(()),
            Self::Jump => {}
            Self::Address(rd) | Self::Pairs(rd) => {
                let value = Upper::ZERO;
                words.push(Inst::Auipc { rd, value }.encode().bits());
            }
        }
        let over = jump(Reg::ZERO, distance(0, entries + 1))?;
        words.push(over.bits());
        Ok(())
    }

    const fn words(self) -> usize {
        match self {
            Self::None => 0,
            Self::Jump => 1,
            Self::Address(_) | Self::Pairs(_) => 2,
        }
    }

    /// What the entries count from, in bytes from the image's start.
    pub(crate) const fn base(self) -> u32 {
        match self {
            Self::Jump => 4,
            Self::None | Self::Address(_) | Self::Pairs(_) => 0,
        }
    }
}

/// Finished code: a header, the table of the entries and the instructions, as the words to publish.
/// Only [`Code`] makes one, so that its words are instructions that were asked for one by one.
#[derive(Debug)]
pub struct Binary {
    pub(crate) words: Vec<u32>,
    pub(crate) table: Range<usize>,
    pub(crate) header: Header,
}

impl Binary {
    /// The header, with room for `entries` and for `body` words.
    fn new(header: &Header, entries: usize, body: usize) -> Result<Self, Error> {
        if matches!(header, Header::Pairs(_)) && !entries.is_multiple_of(2) {
            return Err(Error::PairedTable);
        }
        let entries = header.table_words(entries);
        let start = header.words();
        let mut words = Vec::new();
        words.try_reserve_exact(start + entries + body)?;
        header.write(entries, &mut words)?;
        Ok(Self {
            words,
            table: start..start + entries,
            header: *header,
        })
    }

    /// The next entry of the table, `offset` bytes after the first instruction.
    fn push_entry(&mut self, index: usize, offset: u32) -> Result<(), Error> {
        let first = self.table.end * 4;
        let first = u32::try_from(first).unwrap_or(u32::MAX);
        if matches!(self.header, Header::Pairs(_)) {
            let value = first.saturating_add(offset);
            let half = u16::try_from(value).map_err(|_| Error::TooLong(value as usize))?;
            if index.is_multiple_of(2) {
                self.words.push(u32::from(half));
            } else {
                *self.words.last_mut().ok_or(Error::Entry(index))? |= u32::from(half) << 16;
            }
        } else {
            self.words
                .push(first.wrapping_add(offset).wrapping_sub(self.header.base()));
        }
        Ok(())
    }

    pub fn words(&self) -> &[u32] {
        &self.words
    }

    /// The table words as the code finds them, including both offsets of each pair.
    pub fn table(&self) -> &[u32] {
        &self.words[self.table.clone()]
    }

    /// The address of each entry of the table once the image is at `image`.
    pub fn addresses(&self, image: u32) -> impl Iterator<Item = u32> {
        let base = image.wrapping_add(self.header.base());
        let table = self.table();
        let paired = matches!(self.header, Header::Pairs(_));
        let count = if paired { table.len() * 2 } else { table.len() };
        (0..count).map(move |i| {
            let offset = if paired {
                (table[i / 2] >> ((i % 2) * 16)) & 0xffff
            } else {
                table[i]
            };
            base.wrapping_add(offset)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Emitter, Word};

    const T0: Reg = Reg::new(5);

    fn refusal(write: impl FnOnce(&mut Code)) -> Option<Error> {
        let mut code = Code::default();
        write(&mut code);
        code.finish(Header::Jump).err()
    }

    #[test]
    fn what_cannot_be_encoded_is_refused_when_the_code_is_finished() {
        assert_eq!(refusal(|code| code.addi(T0, T0, 2047)), None);
        assert_eq!(
            refusal(|code| code.addi(T0, T0, 2048)),
            Some(Error::Immediate(2048))
        );
        assert_eq!(
            refusal(|code| code.sw(T0, T0, 4096)),
            Some(Error::Immediate(4096))
        );
        assert_eq!(
            refusal(|code| code.slli(T0, T0, 32)),
            Some(Error::Amount(32))
        );
        assert_eq!(
            refusal(|code| code.skip(Test::Eq, T0, T0, 1023)),
            Some(Error::Branch(4096))
        );
        assert_eq!(
            refusal(|code| code.jump_to(0x40000)),
            Some(Error::Jump(0x10_0000))
        );
    }

    #[test]
    fn an_instruction_left_out_is_refused_until_it_is_there() {
        assert_eq!(
            refusal(|code| {
                let _ = code.hole();
            }),
            Some(Error::Unresolved(0))
        );
        assert_eq!(
            refusal(|code| {
                let hole = code.hole();
                code.ret();
                code.jump_here(hole);
            }),
            None
        );
    }

    #[test]
    fn an_error_goes_with_the_instruction_that_is_cut() {
        assert_eq!(
            refusal(|code| {
                code.addi(T0, T0, 5000);
                code.truncate(0);
                code.ret();
            }),
            None
        );
        assert!(
            refusal(|code| {
                code.addi(T0, T0, 5000);
                code.ret();
                code.truncate(1);
            })
            .is_some()
        );
    }

    #[test]
    fn a_table_with_a_place_that_is_nowhere_is_refused() {
        let mut code = Code::with_capacity(2, 1).expect("room");
        code.set_entry(0, Some(0));
        code.ret();
        assert_eq!(
            code.duplicate()
                .and_then(|code| code.finish(Header::Jump))
                .err(),
            Some(Error::Entry(1))
        );
        code.set_entry(1, Some(0));
        let binary = code.finish(Header::Address(T0)).expect("finished");
        // auipc, jal, the table, ret: the table counts from the start.
        assert_eq!(binary.words(), [0x297, 0x00c0_006f, 16, 16, 0x8067]);
        assert!(binary.addresses(0x4000_0000).eq([0x4000_0010; 2]));
    }

    #[test]
    fn paired_entries_follow_the_final_instruction_sizes() {
        let mut code = Code::with_capacity(2, 2).expect("space for two entries");
        code.set_entry(0, Some(1));
        code.set_entry(1, Some(0));
        code.ret();
        code.ret();
        let header = Header::Pairs(T0);
        assert_eq!(code.image_words(header), 5);
        let plain = code
            .duplicate()
            .and_then(|c| c.finish(header))
            .expect("two short offsets");
        assert_eq!(
            plain.words(),
            [0x297, 0x0080_006f, 0x000c_0010, 0x8067, 0x8067]
        );
        assert!(plain.addresses(0x1000).eq([0x1010, 0x100c]));
        let compact = code
            .finish_compact(header, |_, _| {})
            .expect("two compressed returns");
        assert_eq!(compact.table(), [0x000c_000e]);
        assert!(compact.addresses(0x1000).eq([0x100e, 0x100c]));
    }

    #[test]
    fn paired_entries_cannot_lose_or_truncate_a_destination() {
        let header = Header::Pairs(T0);
        let mut odd = Code::with_capacity(1, 1).expect("one entry");
        odd.set_entry(0, Some(0));
        odd.ret();
        assert_eq!(odd.finish(header).err(), Some(Error::PairedTable));

        let mut code = Code::with_capacity(2, 16382).expect("an image just over 64 KiB");
        code.set_entry(0, Some(0));
        code.set_entry(1, Some(16381));
        code.extend(std::iter::repeat_n(Word::RETURN, 16382));
        assert_eq!(code.finish(header).err(), Some(Error::TooLong(65536)));
    }

    #[test]
    fn a_constant_takes_as_few_instructions_as_it_can() {
        let words = |value: u32| {
            let mut code = Code::default();
            code.li(T0, value);
            code.iter().copied().map(Word::bits).collect::<Vec<_>>()
        };
        assert_eq!(words(0), [0x0000_0293]);
        assert_eq!(words(0xffff_ffff), [0xfff0_0293]);
        assert_eq!(words(0x1000), [0x0000_12b7]);
        assert_eq!(words(0x1fff), [0x0000_22b7, 0xfff2_8293]);
    }
}
