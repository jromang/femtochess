//! Rust's heap: in PSRAM first, in internal RAM only when the PSRAM has no room.
//!
//! ESP-IDF's `malloc`, which std's allocator calls, puts every allocation under
//! `CONFIG_SPIRAM_MALLOC_ALWAYSINTERNAL` (1 KB, `sdkconfig.defaults`) in internal RAM first. Rust
//! makes many of those: Slint's tree of the screens (294 KB of the 444 KB it takes besides its
//! frame), the application's state, Maia's biases, norms and scales as it reads its weights (up to
//! 201 KB at once for the f32 file, 308 KB for the int8 file, on the PC). The internal RAM is the board's scarcest memory (some
//! 470 KB free at the boot, for every task's stack but Gaia's and the voice's, the drivers' DMA
//! buffers, ESP-Hosted's, lwIP's and NimBLE's own allocations, the SPI driver's bounce buffers
//! while the SD card is read): with Rust's small allocations in it, the engine's thread found no
//! 64 KB stack under esp-emu (#190, "pthread: Failed to create task!"), and reading Maia took the
//! last blocks, so that the SD card's SPI driver faulted for want of a DMA buffer.
//!
//! Nothing of Rust's needs internal RAM: no Rust data is touched from an interrupt that runs with
//! the caches off (the drivers' callbacks are C, with their own data), the buffers Rust hands to
//! the drivers are copied into their DMA buffers (I2S, USB, Bluetooth LE, the network) or bounced
//! by them (the SPI driver, as it already did for the reads into Maia's large buffers), and the
//! threads' stacks are not Rust's allocations (ESP-IDF's pthread layer allocates them where
//! `tasks.rs` says). C keeps ESP-IDF's rule: its small allocations in internal RAM.

use std::alloc::{GlobalAlloc, Layout};
use std::ffi::{c_char, c_void};

use esp_idf_svc::sys::{
    MALLOC_CAP_8BIT, MALLOC_CAP_INTERNAL, MALLOC_CAP_SPIRAM, esp_rom_printf,
    heap_caps_aligned_alloc, heap_caps_free, heap_caps_get_free_size,
    heap_caps_get_largest_free_block, heap_caps_malloc, heap_caps_realloc,
    heap_caps_register_failed_alloc_callback,
};

/// The smallest failed allocation [`log_failures`] tells of: an engine's tables, a network, a
/// stack; not the small ones a driver tries and copes without.
const TOLD_FROM: usize = 64 * 1024;

/// Has ESP-IDF's heap tell, on the console, of every failed allocation of [`TOLD_FROM`] or more:
/// its size, where it was asked for, and the PSRAM's free bytes and largest block then (an
/// engine's memory missing on the board, before Rust's abort on it).
pub(crate) fn log_failures() {
    // SAFETY: registers a function of the right signature, which ESP-IDF calls after an
    // allocation failed, outside its heap's lock.
    unsafe { heap_caps_register_failed_alloc_callback(Some(failed)) };
}

/// ESP-IDF's hook on a failed allocation.
unsafe extern "C" fn failed(size: usize, caps: u32, function: *const c_char) {
    if size < TOLD_FROM || caps & MALLOC_CAP_SPIRAM == 0 {
        return;
    }
    // SAFETY: reads of the heap's statistics, which take its lock (not held here), and the ROM's
    // printf, which allocates nothing, with a format whose conversions match the arguments
    // (`function` is ESP-IDF's static name of the allocating function, or null).
    unsafe {
        let free = heap_caps_get_free_size(MALLOC_CAP_SPIRAM);
        let largest = heap_caps_get_largest_free_block(MALLOC_CAP_SPIRAM);
        esp_rom_printf(
            c"heap: %u bytes not allocated in PSRAM (%s): %u free, the largest block %u\n".as_ptr(),
            size as u32,
            if function.is_null() {
                c"?".as_ptr()
            } else {
                function
            },
            free as u32,
            largest as u32,
        );
    }
}

/// The PSRAM, then the internal RAM.
const PLACES: [u32; 2] = [
    MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT,
    MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT,
];

/// The alignment ESP-IDF's heap gives every block (its TLSF's, on a 32-bit chip); std's own
/// allocator assumes the same of `malloc` on this target.
const HEAP_ALIGN: usize = 4;

/// From this size, a block aligned beyond [`HEAP_ALIGN`] is a plain block with room for its
/// alignment ([`roomy`]): an engine's large tables.
const ROOMY_FROM: usize = 1024 * 1024;

/// TLSF's second-level classes: each power of two is cut into 2⁵ classes of sizes, in a heap of
/// more than 256 KB (ESP-IDF's `tlsf_create`), as the PSRAM's.
const TLSF_SL_LOG2: u32 = 5;

/// `size` rounded up to the start of one of TLSF's classes: a plain block of that size fits any
/// free block of its class or above, a free block of that size included.
fn tlsf_class_start(size: usize) -> usize {
    let width = 1 << (usize::BITS - 1 - size.leading_zeros()).saturating_sub(TLSF_SL_LOG2);
    size.next_multiple_of(width)
}

/// A large block of `layout`, aligned beyond [`HEAP_ALIGN`], in `caps`: a plain block of the heap
/// with room for the alignment and the plain block's address, which [`roomy_free`] gives back.
/// Null if the heap has no room.
///
/// TLSF finds a block of a given size in the classes from that size's up, the size rounded up to
/// the next class's start (good fit, in constant time); an aligned block, of its size and its
/// alignment besides. So `heap_caps_aligned_alloc` never gives an aligned block of 8 MiB from a
/// free block of less than 8.25 MiB (8 MiB's class is 256 KiB wide), and an aligned block freed
/// leaves a hole of its own size, which the same block asked for again does not fit: Gaia the
/// opponent, built after the analysing Gaia beside Maia (the same tables), found 21.8 MB free, its
/// largest block the old table's hole, and the firmware aborted. Asked for at a class's start,
/// the plain block fits the hole it leaves when it is freed, wherever that hole begins: an engine
/// built again finds its blocks' holes. Some 3 % of the block for the room (256 KiB for Gaia's
/// table of 8 MiB, about 0.35 MiB for all of Gaia's tables).
///
/// # Safety
///
/// `layout`'s alignment is a power of two (a `Layout`'s), above [`HEAP_ALIGN`].
#[expect(
    clippy::cast_ptr_alignment,
    reason = "the block is aligned for a pointer, and the address lies just before it"
)]
unsafe fn roomy(layout: Layout, caps: u32) -> *mut u8 {
    // The block's address before the aligned block, which the alignment (8 bytes or more) leaves
    // room for at a pointer's alignment.
    const ADDRESS: usize = std::mem::size_of::<*mut c_void>();
    let Some(size) = layout
        .size()
        .checked_add(layout.align() + ADDRESS)
        .map(tlsf_class_start)
    else {
        return std::ptr::null_mut();
    };
    // SAFETY: a size; the heap answers null when it has no room.
    let plain = unsafe { heap_caps_malloc(size, caps) };
    if plain.is_null() {
        return std::ptr::null_mut();
    }
    let offset = (plain.addr() + ADDRESS).next_multiple_of(layout.align()) - plain.addr();
    // SAFETY: `offset` is at most the alignment and the address's room, and the layout's size
    // follows it within the plain block, which holds that much more; the address is written in
    // the plain block too, just before, at a pointer's alignment (the block's alignment being 8
    // bytes or more, and a pointer 4).
    unsafe {
        let block = plain.cast::<u8>().add(offset);
        block.cast::<*mut c_void>().sub(1).write(plain);
        block
    }
}

/// Gives a block of [`roomy`] back to the heap.
///
/// # Safety
///
/// `block` comes from [`roomy`].
#[expect(
    clippy::cast_ptr_alignment,
    reason = "the block is aligned for a pointer, and the address lies just before it"
)]
unsafe fn roomy_free(block: *mut u8) {
    // SAFETY: the plain block's address, written by `roomy` just before the block.
    unsafe { heap_caps_free(block.cast::<*mut c_void>().sub(1).read()) }
}

/// Whether a block of `layout` is one of [`roomy`]'s.
fn is_roomy(layout: Layout) -> bool {
    layout.align() > HEAP_ALIGN && layout.size() >= ROOMY_FROM
}

/// Rust's allocator: ESP-IDF's heap, the PSRAM first.
pub(crate) struct PsramFirst;

// SAFETY: every block comes from ESP-IDF's heap, which is thread-safe, with at least the layout's
// alignment (its own 4 bytes, or `heap_caps_aligned_alloc` for more, or [`roomy`] for a large
// block), and goes back to it through `heap_caps_free`, which frees the first two kinds, or
// [`roomy_free`] (the layout tells which).
unsafe impl GlobalAlloc for PsramFirst {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        for caps in PLACES {
            // SAFETY: a size and, when used, a power-of-two alignment (a `Layout`'s); the heap
            // answers null when it has no room.
            let block = unsafe {
                if layout.align() <= HEAP_ALIGN {
                    heap_caps_malloc(layout.size(), caps).cast()
                } else if is_roomy(layout) {
                    roomy(layout, caps)
                } else {
                    heap_caps_aligned_alloc(layout.align(), layout.size(), caps).cast()
                }
            };
            if !block.is_null() {
                return block;
            }
        }
        std::ptr::null_mut()
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: a block of ESP-IDF's heap, from `alloc` or `realloc` with this layout: one of
        // `roomy`'s for such a layout.
        unsafe {
            if is_roomy(layout) {
                roomy_free(ptr);
            } else {
                heap_caps_free(ptr.cast::<c_void>());
            }
        }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if layout.align() > HEAP_ALIGN {
            // `heap_caps_realloc` would not keep the alignment: a new block, the bytes copied.
            // SAFETY: as `GlobalAlloc::realloc`'s own contract, which this default fulfils.
            return unsafe { alloc_copy_free(self, ptr, layout, new_size) };
        }
        for caps in PLACES {
            // SAFETY: a block of ESP-IDF's heap; on failure the heap leaves it as it was, and
            // the next place is tried (a block in internal RAM moves to the PSRAM when it can).
            let block = unsafe { heap_caps_realloc(ptr.cast::<c_void>(), new_size, caps) };
            if !block.is_null() {
                return block.cast();
            }
        }
        std::ptr::null_mut()
    }
}

/// `GlobalAlloc::realloc`'s default: a new block, the old one's bytes copied, the old one freed.
///
/// # Safety
///
/// As `GlobalAlloc::realloc`.
unsafe fn alloc_copy_free(
    heap: &PsramFirst,
    ptr: *mut u8,
    layout: Layout,
    new_size: usize,
) -> *mut u8 {
    // SAFETY: the caller's layout with the new size, which `GlobalAlloc::realloc` requires to be
    // valid.
    let new_layout = unsafe { Layout::from_size_align_unchecked(new_size, layout.align()) };
    // SAFETY: a valid, non-zero layout (as above).
    let block = unsafe { heap.alloc(new_layout) };
    if !block.is_null() {
        // SAFETY: both blocks hold at least the smaller size, and are distinct.
        unsafe {
            std::ptr::copy_nonoverlapping(ptr, block, layout.size().min(new_size));
            heap.dealloc(ptr, layout);
        }
    }
    block
}
