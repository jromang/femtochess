//! One lease per linked image. Cloning a CPU shares the mapping, so only
//! the last reference can release its pages. No allocation during eviction.
use std::sync::Mutex;

const PAGE: usize = 4096;
pub(crate) const BYTES: usize = 2 * 1024 * 1024;
pub(crate) const SRAM: usize = 32 * 1024;
const LINE: usize = 64;
// Both arenas have 512 independently leasable units.
type Pages = Mutex<[bool; BYTES / PAGE]>;
static LINES: Pages = Mutex::new([false; SRAM / LINE]);
static PAGES: Pages = Mutex::new([false; BYTES / PAGE]);

#[derive(Debug)]
pub(crate) struct Lease {
    bytes_per_unit: usize,
    pages: &'static Pages,
    range: std::ops::Range<usize>,
}

impl Lease {
    pub(crate) fn acquire(bytes: usize) -> Option<Self> {
        Self::reserve(&PAGES, PAGE, bytes)
    }

    pub(crate) fn sram(bytes: usize) -> Option<Self> {
        Self::reserve(&LINES, LINE, bytes)
    }

    fn reserve(pages: &'static Pages, bytes_per_unit: usize, bytes: usize) -> Option<Self> {
        if bytes == 0 {
            return None;
        }
        let count = bytes.div_ceil(bytes_per_unit);
        let mut used = pages.lock().ok()?;
        let mut start = 0;
        for (i, &busy) in used.iter().enumerate() {
            if busy {
                start = i + 1;
            } else if i + 1 - start == count {
                let range = start..i + 1;
                used[range.clone()].fill(true);
                return Some(Self {
                    bytes_per_unit,
                    pages,
                    range,
                });
            }
        }
        None
    }

    pub(crate) fn offset(&self) -> usize {
        self.range.start * self.bytes_per_unit
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        if let Ok(mut used) = self.pages.lock() {
            used[self.range.clone()].fill(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_reuse_after_last_snapshot() {
        use std::sync::Arc;
        let code = Arc::new(Lease::acquire(PAGE + 1).unwrap());
        let snapshot = code.clone();
        let other = Lease::acquire(BYTES - 2 * PAGE).unwrap();
        assert_eq!(other.offset(), 2 * PAGE);
        drop(code);
        assert!(Lease::acquire(1).is_none());
        drop(snapshot);
        assert_eq!(Lease::acquire(PAGE * 2).unwrap().offset(), 0);
        drop(other);
        assert!(Lease::acquire(BYTES).is_some());
    }

    #[test]
    fn traces_and_hot_code_cannot_share_a_cache_line() {
        let trace = Lease::sram(52).unwrap();
        let hot = Lease::sram(SRAM - LINE).unwrap();
        assert_eq!(trace.offset(), 0);
        assert_eq!(hot.offset(), LINE);
        assert!(Lease::sram(1).is_none());
        drop(hot);
        assert_eq!(Lease::sram(256).unwrap().offset(), LINE);
    }

    #[test]
    fn rejects_empty_overflow_and_fragmentation() {
        static TEST: Pages = Mutex::new([false; BYTES / PAGE]);
        let reserve = |n| Lease::reserve(&TEST, PAGE, n);
        assert!(reserve(0).is_none());
        assert!(reserve(usize::MAX).is_none());
        let first = reserve(PAGE).unwrap();
        let _middle = reserve(BYTES - 2 * PAGE).unwrap();
        drop(first);
        assert!(reserve(2 * PAGE).is_none());
        assert_eq!(reserve(PAGE).unwrap().offset(), 0);
    }
}
