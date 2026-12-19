//! The linker reserves the arena outside the heap. The P4's scratchpad
//! (SPM) permits execution with PMP enabled. The larger, cached internal
//! SRAM variant requires a separate development build (checked in build.rs).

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
#[repr(C, align(64))]
struct Arena([u32; WORDS]);

#[cfg(feature = "m68k-jit-sram")]
// SAFETY: IDF maps .noinit.* into internal SRAM. Only published words
// are executed, and the publication list starts empty on every boot.
#[unsafe(link_section = ".noinit.jit")]
static mut ARENA: std::mem::MaybeUninit<Arena> = std::mem::MaybeUninit::uninit();

#[cfg(feature = "m68k-jit-sram")]
unsafe extern "C" {
    fn esp_cache_msync(addr: *mut u32, size: usize, flags: i32) -> i32;
}

#[cfg(feature = "m68k-jit-sram")]
fn write_back(start: usize, end: usize) -> bool {
    // esp_cache.h defaults to data writeback. Round outwards inside our
    // aligned arena so a new entry can share a line with an immutable one.
    const LINE: usize = 64 / size_of::<u32>();
    let first = start / LINE * LINE;
    let bytes = (end.next_multiple_of(LINE) - first) * size_of::<u32>();
    // SAFETY: the caller holds PROGRAMS and checked end <= WORDS.
    unsafe { esp_cache_msync((&raw mut ARENA).cast::<u32>().add(first), bytes, 0) == 0 }
}

pub fn execute(code: &Arc<Program>, d: &mut [u32; 8], ram: &mut Ram, n: u32) -> Option<u32> {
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
        if start + words.len() > WORDS {
            return None;
        }
        // SAFETY: the lock serializes publication, the destination is fresh
        // and the entire copy is within the reserved area.
        unsafe {
            ptr.add(start)
                .copy_from_nonoverlapping(words.as_ptr(), words.len())
        };
        #[cfg(feature = "m68k-jit-sram")]
        if !write_back(start, start + words.len()) {
            log::error!("68k JIT SRAM writeback failed");
            return None;
        }
        programs.push((code.clone(), start));
        (start, true)
    };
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
    use esp_idf_svc::sys::{
        MALLOC_CAP_8BIT, MALLOC_CAP_SPIRAM, heap_caps_aligned_alloc, heap_caps_free,
    };
    use femtochess_retro::rv32::{Image, Native};
    use std::{ptr::NonNull, sync::Arc};

    #[derive(Debug)]
    struct Mapping(NonNull<u32>, femtochess_retro::rv32::Bounds);

    // SAFETY: the aligned allocation is never mutated after publication.
    // The last Arc releases it only after every native call returns.
    unsafe impl Send for Mapping {}
    unsafe impl Sync for Mapping {}

    impl Drop for Mapping {
        fn drop(&mut self) {
            unsafe { heap_caps_free(self.0.as_ptr().cast()) }
        }
    }

    pub fn publish(image: &Image) -> Option<Arc<dyn Native>> {
        let words = image.words();
        let size = size_of_val(words).next_multiple_of(64);
        // SAFETY: allocate complete cache lines for one closed compiler
        // image and synchronize them before giving any core an entry point.
        let mapping = unsafe {
            let allocation = heap_caps_aligned_alloc(64, size, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
            let mapping = Mapping(NonNull::new(allocation.cast())?, image.bounds());
            let p = mapping.0.as_ptr();
            p.copy_from_nonoverlapping(words.as_ptr(), words.len());
            if super::esp_cache_msync(p, size, 1) != 0 {
                return None;
            }
            mapping
        };
        log::info!(
            "{} JIT: linked {} bytes in PSRAM",
            image.cpu(),
            size_of_val(words)
        );
        Some(Arc::new(mapping))
    }

    impl Native for Mapping {
        fn enter(
            &self,
            frame: &mut [u32; 23],
            ram: &mut [u8],
            rom: &[u8],
            window: Option<&mut [u8]>,
        ) {
            self.1.check(frame[16], ram, rom, window.as_deref());
            // SAFETY: the checked PC selects a compiler label. All guest
            // stores are confined to the borrowed bank's data areas.
            unsafe {
                std::arch::asm!("fence.i", options(nostack));
                let run: unsafe extern "C" fn(*mut u32, *mut u8, *const u8, *mut u8) =
                    std::mem::transmute(self.0.as_ptr());
                run(
                    frame.as_mut_ptr(),
                    ram.as_mut_ptr(),
                    rom.as_ptr(),
                    window.map_or(std::ptr::null_mut(), |w| w.as_mut_ptr()),
                );
            }
        }
    }
}
