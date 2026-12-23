//! Restore the linker-selected read-only data before any of its consumers run.
//! Only the bytes of glyphs and integer lookup tables move. Slint's references
//! and the code addressing those tables are relocated by the normal linker.
fn micros() -> i64 {
    // SAFETY: the IDF timer is available as soon as the scheduler starts.
    unsafe { esp_idf_svc::sys::esp_timer_get_time() }
}

unsafe extern "C" {
    static __packed_start: u8;
    static __packed_end: u8;
    static mut __assets_start: u8;
    static __assets_end: u8;
}

#[cfg(not(feature = "assets-zstd"))]
fn unpack(input: &[u8], output: &mut [u8]) {
    let n = miniz_oxide::inflate::decompress_slice_iter_to_slice(
        output,
        std::iter::once(input),
        true,
        false,
    )
    .expect("invalid DEFLATE assets");
    assert_eq!(n, output.len());
}

#[cfg(feature = "assets-zstd")]
fn unpack(input: &[u8], output: &mut [u8]) {
    use std::io::Read;
    let mut decoder = ruzstd::decoding::StreamingDecoder::new(input).expect("Zstd frame");
    decoder.read_exact(output).expect("invalid Zstd assets");
    assert_eq!(decoder.read(&mut [0]).expect("Zstd trailer"), 0);
}

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().expect("asset header"))
}

/// # Safety
/// Call exactly once, and let it end before the UI and chess engines start.
pub(super) unsafe fn restore() {
    let start = micros();
    // SAFETY: pack.py reserves two disjoint ranges via the IDF linker
    // script. The destination is exclusively owned by this startup step.
    // No application code that references the data has run yet.
    let (packed, data) = unsafe {
        let p = &raw const __packed_start;
        let d = &raw mut __assets_start;
        let len = (&raw const __assets_end).addr() - d.addr();
        d.write_bytes(0, len);
        (
            std::slice::from_raw_parts(p, (&raw const __packed_end).addr() - p.addr()),
            std::slice::from_raw_parts_mut(d, len),
        )
    };
    let (header, bytes) = packed.split_at(8);
    let (rows, stream) = bytes.split_at(word(&header[4..]) as usize);
    unpack(stream, data);
    // Each SDF glyph has one extra byte after its raster. Leave it intact.
    let mut rest = &mut data[..];
    for pair in rows.chunks_exact(2) {
        let width = usize::from(pair[0]);
        let area = width * usize::from(pair[1]);
        let (glyph, next) = rest.split_at_mut(area + 1);
        for i in width..area {
            glyph[i] = glyph[i].wrapping_add(glyph[i - width]);
        }
        rest = next;
    }
    assert_eq!(crc32fast::hash(data), word(header), "restored asset CRC");
    log::info!(
        "{} assets: {} -> {} bytes in {} ms, {} KiB PSRAM free",
        if cfg!(feature = "assets-zstd") {
            "Zstd"
        } else {
            "DEFLATE"
        },
        packed.len(),
        data.len(),
        (micros() - start) / 1000,
        super::tasks::free_psram() / 1024
    );
}
