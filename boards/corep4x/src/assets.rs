//! Restores the linker-selected read-only data before any of its consumers run
//! ([`crate::ffi::assets`]): the fonts and the engines' tables, unpacked on the other core while
//! the drivers start.

#[cfg(packed_assets)]
use std::thread::JoinHandle;

use crate::Error;
use crate::ffi::assets::{Unpacked, unpacked};
#[cfg(packed_assets)]
use crate::tasks::{self, Class};

/// Their unpacking, under way.
pub(crate) struct Unpacking {
    #[cfg(packed_assets)]
    thread: Option<JoinHandle<()>>,
}

impl Unpacking {
    pub(crate) fn start() -> std::io::Result<Unpacking> {
        #[cfg(packed_assets)]
        let thread = tasks::spawn(
            Class::Assets,
            Box::new(|| crate::ffi::assets::unpack_with(restore)),
        )?;
        Ok(Unpacking {
            #[cfg(packed_assets)]
            thread: Some(thread),
        })
    }

    /// Waits for its end, unless it was waited for.
    pub(crate) fn wait(&mut self) -> Result<Unpacked, Error> {
        #[cfg(packed_assets)]
        if let Some(thread) = self.thread.take() {
            thread
                .join()
                .map_err(|_| "the fonts and tables not unpacked")?;
        }
        Ok(unpacked().ok_or("the fonts and tables not unpacked")?)
    }
}

#[cfg(all(packed_assets, not(feature = "assets-zstd")))]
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

#[cfg(all(packed_assets, feature = "assets-zstd"))]
fn unpack(input: &[u8], output: &mut [u8]) {
    use std::io::Read;
    let mut decoder = ruzstd::decoding::StreamingDecoder::new(input).expect("Zstd frame");
    decoder.read_exact(output).expect("invalid Zstd assets");
    assert_eq!(decoder.read(&mut [0]).expect("Zstd trailer"), 0);
}

#[cfg(packed_assets)]
fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().expect("asset header"))
}

#[cfg(packed_assets)]
fn restore(packed: &[u8], data: &mut [u8]) {
    let start = std::time::Instant::now();
    let (header, bytes) = packed.split_at(8);
    let (rows, stream) = bytes.split_at(word(&header[4..]) as usize);
    unpack(stream, data);
    // Each SDF glyph has one extra byte after its raster. Leave it intact.
    let mut rest = &mut data[..];
    for [width, height] in rows.as_chunks::<2>().0 {
        let width = usize::from(*width);
        let area = width * usize::from(*height);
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
        start.elapsed().as_millis(),
        tasks::free_psram() / 1024
    );
}
