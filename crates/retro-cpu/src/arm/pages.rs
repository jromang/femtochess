//! The RAM of a machine at rest, its pages shared with the other copies of the game.

use std::sync::{Arc, Mutex, Weak};

// The live game and the compact copy at each ply can be siblings.
// A weak reference lets either reuse the last saved pages, while each
// snapshot owns the exact data it needs, including the hash table.
type PageList = Vec<Arc<[u8]>>;

/// Keep the contiguous allocation without keeping a discarded ply alive.
#[derive(Default)]
pub(crate) struct Spare {
    ram: Vec<u8>,
    source: Weak<PageList>,
}

debug_of! { [impl std::fmt::Debug for Spare] "Spare" }

impl Spare {
    pub(crate) fn capacity(&self) -> usize {
        self.ram.capacity()
    }
}

#[derive(Clone, Default)]
pub struct Pages {
    pub(super) saved: Arc<PageList>,
    pub(super) last: Arc<Mutex<Weak<PageList>>>,
}

debug_of! { [impl std::fmt::Debug for Pages] "Pages" }

struct Block<'a>(&'a [u8]);

impl serde::Serialize for Block<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(self.0)
    }
}

impl Pages {
    // At power-on the DOS hash tables alone can span several MiB. The
    // compact snapshot already shares consecutive identical pages.
    pub(crate) fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::Serialize;
        let runs = self
            .saved
            .chunk_by(Arc::ptr_eq)
            .map(|run| (run.len(), Block(run[0].as_ref())))
            .collect::<Vec<_>>();
        runs.serialize(serializer)
    }

    pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
        decoder: D,
    ) -> Result<Self, D::Error> {
        use serde::{Deserialize, de::Error};
        const MAX_PAGES: usize = 12 * 1024;
        let runs = Vec::<(usize, &[u8])>::deserialize(decoder)?;
        let mut pages = Vec::new();
        for (count, bytes) in runs {
            if count == 0 || count > MAX_PAGES - pages.len() || bytes.len() != 1024 {
                return Err(D::Error::custom("invalid DOS memory run"));
            }
            pages.resize(pages.len() + count, Arc::from(bytes));
        }
        let saved = Arc::new(pages);
        Ok(Self {
            last: Arc::new(Mutex::new(Arc::downgrade(&saved))),
            saved,
        })
    }

    pub fn save(&mut self, ram: &mut Vec<u8>) {
        self.snapshot(ram, |_| false);
        *ram = Vec::new();
    }

    pub(crate) fn park(
        &mut self,
        ram: &mut Vec<u8>,
        unchanged: impl Fn(std::ops::Range<usize>) -> bool,
    ) -> Spare {
        self.snapshot(ram, unchanged);
        Spare {
            ram: std::mem::take(ram),
            source: Arc::downgrade(&self.saved),
        }
    }

    pub(crate) fn resume(
        &self,
        spare: Spare,
    ) -> Result<Vec<u8>, std::collections::TryReserveError> {
        let mut ram = spare.ram;
        // The weak reference prevents address reuse. Only the exact
        // immutable snapshot can resume without reconstructing the bytes.
        if spare.source.as_ptr() != Arc::as_ptr(&self.saved) {
            ram.clear();
            ram.try_reserve_exact(self.byte_len())?;
            self.restore(&mut ram);
        }
        Ok(ram)
    }

    fn snapshot(&mut self, ram: &[u8], unchanged: impl Fn(std::ops::Range<usize>) -> bool) {
        if ram.is_empty() {
            return;
        }
        let mut last = self
            .last
            .lock()
            .expect("no thread should panic while it holds the last pages");
        let previous = last.upgrade();
        let base = previous.as_ref().unwrap_or(&self.saved);
        let (pages, rest) = ram.as_chunks::<1024>();
        assert!(rest.is_empty());
        // DOS programs initialise large hash tables with a repeated pattern.
        // Share consecutive identical pages even in the very first snapshot.
        let mut last_new: Option<Arc<[u8]>> = None;
        self.saved = Arc::new(
            pages
                .iter()
                .enumerate()
                .map(|(i, page)| {
                    // A sibling may have saved a different position since this
                    // machine resumed. Only our own snapshot backs clean bytes.
                    let start = i * page.len();
                    if let Some(own) = self.saved.get(i)
                        && unchanged(start..start + page.len())
                    {
                        #[cfg(feature = "jit-check")]
                        assert!(
                            **own == page[..],
                            "untouched RAM must match the resumed snapshot"
                        );
                        return own.clone();
                    }
                    match base.get(i) {
                        Some(shared) if **shared == page[..] => shared.clone(),
                        _ => {
                            if let Some(shared) = &last_new
                                && **shared == page[..]
                            {
                                return shared.clone();
                            }
                            let new: Arc<[u8]> = Arc::from(&page[..]);
                            last_new = Some(new.clone());
                            new
                        }
                    }
                })
                .collect(),
        );
        *last = Arc::downgrade(&self.saved);
    }
    pub(crate) fn byte_len(&self) -> usize {
        self.saved.len() * 1024
    }
    pub fn restore(&self, ram: &mut Vec<u8>) {
        ram.reserve_exact(self.byte_len());
        for p in self.saved.iter() {
            ram.extend_from_slice(p);
        }
    }
}
