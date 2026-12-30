//! An image owns its counters and both generations. A snapshot can share
//! translated code but never transfers its profile to different guest text.
use super::{Bounds, INSTALL, Image, Native};
use femtochess_rv32::{Binary, Code, Error, Hot, Layout};
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicU32, Ordering},
};

// The engine and the V5 worker may run concurrently. The global count
// only skips TLS on the reset/input path. A different engine's search
// never gives a booting thread permission to contribute samples.
static SEARCHERS: AtomicU32 = AtomicU32::new(0);
thread_local! {
    static SEARCH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn searching() -> bool {
    SEARCH.get()
}

/// Collect samples only while the guest is answering a move. An already
/// published translation stays available across phases and takebacks.
pub fn with_search<T>(run: impl FnOnce() -> T) -> T {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            SEARCH.set(false);
            SEARCHERS.fetch_sub(1, Ordering::Relaxed);
        }
    }
    if SEARCH.replace(true) {
        return run();
    }
    SEARCHERS.fetch_add(1, Ordering::Relaxed);
    let _reset = Reset;
    run()
}

// The single-engine board harness replays a saved position on both cores.
#[cfg(feature = "board-bench")]
static REPLAY: AtomicU32 = AtomicU32::new(0);

#[cfg(feature = "board-bench")]
/// Freeze the current translations for the entire replay. Even a short
/// first search can leave an image with an unfinished profile.
pub fn replay<T>(first_only: bool, run: impl FnOnce() -> T) -> T {
    struct Reset(u32);
    impl Drop for Reset {
        fn drop(&mut self) {
            REPLAY.store(self.0, Ordering::Relaxed);
        }
    }
    let _reset = Reset(REPLAY.swap(if first_only { 1 } else { 2 }, Ordering::Relaxed));
    run()
}

#[derive(Debug)]
pub(crate) enum Plan {
    Warm(Seed),
    Ready(Hot),
}

#[derive(Debug)]
pub(crate) struct Seed {
    layout: Layout,
    /// The code before it was compressed.
    raw: Code,
    #[cfg(all(feature = "rv32-bench", target_os = "linux"))]
    guest: Option<(Box<[u8]>, u32, u32)>,
    // Absolute Tier 1 addresses, filled by the publisher after relaxation.
    cold: Vec<u32>,
    heat: Vec<u32>,
    calls: u32,
    clocks: u32,
}

#[cfg(all(feature = "rv32-bench", target_os = "linux"))]
impl Image {
    #[cfg(feature = "m68k-jit")]
    pub(crate) fn with_guest(mut self, text: &[u8], base: u32, anchor: Option<u32>) -> Self {
        if let Some(anchor) = anchor
            && let Some(Plan::Warm(seed)) = &mut self.plan
        {
            seed.guest = Some((text.into(), base, anchor));
        }
        self
    }

    /// Exact 68k text, address and guarded A5 value for the Linux bench.
    pub fn aot_guest(&self) -> Option<(&[u8], u32, u32)> {
        let Some(Plan::Warm(seed)) = &self.plan else {
            return None;
        };
        let (text, base, anchor) = seed.guest.as_ref()?;
        Some((text, *base, *anchor))
    }

    /// Pre-relaxation words and control-flow boundaries for the offline
    /// 68040 experiment. The board does not expose a native code loader.
    pub fn aot_source(&self) -> Option<(Vec<u32>, usize, usize)> {
        let Some(Plan::Warm(seed)) = &self.plan else {
            return None;
        };
        let fidelity = self.bounds.cpu == "68k"
            && self.bounds.text == 0x4000
            && self.bounds.bank == 0x8000
            && self.bounds.window_bytes == 0x100000
            && self.bounds.rom_bytes == 0x20000;
        if !fidelity {
            return None;
        }
        // The header and the table are before the first instruction.
        let raw = seed
            .raw
            .duplicate()
            .and_then(|raw| raw.finish(seed.layout.header));
        let raw = raw.ok()?.words().to_vec();
        let first = raw.len() - seed.raw.len();
        let layout = seed.layout;
        Some((raw, first + layout.dispatch, first + layout.exit))
    }
}

impl Seed {
    /// Keep a fallible, pre-relaxation copy only during warmup. Code with
    /// live PC-relative long transfers is checked again during extraction.
    #[cfg(any(
        test,
        feature = "m68k-jit",
        feature = "h8-jit",
        feature = "avr-jit",
        feature = "arm-jit",
        feature = "sparc-jit"
    ))]
    pub(crate) fn new(code: &Code, layout: Layout) -> Option<Self> {
        let bytes = code.entries().checked_mul(layout.stride as usize)?;
        if !super::COMPRESSED
            || bytes > 65536
            || code.entries() >= 0x8000
            || layout.exit >= code.len()
        {
            return None;
        }
        // Without the memory for it there is no second translation.
        let raw = code.duplicate().ok()?;
        let mut cold = Vec::new();
        let mut heat = Vec::new();
        cold.try_reserve_exact(code.entries())
            .and_then(|()| heat.try_reserve_exact(bytes.div_ceil(64)))
            .ok()?;
        heat.resize(bytes.div_ceil(64), 0);
        Some(Self {
            #[cfg(all(feature = "rv32-bench", target_os = "linux"))]
            guest: None,
            layout,
            raw,
            cold,
            heat,
            calls: 0,
            clocks: 0,
        })
    }

    pub(super) fn link(&mut self, image: u32, binary: &Binary) {
        self.cold.extend(binary.addresses(image));
    }

    fn observe(&mut self, (pc, left): (u32, u32), frame: &[u32; 23]) -> bool {
        self.calls += 1;
        let spent = left.wrapping_sub(frame[17]);
        // A failed guard resumes interpretation. Do not rank it as work.
        if spent != 0 {
            self.clocks = self.clocks.saturating_add(spent);
            if let Some(slot) = self.heat.get_mut((pc / 64) as usize) {
                *slot += spent.min(256);
            }
            // Sample the guest PC inside long direct chains when an
            // interrupt or scheduler deadline ended this native call.
            if frame[17] as i32 <= 0
                && let Some(slot) = self.heat.get_mut((frame[16] / 64) as usize)
            {
                *slot += 128;
            }
        }
        self.calls >= 4096 || self.clocks >= 125_000 && self.calls >= 128
    }

    fn promote(self, bounds: Bounds) -> Option<Promotion> {
        if self.cold.len() != self.raw.entries() || self.clocks < 4096 {
            return None;
        }
        // The first translation goes on alone if there is no second one.
        let (hot, entry) = self.hottest().ok()?;
        let mut pages = [0u32; 32];
        for (index, _) in hot.labels() {
            let page = index * self.layout.stride as usize / 64;
            pages[page / 32] |= 1 << (page % 32);
        }
        let mut image = Image {
            binary: entry,
            bounds,
            plan: Some(Plan::Ready(hot)),
            #[cfg(feature = "i386-jit")]
            address: None,
        };
        let mapping = INSTALL.get()?(&mut image)?;
        Some(Promotion { mapping, pages })
    }

    /// The second translation of the six busiest ranges, or of as many of them as fit, and its
    /// entry.
    fn hottest(&self) -> Result<(Hot, Binary), Error> {
        let mut ranges = Vec::new();
        ranges.try_reserve_exact(self.heat.len())?;
        ranges.extend(
            (0..=u16::MAX)
                .step_by(64)
                .zip(&self.heat)
                .filter(|(_, count)| **count > 0)
                .map(|(pc, _)| pc),
        );
        ranges.sort_unstable_by_key(|&pc| std::cmp::Reverse(self.heat[usize::from(pc) / 64]));
        ranges.truncate(6);
        let mut hot = loop {
            match self.layout.second(&self.raw, &self.cold, &ranges, 14) {
                Ok(hot) => break hot,
                Err(error) if ranges.len() < 2 => return Err(error),
                Err(_) => ranges.truncate(ranges.len() / 2),
            }
        };
        hot.stats.samples = self.calls;
        hot.stats.ranges = ranges.len().try_into().unwrap_or(u32::MAX);
        // Recreate the original prologue and its table's geometry. Every
        // cold slot initially points to the still-owned Tier 1 body.
        let entry = self.layout.entry(&self.raw, &self.cold)?;
        Ok((hot, entry))
    }
}

/// For the tests that ask for the second translation of each part of a text (`words.rs`).
#[cfg(all(
    any(test, feature = "test-platform"),
    feature = "m68k-jit",
    feature = "h8-jit",
    feature = "avr-jit",
    feature = "sparc-jit",
    feature = "arm-jit"
))]
impl Seed {
    /// How many parts of the text have a count.
    pub(super) fn parts(&self) -> usize {
        self.heat.len()
    }

    /// The profile of a search that spent its time in `parts` alone, each a little less than the
    /// one before.
    pub(super) fn busy(&self, parts: std::ops::Range<usize>) -> Self {
        let mut seed = Self {
            layout: self.layout,
            raw: self.raw.duplicate().expect("room"),
            #[cfg(all(feature = "rv32-bench", target_os = "linux"))]
            guest: None,
            cold: self.cold.clone(),
            heat: self.heat.clone(),
            calls: 4096,
            clocks: 125_000,
        };
        for (heat, part) in (1..=1000).rev().zip(parts) {
            if let Some(slot) = seed.heat.get_mut(part) {
                *slot = heat;
            }
        }
        seed
    }

    /// Hands the second translation to the platform; whether there was one.
    pub(super) fn publish(self, bounds: Bounds) -> bool {
        self.promote(bounds).is_some()
    }
}

type Mapping = Arc<dyn Native>;
#[derive(Debug)]
struct Promotion {
    mapping: Mapping,
    // At most 64 KiB of guest text, one bit per profiled 64-byte range.
    pages: [u32; 32],
}

#[derive(Debug)]
pub(super) struct Tier {
    // A published None permanently selects Tier 1. No lock on the hot path.
    selected: OnceLock<Option<Promotion>>,
    calls: AtomicU32,
    warm: Mutex<Option<Seed>>,
}

impl Tier {
    pub(super) fn new(plan: Option<Plan>) -> Self {
        if let Some(Plan::Warm(seed)) = plan {
            Self {
                selected: OnceLock::new(),
                calls: AtomicU32::new(0),
                warm: Mutex::new(Some(seed)),
            }
        } else {
            Self::disabled()
        }
    }
    pub(super) fn disabled() -> Self {
        Self {
            selected: OnceLock::from(None),
            calls: AtomicU32::new(0),
            warm: Mutex::new(None),
        }
    }
    // Keep cold entries on their original dispatch table. The promoted
    // table still covers every PC for indirect jumps inside a hot call.
    #[inline]
    pub(super) fn select<'a>(&'a self, pc: u32, first: &'a Mapping) -> (&'a Mapping, bool) {
        #[cfg(feature = "board-bench")]
        let replay = REPLAY.load(Ordering::Relaxed);
        #[cfg(not(feature = "board-bench"))]
        let replay = 0;
        if replay == 1 {
            return (first, false);
        }
        match self.selected.get() {
            None if replay != 0 => (first, false),
            None => (first, SEARCHERS.load(Ordering::Relaxed) != 0),
            Some(Some(p)) if p.pages[(pc >> 11) as usize] & (1 << ((pc >> 6) & 31)) != 0 => {
                (&p.mapping, false)
            }
            _ => (first, false),
        }
    }

    // Keep promotion's stack frame and saved registers out of every
    // native call, especially the MC68000's 64-clock slices.
    #[cold]
    #[inline(never)]
    pub(super) fn sample(&self, bounds: Bounds, start: (u32, u32), frame: &[u32; 23]) {
        // Avoid an RTOS mutex on every short native call. Vary the
        // sampled slot in each group of eight so polling periods that
        // divide eight do not hide the rest of the execution.
        let n = self.calls.fetch_add(1, Ordering::Relaxed);
        if n & 7 != (n >> 3).wrapping_mul(0x9e3779b9) >> 29 || !searching() {
            return;
        }
        let seed = {
            let Ok(mut state) = self.warm.try_lock() else {
                return;
            };
            let Some(seed) = state.as_mut() else { return };
            if !seed.observe(start, frame) {
                return;
            }
            state
                .take()
                .expect("the seed should be there: it was read under this lock")
        };
        // One owner compiles outside the lock. Other callers can continue
        // through Tier 1 even while the platform is publishing the copy.
        #[cfg(feature = "board-bench")]
        let start = std::time::Instant::now();
        let promoted = seed.promote(bounds);
        #[cfg(feature = "board-bench")]
        println!(
            "P4PROMOTE {} {} {}",
            bounds.cpu,
            start.elapsed().as_micros(),
            promoted.is_some()
        );
        let _ = self.selected.set(promoted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_rv32::{Header, Reg, Word};
    fn seed() -> Seed {
        let layout = Layout {
            header: Header::Jump,
            stride: 2,
            pc: Some(Reg::RA),
            scratch: Reg::new(8),
            dispatch: 0,
            exit: 1,
        };
        let mut code = Code::with_capacity(64, 2).expect("room");
        code.extend([Word::NOP; 2]);
        Seed::new(&code, layout).expect("a profile")
    }
    #[test]
    fn search_scopes_are_nested_and_thread_local() {
        assert!(!searching());
        with_search(|| {
            with_search(|| assert!(searching()));
            assert!(searching());
            assert!(!std::thread::spawn(searching).join().unwrap());
        });
        assert!(!searching());
        let _ = std::panic::catch_unwind(|| with_search(|| panic!("cancelled")));
        assert!(!searching());
    }

    #[test]
    fn a_search_on_another_thread_cannot_heat_this_threads_boot() {
        let tier = Tier::new(Some(Plan::Warm(seed())));
        let bounds = Bounds {
            text: 128,
            bank: 0,
            rom_bytes: 0,
            window_bytes: 0,
            cpu: "test",
        };
        let mut frame = [0; 23];
        frame[17] = 1; // Return before the deadline so only the entry PC is sampled.
        let sample = || {
            for _ in 0..64 {
                tier.sample(bounds, (64, 11), &frame);
            }
        };
        with_search(|| std::thread::scope(|s| s.spawn(sample).join().unwrap()));
        assert_eq!(tier.warm.lock().unwrap().as_ref().unwrap().calls, 0);
        with_search(sample);
        let state = tier.warm.lock().unwrap();
        let seed = state.as_ref().unwrap();
        assert_eq!((seed.calls, seed.clocks), (8, 80));
        assert_eq!(seed.heat, [0, 80]);
    }

    #[test]
    fn only_executed_calls_heat_the_image() {
        let mut p = seed();
        let mut f = [0; 23];
        f[17] = 21;
        p.observe((10, 21), &f);
        assert_eq!(p.heat, [0, 0]);
        f[16] = 72;
        f[17] = u32::MAX;
        p.observe((10, 21), &f);
        assert_eq!(p.heat, [22, 128]);
        assert_eq!(p.clocks, 22);
    }

    #[test]
    fn only_selected_ranges_switch_tables() {
        #[derive(Debug)]
        struct Stub;
        impl Native for Stub {
            fn enter(&self, _: super::super::Call<'_>) {
                unreachable!()
            }
        }
        let first: Mapping = Arc::new(Stub);
        let mapping: Mapping = Arc::new(Stub);
        let tier = Tier::new(Some(Plan::Warm(seed())));
        let mut pages = [0; 32];
        pages[0] = 1 << 31;
        pages[31] = 1 << 31;
        let (entry, warm) = with_search(|| tier.select(2046, &first));
        assert!(warm && Arc::ptr_eq(entry, &first));
        tier.selected
            .set(Some(Promotion {
                mapping: mapping.clone(),
                pages,
            }))
            .unwrap();
        for pc in [0, 1982, 1984, 2046, 2048, 65470, 65472, 65534] {
            let (entry, warm) = tier.select(pc, &first);
            assert!(!warm);
            assert_eq!(
                Arc::ptr_eq(entry, &mapping),
                matches!(pc, 1984 | 2046 | 65472 | 65534)
            );
        }
    }

    #[test]
    fn shared_snapshots_finish_unproductive_warmup_once() {
        let tier = Tier::new(Some(Plan::Warm(seed())));
        let bounds = Bounds {
            text: 128,
            bank: 0,
            rom_bytes: 0,
            window_bytes: 0,
            cpu: "test",
        };
        std::thread::scope(|s| {
            for _ in 0..2 {
                s.spawn(|| {
                    with_search(|| {
                        while tier.selected.get().is_none() {
                            tier.sample(bounds, (0, 0), &[0; 23]);
                        }
                    });
                });
            }
        });
        assert!(matches!(tier.selected.get(), Some(None)));
        assert!(tier.warm.lock().unwrap().is_none());
    }
}
