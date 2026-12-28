//! Linked ARM26 regions. Pages come from a program profile or live execution.
//! All native stores check the page map. A write to translated text exits
//! before modifying any register and the slow bus invalidates that image.
use super::{Arc, Board, Core, N, Port, ROM, Z};
use crate::rv32::Linked;
use emit::Compiler;

#[cfg(feature = "arm-jit-check")]
mod check;
mod emit;
#[cfg(feature = "arm-jit-check")]
pub use check::check_blocks;
#[cfg(all(test, feature = "jit-check"))]
pub(crate) use check::check_bounds;

// Mixed pages (interrupt vectors alongside changing clock data) would
// otherwise trigger publication on every tick. Interpret only that page.
const MIXED: u8 = 3;
const PAGE: u32 = 8;
const MAX_TEXT: usize = 0x40000;
#[derive(Clone, Default)]
pub(super) struct Cache {
    regions: [Region; 2],
    protected: Vec<u8>,
}
#[derive(Clone, Default)]
struct Region {
    pages: Vec<u8>,
    precise: Vec<bool>,
    native: Option<Arc<Linked>>,
    parked: std::sync::Weak<Linked>,
    latest: Arc<std::sync::Mutex<Option<Arc<Linked>>>>,
    countdown: u32,
    text: u32,
}
impl Cache {
    /// Seed the first translation of a downloaded image. These pages still
    /// go through the normal write guards and invalidation on a store.
    pub(super) fn seed_ram(&mut self, size: usize, code: &[std::ops::Range<usize>]) {
        let region = &mut self.regions[0];
        if !region.pages.is_empty() {
            return;
        }
        region.pages.resize(size.min(MAX_TEXT) >> PAGE, 0);
        for span in code {
            if let Some(pages) = region.pages.get_mut(span.start >> PAGE..span.end >> PAGE) {
                pages.fill(1);
            }
        }
    }

    // A takeback can only reuse its own mapping. Keep one strong owner
    // per bank so old plies cannot fill the board's executable arena.
    pub(super) fn park(&mut self) {
        for r in &mut self.regions {
            if let Some(native) = r.native.take() {
                r.parked = Arc::downgrade(&native);
                *r.latest
                    .lock()
                    .expect("no thread should have panicked with the mapping") = Some(native);
            }
        }
    }
    pub(super) fn resume(&mut self) {
        for r in &mut self.regions {
            r.native = std::mem::take(&mut r.parked).upgrade();
        }
    }
    pub(super) fn invalidate(&mut self, a: u32) {
        let page = (a >> PAGE) as usize;
        if self.protected.get(page) == Some(&1) {
            self.regions[0].native = None;
            self.regions[0].pages[page] = MIXED;
            self.protected.fill(0);
        }
    }
}

impl<P: Port> Core<P> {
    pub(super) fn native(&mut self, budget: u32) -> u32 {
        let pc = self.regs.pc;
        let rom = pc >= ROM;
        let offset = pc & !ROM;
        let mem = if rom { &*self.rom } else { &self.ram };
        if offset as usize >= mem.len().min(MAX_TEXT) || pc & 3 != 0 {
            return 0;
        }
        let cache = &mut self.native.code;
        let region = &mut cache.regions[usize::from(rom)];
        let page = (offset >> PAGE) as usize;
        if region.precise.is_empty() {
            region
                .pages
                .resize(mem.len().min(MAX_TEXT).div_ceil(1 << PAGE), 0);
            region.precise.resize(region.pages.len(), false);
            region.countdown = 8192;
            cache.protected.resize(self.ram.len() >> PAGE, 0);
        }
        if region.pages[page] == MIXED {
            return 0;
        }
        if region.pages[page] != 2 || region.native.is_none() {
            // Short slices during a serial transfer often end in the
            // middle of a basic block. Keep those pages interruptible.
            region.precise[page] |= budget < 256;
            region.pages[page] = 1;
            region.countdown -= 1;
            if region.countdown != 0 {
                return 0;
            }
            // The serial module downloads code to RAM. Batch discoveries
            // once the image outgrows the 64 KiB hot tier.
            region.countdown = if self.board == Board::Module && !rom && region.text > 65536 {
                65536
            } else {
                16384
            };
            let k = if rom { self.wait } else { 1 };
            // Release the previous allocation before requesting a replacement.
            *region
                .latest
                .lock()
                .expect("no thread should have panicked with the mapping") = None;
            let Some((text, native)) =
                Compiler::build(mem, &region.pages, &region.precise, self.ram.len(), rom, k)
            else {
                region.countdown = 1 << 27;
                return 0;
            };
            region.text = text;
            region.native = Some(Arc::new(native));
            for (i, p) in region.pages.iter_mut().enumerate() {
                if *p == 1 || *p == 2 {
                    *p = 2;
                    if !rom {
                        cache.protected[i] = 1;
                    }
                }
            }
        }
        if offset >= region.text {
            return 0;
        }
        let f = &mut self.regs.r;
        let psr = f[15];
        if psr & (N | Z) == N | Z {
            return 0;
        }
        f[22] = u32::from(self.io.latch());
        f[16] = offset;
        f[17] = budget;
        f[18] = 0;
        f[19] = if psr & Z != 0 { 0 } else { (psr & N) | 1 };
        f[20] = psr >> 29 & 1;
        f[21] = psr >> 28 & 1;
        f[15] &= 0x0fff_ffff;
        region
            .native
            .as_ref()
            .expect("the region should be translated by this point")
            .enter(f, &mut self.ram, &cache.protected, None);
        if f[17] == budget {
            f[15] = psr;
            return 0;
        }
        self.io.set_latch(f[22] as u8);
        f[15] = f[15] | (f[19] & N) | if f[19] == 0 { Z } else { 0 } | f[20] << 29 | f[21] << 28;
        self.regs.pc = f[16];
        budget.wrapping_sub(f[17])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn write_to_translated_ram_disables_that_page() {
        let mut cache = Cache {
            protected: vec![1, 0, 1],
            ..Default::default()
        };
        cache.regions[0].pages = vec![2, 0, 2];
        cache.invalidate(0x100);
        assert_eq!(cache.protected, [1, 0, 1]);
        cache.invalidate(0x2ff);
        assert_eq!(cache.regions[0].pages, [2, 0, MIXED]);
        assert_eq!(cache.protected, [0, 0, 0]);
    }
}
