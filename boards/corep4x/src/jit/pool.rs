//! One lease per linked image. Cloning a CPU shares the mapping, so only
//! the last reference can release its pages. No allocation during eviction.
use std::sync::Mutex;

const PAGE: usize = 4096;
pub(crate) const BYTES: usize = 2 * 1024 * 1024;
type Pages = Mutex<[bool; BYTES / PAGE]>;
static PAGES: Pages = Mutex::new([false; BYTES / PAGE]);

#[derive(Debug)]
pub(crate) struct Lease {
    pages: &'static Pages,
    range: std::ops::Range<usize>,
}

impl Lease {
    pub(crate) fn acquire(bytes: usize) -> Option<Self> {
        Self::reserve(&PAGES, bytes)
    }

    fn reserve(pages: &'static Pages, bytes: usize) -> Option<Self> {
        if !(1..=BYTES).contains(&bytes) {
            return None;
        }
        let count = bytes.div_ceil(PAGE);
        let mut used = pages.lock().ok()?;
        let mut start = 0;
        for (i, &busy) in used.iter().enumerate() {
            if busy {
                start = i + 1;
            } else if i + 1 - start == count {
                let range = start..i + 1;
                used[range.clone()].fill(true);
                return Some(Self { pages, range });
            }
        }
        None
    }

    pub(crate) fn offset(&self) -> usize {
        self.range.start * PAGE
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
    fn rejects_empty_overflow_and_fragmentation() {
        static TEST: Pages = Mutex::new([false; BYTES / PAGE]);
        let reserve = |n| Lease::reserve(&TEST, n);
        assert!(reserve(0).is_none());
        assert!(reserve(usize::MAX).is_none());
        let first = reserve(PAGE).unwrap();
        let _middle = reserve(BYTES - 2 * PAGE).unwrap();
        drop(first);
        assert!(reserve(2 * PAGE).is_none());
        assert_eq!(reserve(PAGE).unwrap().offset(), 0);
    }
}
