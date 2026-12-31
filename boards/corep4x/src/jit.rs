//! Platform code publication for all vintage JITs. The 68k's traces share
//! SRAM with the frequently dispatched sections of live linked images.
mod pool;

use femtochess_retro::jit68k::{Program, Ram};
use std::sync::{Arc, Mutex, MutexGuard};

/// A program in the SRAM's arena.
struct Published {
    code: Arc<Program>,
    /// Held by each core that runs it, too: machines share the slot of equal programs.
    lease: Arc<pool::Lease>,
}

static PROGRAMS: Mutex<Vec<Published>> = Mutex::new(Vec::new());

// An interpreter can retry the same trace on every turn of a tight loop.
macro_rules! warn_once {
    ($($arg:tt)*) => {{
        use std::sync::atomic::{AtomicBool, Ordering};
        static REPORTED: AtomicBool = AtomicBool::new(false);
        if !REPORTED.swap(true, Ordering::Relaxed) {
            log::warn!($($arg)*);
        }
    }};
}

fn published() -> Option<MutexGuard<'static, Vec<Published>>> {
    match PROGRAMS.lock() {
        Ok(programs) => Some(programs),
        Err(error) => {
            warn_once!("JIT program cache unavailable: {error}");
            None
        }
    }
}

/// Whole cache lines of the SRAM's arena; when it is full, those of the programs that no machine
/// holds and no core runs are given back first.
fn sram(programs: &mut Vec<Published>, bytes: usize) -> Option<pool::Lease> {
    pool::sram(bytes).or_else(|| {
        programs.retain_mut(|p| {
            Arc::get_mut(&mut p.code).is_none() || Arc::get_mut(&mut p.lease).is_none()
        });
        pool::sram(bytes)
    })
}

const WORDS: usize = pool::SRAM / size_of::<u32>();
unsafe extern "C" {
    #[link_name = "femto_traces"]
    static mut ARENA: [u32; WORDS];
    static mut femto_regions: [u8; pool::BYTES];
    fn femto_publish_code_both_cores(address: *mut u32, source: *const u32, length: usize) -> bool;
}

pub(crate) fn execute_68k(
    code: &Arc<Program>,
    d: &mut [u32; 8],
    ram: &mut Ram,
    n: u32,
) -> Option<u32> {
    let mut programs = published()?;
    let ptr = (&raw mut ARENA).cast::<u32>();
    // Never rewrite an entry point in use. Identical functions (including after a
    // takeback) share a slot. Fall back to the interpreter when out of room.
    let (lease, fresh) = if let Some(old) = programs
        .iter()
        .find(|old| Arc::ptr_eq(&old.code, code) || old.code.words() == code.words())
    {
        (Arc::clone(&old.lease), false)
    } else {
        let words = code.words();
        let Some(slot) = sram(&mut programs, size_of_val(words)) else {
            warn_once!("68k: no SRAM for trace, using interpreter");
            return None;
        };
        let lease = Arc::new(slot);
        let start = lease.offset() / size_of::<u32>();
        if let Err(error) = programs.try_reserve(1) {
            warn_once!("68k: no memory for program cache: {error}");
            return None;
        }
        // SAFETY: the lock serializes publication into fresh cache lines.
        if !unsafe {
            femto_publish_code_both_cores(ptr.add(start), words.as_ptr(), size_of_val(words))
        } {
            log::error!("68k JIT SRAM publication failed");
            return None;
        }
        programs.push(Published {
            code: Arc::clone(code),
            lease: Arc::clone(&lease),
        });
        (lease, true)
    };
    let index = lease.offset() / size_of::<u32>();
    // The slot stays while `lease` does. Other cores may publish while we run.
    drop(programs);
    // SAFETY: only the closed RV32 emitter can construct Program. Its loads
    // and stores are confined to these two arrays. Publication synchronized
    // instruction fetch on both cores before inserting the slot, which nothing
    // rewrites while this call holds its lease.
    let result = unsafe {
        let run: unsafe extern "C" fn(*mut u32, *mut u8, u32) -> u32 =
            std::mem::transmute(ptr.add(index));
        run(d.as_mut_ptr(), ram.as_mut_ptr(), n)
    };
    if fresh {
        log::info!(
            "68k JIT: {} bytes at SRAM offset {}",
            size_of_val(code.words()),
            index * size_of::<u32>()
        );
    }
    Some(result)
}

/// Each mapping owns both sections until its last snapshot is gone.
pub(crate) mod region {
    use super::{
        ARENA, femto_publish_code_both_cores, femto_regions,
        pool::{self, Lease},
    };
    use femtochess_retro::rv32::{Call, Entry, I386, Image, Native};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[derive(Debug)]
    struct Mapping {
        main: Lease,
        hot: Option<Lease>,
    }

    impl Mapping {
        fn address(&self) -> *mut u32 {
            (&raw mut femto_regions)
                .cast::<u8>()
                .wrapping_add(self.main.offset())
                .cast()
        }
    }

    fn hot_lines(bytes: usize) -> Option<Lease> {
        super::sram(&mut *super::published()?, bytes)
    }

    pub(crate) fn publish(image: &mut Image) -> Option<Arc<dyn Native>> {
        let mut hot = None;
        let mut sram = None;
        if let Some(words) = image.hot_words()
            && let Some(lease) = hot_lines(size_of_val(words))
        {
            let ptr = (&raw mut ARENA)
                .cast::<u8>()
                .wrapping_add(lease.offset())
                .cast();
            // SAFETY: this lease owns every destination line and is held
            // until the last reference to the published mapping is gone.
            if unsafe { femto_publish_code_both_cores(ptr, words.as_ptr(), size_of_val(words)) } {
                sram = Some(ptr.addr() as u32);
                hot = Some(lease);
            }
        }
        let bytes = image.publication_bytes(hot.is_some());
        let Some(main) = pool::psram(bytes) else {
            warn_once!(
                "{}: no PSRAM for {bytes} bytes of generated code",
                image.cpu()
            );
            return None;
        };
        let mapping = Mapping { main, hot };
        image.bind(mapping.address().addr() as u32, sram)?;
        let words = image.words();
        // SAFETY: the lease owns whole cache lines through the last call.
        if !unsafe { femto_publish_code_both_cores(mapping.address(), words.as_ptr(), bytes) } {
            log::error!("{} JIT: publication failed", image.cpu());
            return None;
        }
        if let Some(stats) = image.optimization() {
            let placement = if mapping.hot.is_some() {
                "SRAM"
            } else {
                "PSRAM"
            };
            let size = image.hot_words().map_or(0, size_of_val);
            log::info!(
                "{} tier 2 {size} bytes in {placement} {stats:?}",
                image.cpu()
            );
        } else {
            // A DOS boot can publish hundreds of pages. Keep the first
            // confirmation for diagnostics without serialising every link.
            static REPORTED_PAGE: AtomicBool = AtomicBool::new(false);
            let level = if image.cpu() == I386 && REPORTED_PAGE.swap(true, Ordering::Relaxed) {
                log::Level::Debug
            } else {
                log::Level::Info
            };
            log::log!(level, "{} JIT: linked {bytes} bytes in PSRAM", image.cpu());
        }
        Some(Arc::new(mapping))
    }

    impl Native for Mapping {
        fn enter(&self, call: Call<'_>) {
            // SAFETY: Linked checked these arguments against this immutable
            // image. Both cores finished instruction synchronization before
            // publication, and the leases cover the entire call.
            call.dispatch(|frame, ram, rom, window| unsafe {
                let run: Entry = std::mem::transmute(self.address());
                run(frame, ram, rom, window);
            });
        }
    }
}
