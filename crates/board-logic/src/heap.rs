//! The sizes that a board's allocator asks of ESP-IDF's heap for an engine's large tables, so that
//! a block given back leaves a hole that the same block fits again.

use std::alloc::Layout;

/// The alignment ESP-IDF's heap gives every block (its TLSF's, on a 32-bit chip); std's own
/// allocator assumes the same of `malloc` on this target.
pub const HEAP_ALIGN: usize = 4;

/// From this size, a block aligned beyond [`HEAP_ALIGN`] is a plain block with room for its
/// alignment ([`plain_size`]): an engine's large tables.
const ROOMY_FROM: usize = 1024 * 1024;

/// TLSF's second-level classes: each power of two is cut into 2⁵ classes of sizes, in a heap of
/// more than 256 KB (ESP-IDF's `tlsf_create`), as the PSRAM's.
const TLSF_SL_LOG2: u32 = 5;

/// The room for the plain block's address, kept just before the aligned block.
const ADDRESS: usize = size_of::<usize>();

/// Whether a block of `layout` is asked for as a plain block with room for its alignment.
#[inline]
pub fn is_roomy(layout: Layout) -> bool {
    layout.align() > HEAP_ALIGN && layout.size() >= ROOMY_FROM
}

/// `size` rounded up to the start of one of TLSF's classes: a plain block of that size fits any
/// free block of its class or above, a free block of that size included. `None` past the address
/// space.
#[inline]
fn class_start(size: usize) -> Option<usize> {
    let log2 = size.checked_ilog2()?;
    size.checked_next_multiple_of(1 << log2.saturating_sub(TLSF_SL_LOG2))
}

/// The plain block to ask the heap for, for a large block of `layout` aligned beyond
/// [`HEAP_ALIGN`] ([`is_roomy`]): with room for the alignment and for the plain block's address.
/// `None` when no heap could hold it.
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
#[inline]
pub fn plain_size(layout: Layout) -> Option<usize> {
    let room = layout.align().checked_add(ADDRESS)?;
    class_start(layout.size().checked_add(room)?)
}

/// Where the aligned block starts in the plain block at `address`, of [`plain_size`]: aligned to
/// `align` (a power of two), after the room for the plain block's address, and at most `align` and
/// that room further.
#[inline]
pub fn aligned_offset(address: usize, align: usize) -> usize {
    (address + ADDRESS).next_multiple_of(align) - address
}

#[cfg(test)]
mod tests {
    use super::*;

    const KIB: usize = 1024;
    const MIB: usize = 1024 * KIB;

    fn layout(size: usize, align: usize) -> Layout {
        Layout::from_size_align(size, align).expect("a layout")
    }

    /// The first class TLSF searches for a block of `size` (`mapping_search`): the class after the
    /// one `size` is in, unless it starts it.
    fn searched_from(size: usize) -> (u32, usize) {
        let width = |size: usize| 1usize << (size.ilog2() - TLSF_SL_LOG2);
        stored_in(size + width(size) - 1)
    }

    /// The class TLSF keeps a free block of `size` in (`mapping_insert`).
    fn stored_in(size: usize) -> (u32, usize) {
        let log2 = size.ilog2();
        (log2, (size >> (log2 - TLSF_SL_LOG2)) - 32)
    }

    #[test]
    fn a_plain_block_fits_the_hole_it_leaves() {
        for size in [MIB, MIB + 1, 3 * MIB - 5, 8 * MIB, 8 * MIB + 64, 14_300_001] {
            for align in [8, 16, 64, 4096] {
                let plain = plain_size(layout(size, align)).expect("a size");
                assert!(searched_from(plain) <= stored_in(plain), "{size}, {align}");
            }
        }
        // What the rounding is for: the block's own size does not.
        let bare = 8 * MIB + 64;
        assert!(searched_from(bare) > stored_in(bare));
    }

    #[test]
    fn the_room_is_one_class_at_most() {
        assert_eq!(plain_size(layout(8 * MIB, 64)), Some(8 * MIB + 256 * KIB));
        // One class short of the next power of two.
        assert_eq!(plain_size(layout(2 * MIB - 100, 64)), Some(2 * MIB));
    }

    #[test]
    fn the_aligned_block_and_its_address_are_in_the_plain_block() {
        for align in [8, 64, 4096] {
            let wanted = layout(MIB + 7, align);
            let plain = plain_size(wanted).expect("a size");
            for address in (0x4870_0000..0x4870_0000 + 2 * align).step_by(HEAP_ALIGN) {
                let offset = aligned_offset(address, align);
                assert_eq!((address + offset) % align, 0);
                assert!(offset >= ADDRESS, "the plain block's address before it");
                assert!(offset + wanted.size() <= plain, "{align}, {address:x}");
            }
        }
    }

    #[test]
    fn only_large_blocks_aligned_beyond_the_heaps_take_room() {
        assert!(is_roomy(layout(MIB, 8)));
        assert!(!is_roomy(layout(MIB, HEAP_ALIGN)));
        assert!(!is_roomy(layout(MIB - 1, 64)));
    }

    #[test]
    fn a_size_past_the_address_space_is_no_size() {
        let most = isize::MAX as usize & !(4096 - 1);
        assert!(plain_size(layout(most, 4096)).is_none_or(|plain| plain > most));
        assert_eq!(class_start(usize::MAX), None);
        assert_eq!(class_start(0), None);
        assert_eq!(class_start(1), Some(1));
    }
}
