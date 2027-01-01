//! DOS write tracking shares the bytes used to validate translated code.

use std::ops::Range;

pub(super) const PAGE: usize = 512;
pub(super) const UNKNOWN: u8 = 0;
// Distinct from both JIT ways, their complements and the zero written by
// native stores. Only a restore can establish equality with the saved RAM.
const CLEAN: u8 = 3;

// Code can start part-way through a physical bucket. Its tag lives at
// bucket + 1, with room for invalidating the preceding and following tags.
pub(super) fn count(bank: usize) -> usize {
    bank.div_ceil(PAGE) + 2
}

#[derive(Clone, Debug, Default)]
pub(super) struct Marks {
    pub(super) tags: Vec<u8>,
    word_segments: u32,
}

impl Marks {
    pub(super) fn restored(&mut self, len: usize) {
        self.word_segments = 0;
        self.tags.clear();
        self.ensure(len, CLEAN);
    }

    // Missing tags force a byte comparison at snapshot time and prevent
    // entry into native code until the whole write window is available.
    pub(super) fn ensure(&mut self, len: usize, initial: u8) -> bool {
        let size = count(len);
        if let Err(error) = self
            .tags
            .try_reserve_exact(size.saturating_sub(self.tags.len()))
        {
            eprintln!("DOS: comparing all snapshot pages, cannot allocate marks: {error}");
            return false;
        }
        self.tags.resize(size, initial);
        true
    }

    pub(super) fn forget_code(&mut self) {
        // A sibling can replace an image between runs. Its cache changes
        // cannot affect untouched RAM in this machine.
        for tag in &mut self.tags {
            if *tag != CLEAN {
                *tag = UNKNOWN;
            }
        }
    }

    // A real-mode segment can touch two 64 KiB banks, including a
    // word starting at offset FFFFh. Keep both until the next restore.
    pub(super) fn compare_segments(&mut self, banks: u32) {
        self.word_segments |= banks | (banks << 1);
    }

    pub(super) fn unchanged(&self, range: Range<usize>) -> bool {
        if self.word_segments != 0 {
            let first = range.start >> u16::BITS;
            let last = range.end.saturating_sub(1) >> u16::BITS;
            if first != last
                || first >= u32::BITS as usize
                || self.word_segments & (1 << first) != 0
            {
                return false;
            }
        }
        self.tags
            .get(range.start / PAGE + 1..range.end.div_ceil(PAGE) + 1)
            .is_some_and(|tags| tags.iter().all(|&tag| tag == CLEAN))
    }

    // A scalar store can straddle two buckets. Include the preceding
    // bucket in case the end of a translated instruction overlaps it.
    #[inline]
    pub(super) fn store(&mut self, address: u32) {
        if let Some(tags) = self
            .tags
            .get_mut(address as usize / PAGE..)
            .and_then(|s| s.first_chunk_mut::<3>())
        {
            *tags = [UNKNOWN; 3];
        }
    }

    pub(super) fn edit(&mut self, range: Range<usize>) {
        let start = range.start / PAGE;
        let end = (range.end.div_ceil(PAGE) + 1).min(self.tags.len());
        if let Some(tags) = self.tags.get_mut(start..end) {
            tags.fill(UNKNOWN);
        }
    }
}
