//! The P4's scratchpad (SPM) has a common instruction/data address space.
//! ESP-IDF places code and data there with RWX permissions even with PMP
//! enabled (esp_hw_support/port/esp32p4/cpu_region_protect.c). Reserve a
//! fixed arena via the linker so it cannot overlap the heap or IDF code.

use femtochess_retro::jit68k::{Program, Ram};
use std::sync::{Arc, Mutex};

const WORDS: usize = 512;
static PROGRAMS: Mutex<Vec<(Arc<Program>, usize)>> = Mutex::new(Vec::new());

// SAFETY: the IDF linker script collects .spm.data.* in spm_idram_seg.
#[unsafe(link_section = ".spm.data.jit")]
static mut ARENA: [u32; WORDS] = [0; WORDS];

pub fn execute(code: &Arc<Program>, d: &mut [u32; 8], ram: &mut Ram, n: u32) -> Option<u32> {
    let mut programs = PROGRAMS.lock().ok()?;
    let ptr = (&raw mut ARENA).cast::<u32>();
    // Never rewrite an entry point. Identical functions (including after a
    // takeback) share a slot. Fall back to the interpreter when out of room.
    let index = if let Some((_, start)) = programs
        .iter()
        .find(|(old, _)| Arc::ptr_eq(old, code) || old.words() == code.words())
    {
        *start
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
        log::info!(
            "68k JIT: {} bytes at SPM offset {}",
            words.len() * 4,
            start * 4
        );
        programs.push((code.clone(), start));
        start
    };
    // SAFETY: only the closed RV32 emitter can construct Program. Its loads
    // and stores are confined to these two arrays. Synchronize instruction
    // fetch on the calling core, even on a hit (another core may have filled it).
    unsafe {
        std::arch::asm!("fence.i", options(nostack));
        let run: unsafe extern "C" fn(*mut u32, *mut u8, u32) -> u32 =
            std::mem::transmute(ptr.add(index));
        Some(run(d.as_mut_ptr(), ram.as_mut_ptr(), n))
    }
}
