//! Platform code publication for all vintage JITs. Small 68k traces live
//! in SPM or internal SRAM. Linked images use reserved PSRAM pages.
#[cfg(feature = "m68k-jit-sram")]
mod pool;

use femtochess_retro::jit68k::{Program, Ram};
use std::sync::{Arc, Mutex};

static PROGRAMS: Mutex<Vec<(Arc<Program>, usize)>> = Mutex::new(Vec::new());

#[cfg(not(feature = "m68k-jit-sram"))]
const WORDS: usize = 512;
#[cfg(not(feature = "m68k-jit-sram"))]
// SAFETY: the IDF linker script collects .spm.data.* in spm_idram_seg.
#[unsafe(link_section = ".spm.data.jit")]
static mut ARENA: [u32; WORDS] = [0; WORDS];

#[cfg(feature = "m68k-jit-sram")]
const WORDS: usize = 32 * 1024 / size_of::<u32>();
#[cfg(feature = "m68k-jit-sram")]
unsafe extern "C" {
    #[link_name = "femto_traces"]
    static mut ARENA: [u32; WORDS];
    static mut femto_regions: [u8; pool::BYTES];
    fn femto_publish_code(address: *mut u32, source: *const u32, length: usize) -> bool;
}

pub fn execute_68k(code: &Arc<Program>, d: &mut [u32; 8], ram: &mut Ram, n: u32) -> Option<u32> {
    let mut programs = PROGRAMS.lock().ok()?;
    let ptr = (&raw mut ARENA).cast::<u32>();
    // Never rewrite an entry point. Identical functions (including after a
    // takeback) share a slot. Fall back to the interpreter when out of room.
    let (index, fresh) = if let Some((_, start)) = programs
        .iter()
        .find(|(old, _)| Arc::ptr_eq(old, code) || old.words() == code.words())
    {
        (*start, false)
    } else {
        let start = programs
            .last()
            .map_or(0, |(old, off)| off + old.words().len());
        let words = code.words();
        #[cfg(feature = "m68k-jit-sram")]
        let start = start.next_multiple_of(64 / size_of::<u32>());
        if words.is_empty() || start.checked_add(words.len())? > WORDS {
            return None;
        }
        programs.try_reserve(1).ok()?;
        // SAFETY: the lock serializes publication into fresh cache lines.
        #[cfg(not(feature = "m68k-jit-sram"))]
        unsafe {
            ptr.add(start)
                .copy_from_nonoverlapping(words.as_ptr(), words.len())
        };
        #[cfg(feature = "m68k-jit-sram")]
        if !unsafe { femto_publish_code(ptr.add(start), words.as_ptr(), size_of_val(words)) } {
            log::error!("68k JIT SRAM publication failed");
            return None;
        }
        programs.push((code.clone(), start));
        (start, true)
    };
    // Published slots are permanent. Other cores may publish while we run.
    drop(programs);
    // SAFETY: only the closed RV32 emitter can construct Program. Its loads
    // and stores are confined to these two arrays. Synchronize instruction
    // fetch on the calling core, even on a hit (another core may have filled it).
    let result = unsafe {
        std::arch::asm!("fence.i", options(nostack));
        let run: unsafe extern "C" fn(*mut u32, *mut u8, u32) -> u32 =
            std::mem::transmute(ptr.add(index));
        run(d.as_mut_ptr(), ram.as_mut_ptr(), n)
    };
    if fresh {
        let region = if cfg!(feature = "m68k-jit-sram") {
            "SRAM"
        } else {
            "SPM"
        };
        log::info!(
            "68k JIT: {} bytes at {region} offset {}",
            size_of_val(code.words()),
            index * size_of::<u32>()
        );
    }
    Some(result)
}

/// Large linked regions live with the machine in external RAM. The internal
/// arena remains available for traces and is never evicted by a region.
#[cfg(feature = "m68k-jit-sram")]
pub mod region {
    use super::{femto_publish_code, femto_regions, pool::Lease};
    use femtochess_retro::rv32::{Call, Entry, Image, Native};
    use std::sync::Arc;

    #[derive(Debug)]
    struct Mapping(Lease);

    impl Mapping {
        fn address(&self) -> *mut u32 {
            (&raw mut femto_regions)
                .cast::<u8>()
                .wrapping_add(self.0.offset())
                .cast()
        }
    }

    pub fn publish(image: &Image) -> Option<Arc<dyn Native>> {
        let words = image.words();
        let bytes = size_of_val(words);
        let mapping = Mapping(Lease::acquire(bytes)?);
        // SAFETY: the lease owns whole cache lines through the last call.
        if !unsafe { femto_publish_code(mapping.address(), words.as_ptr(), bytes) } {
            log::error!("{} JIT: publication failed", image.cpu());
            return None;
        }
        log::info!("{} JIT: linked {bytes} bytes in PSRAM", image.cpu());
        Some(Arc::new(mapping))
    }

    impl Native for Mapping {
        fn enter(&self, call: Call<'_>) {
            // SAFETY: Linked checked these arguments against this immutable
            // image. Synchronize instruction fetch on the executing core.
            call.dispatch(|frame, ram, rom, window| unsafe {
                std::arch::asm!("fence.i", options(nostack));
                let run: Entry = std::mem::transmute(self.address());
                run(frame, ram, rom, window);
            });
        }
    }
}
