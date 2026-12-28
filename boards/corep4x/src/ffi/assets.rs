//! The memory of the fonts and tables that the release's image holds packed (`pack.py`): the bytes
//! of the glyphs and of integer tables only. Slint's references to them and the code that reads the
//! tables are the ordinary linker's.

use std::sync::atomic::{AtomicU8, Ordering};

/// The fonts and tables are in their place: what reads them first takes it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Unpacked(());

const PACKED: u8 = 0;
#[cfg(packed_assets)]
const TAKEN: u8 = 1;
const UNPACKED: u8 = 2;
/// A build that does not pack them has them in their place.
static STATE: AtomicU8 = AtomicU8::new(if cfg!(packed_assets) {
    PACKED
} else {
    UNPACKED
});

#[cfg(packed_assets)]
unsafe extern "C" {
    static __packed_start: u8;
    static __packed_end: u8;
    static mut __assets_start: u8;
    static __glyph_end: u8;
    static __assets_end: u8;
}

/// Has `unpack` write the fonts and tables, zeroed before, from their packed bytes: once, whoever
/// calls.
#[cfg(packed_assets)]
pub(crate) fn unpack_with<E>(
    unpack: impl FnOnce(&[u8], &mut [u8], usize) -> Result<(), E>,
) -> Result<(), E> {
    let first = STATE.compare_exchange(PACKED, TAKEN, Ordering::AcqRel, Ordering::Acquire);
    if first.is_err() {
        return Ok(());
    }
    // SAFETY: pack.py reserves two disjoint ranges via the IDF linker script. This call alone has
    // the destination (above). The data are the fonts' glyphs and the tables of Gaia's and
    // shakmaty's move generators and of the 68000's decoders: no driver reads them, and the screen,
    // the e-board's reader and the engines start once there is an `Unpacked` (`start.rs`).
    let (packed, data, glyph_bytes) = unsafe {
        let p = &raw const __packed_start;
        let d = &raw mut __assets_start;
        let len = (&raw const __assets_end).addr() - d.addr();
        d.write_bytes(0, len);
        (
            std::slice::from_raw_parts(p, (&raw const __packed_end).addr() - p.addr()),
            std::slice::from_raw_parts_mut(d, len),
            (&raw const __glyph_end).addr() - d.addr(),
        )
    };
    unpack(packed, data, glyph_bytes)?;
    STATE.store(UNPACKED, Ordering::Release);
    Ok(())
}

/// Whether they are there.
pub(crate) fn unpacked() -> Option<Unpacked> {
    (STATE.load(Ordering::Acquire) == UNPACKED).then_some(Unpacked(()))
}
