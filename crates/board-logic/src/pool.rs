//! Leases on a memory arena cut into equal units: the pages and the cache lines that hold the code
//! the JITs publish. Cloning a CPU shares its lease, so only the last reference can release its
//! units. Nothing is allocated, on a lease's start or end.

use std::ops::Range;
use std::sync::Mutex;

/// An arena of `UNITS` units, each free or leased.
#[derive(Debug)]
pub struct Pool<const UNITS: usize> {
    bytes_per_unit: usize,
    leased: Mutex<[bool; UNITS]>,
}

impl<const UNITS: usize> Pool<UNITS> {
    /// An arena of `UNITS` × `bytes_per_unit` bytes (one at least), all free.
    pub const fn new(bytes_per_unit: usize) -> Pool<UNITS> {
        Pool {
            bytes_per_unit,
            leased: Mutex::new([false; UNITS]),
        }
    }

    /// Leases the first free units in a row that hold `bytes`; `None` for no byte, or when no such
    /// row is left.
    pub fn lease(&'static self, bytes: usize) -> Option<Lease<UNITS>> {
        if bytes == 0 {
            return None;
        }
        let count = bytes.div_ceil(self.bytes_per_unit);
        // A panic while the units were being marked leaves them unknown: no more code is published.
        let mut leased = self.leased.lock().ok()?;
        let mut start = 0;
        for (i, &busy) in leased.iter().enumerate() {
            if busy {
                start = i + 1;
            } else if i + 1 - start == count {
                let units = start..i + 1;
                leased[units.clone()].fill(true);
                return Some(Lease { pool: self, units });
            }
        }
        None
    }
}

/// Units of a [`Pool`], leased until this is dropped.
#[derive(Debug)]
pub struct Lease<const UNITS: usize> {
    pool: &'static Pool<UNITS>,
    units: Range<usize>,
}

impl<const UNITS: usize> Lease<UNITS> {
    /// Where the units start, in bytes from the arena's start.
    pub fn offset(&self) -> usize {
        self.units.start * self.pool.bytes_per_unit
    }
}

impl<const UNITS: usize> Drop for Lease<UNITS> {
    fn drop(&mut self) {
        if let Ok(mut leased) = self.pool.leased.lock() {
            leased[self.units.clone()].fill(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    const PAGE: usize = 4096;
    const UNITS: usize = 8;
    const BYTES: usize = UNITS * PAGE;

    #[test]
    fn the_units_are_free_again_after_the_last_reference() {
        static PAGES: Pool<UNITS> = Pool::new(PAGE);
        let code = Arc::new(PAGES.lease(PAGE + 1).unwrap());
        let snapshot = code.clone();
        let other = PAGES.lease(BYTES - 2 * PAGE).unwrap();
        assert_eq!(other.offset(), 2 * PAGE);
        drop(code);
        assert!(PAGES.lease(1).is_none());
        drop(snapshot);
        assert_eq!(PAGES.lease(PAGE * 2).unwrap().offset(), 0);
        drop(other);
        assert!(PAGES.lease(BYTES).is_some());
    }

    #[test]
    fn two_leases_never_share_a_unit() {
        static LINES: Pool<UNITS> = Pool::new(64);
        let trace = LINES.lease(52).unwrap();
        let hot = LINES.lease(7 * 64).unwrap();
        assert_eq!(trace.offset(), 0);
        assert_eq!(hot.offset(), 64);
        assert!(LINES.lease(1).is_none());
        drop(hot);
        assert_eq!(LINES.lease(256).unwrap().offset(), 64);
    }

    #[test]
    fn nothing_too_much_and_pieces_apart_are_refused() {
        static PAGES: Pool<UNITS> = Pool::new(PAGE);
        assert!(PAGES.lease(0).is_none());
        assert!(PAGES.lease(BYTES + 1).is_none());
        assert!(PAGES.lease(usize::MAX).is_none());
        let first = PAGES.lease(PAGE).unwrap();
        let _middle = PAGES.lease(BYTES - 2 * PAGE).unwrap();
        drop(first);
        // Two pages are free, one at each end.
        assert!(PAGES.lease(2 * PAGE).is_none());
        assert_eq!(PAGES.lease(PAGE).unwrap().offset(), 0);
    }

    #[test]
    fn threads_lease_different_units() {
        static PAGES: Pool<UNITS> = Pool::new(PAGE);
        let leases: Vec<Lease<UNITS>> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..UNITS)
                .map(|_| scope.spawn(|| PAGES.lease(PAGE).unwrap()))
                .collect();
            threads.into_iter().map(|t| t.join().unwrap()).collect()
        });
        let mut offsets: Vec<usize> = leases.iter().map(Lease::offset).collect();
        offsets.sort_unstable();
        let expected: Vec<usize> = (0..UNITS).map(|n| n * PAGE).collect();
        assert_eq!(offsets, expected);
    }
}
