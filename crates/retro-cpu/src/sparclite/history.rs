//! The RAM of a machine at rest: the pages that hold the program's state, and one transposition
//! table for all.

use super::SIZE;
use std::sync::{Arc, Mutex};

// Revision 518 on the 1 MiB board uses the upper 768 KiB for
// transposition tables. As on the 68k tournament machines, takeback
// keeps recent table entries. Only changed pages of program and game
// state need a new copy. The running CPU always sees contiguous RAM.
pub(super) const STATE: usize = 0x40000 / 4;
const PAGE: usize = 128;
#[derive(Clone, Default)]
pub(super) struct History {
    pub(super) pages: Vec<Arc<[u32]>>,
    pub(super) pool: Arc<Mutex<Box<[u32]>>>,
}
impl History {
    pub(super) fn save(&mut self, ram: &mut Box<[u32]>) {
        if ram.is_empty() {
            return;
        }
        for (i, page) in ram[..STATE]
            .as_chunks::<PAGE>()
            .0
            .iter()
            .map(<[u32; 128]>::as_slice)
            .enumerate()
        {
            if i >= self.pages.len() {
                self.pages.push(Arc::from(page));
            } else if &*self.pages[i] != page {
                self.pages[i] = Arc::from(page);
            }
        }
        *self
            .pool
            .lock()
            .expect("no thread should panic while it holds the pool") = std::mem::take(ram);
    }
    pub(super) fn resume(&self) -> Box<[u32]> {
        let mut ram = std::mem::take(
            &mut *self
                .pool
                .lock()
                .expect("no thread should panic while it holds the pool"),
        );
        if ram.is_empty() {
            ram = vec![0; SIZE / 4].into_boxed_slice();
        }
        for (dest, page) in ram.as_chunks_mut::<PAGE>().0.iter_mut().zip(&self.pages) {
            dest.copy_from_slice(page);
        }
        ram
    }
}
