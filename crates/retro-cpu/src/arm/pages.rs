//! The RAM of a machine at rest, its pages shared with the other copies of the game.

use std::sync::{Arc, Mutex, Weak};

// The live game and the compact copy at each ply can be siblings.
// A weak reference lets either reuse the last saved pages, while each
// snapshot owns the exact data it needs, including the hash table.
type PageList = Vec<Arc<[u8]>>;
#[derive(Clone, Default)]
pub struct Pages {
    pub(super) saved: Arc<PageList>,
    pub(super) last: Arc<Mutex<Weak<PageList>>>,
}

debug_of! { [impl std::fmt::Debug for Pages] "Pages" }
impl Pages {
    pub fn save(&mut self, ram: &mut Vec<u8>) {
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
        self.saved = Arc::new(
            pages
                .iter()
                .enumerate()
                .map(|(i, page)| match base.get(i) {
                    Some(shared) if **shared == page[..] => shared.clone(),
                    _ => Arc::from(&page[..]),
                })
                .collect(),
        );
        *last = Arc::downgrade(&self.saved);
        *ram = Vec::new();
    }
    pub fn restore(&self, ram: &mut Vec<u8>) {
        ram.reserve_exact(self.saved.len() * 1024);
        for p in self.saved.iter() {
            ram.extend_from_slice(p);
        }
    }
}
