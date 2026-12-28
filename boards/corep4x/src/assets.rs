//! Restores the linker-selected read-only data before any of its consumers run
//! ([`crate::ffi::assets`]): the fonts and the engines' tables, unpacked on the other core while
//! the drivers start.

use std::thread::JoinHandle;

use crate::Error;
use crate::ffi::assets::{Unpacked, unpacked};
use crate::tasks::{self, Driver};

/// Their unpacking, under way.
pub(crate) struct Unpacking {
    /// `None` in a build that does not pack them, and once it was waited for.
    thread: Option<JoinHandle<()>>,
}

impl Unpacking {
    pub(crate) fn start() -> std::io::Result<Unpacking> {
        let thread = cfg!(packed_assets).then(|| tasks::spawn(Driver::Assets, Box::new(run)));
        Ok(Unpacking {
            thread: thread.transpose()?,
        })
    }

    /// Waits for its end, unless it was waited for.
    pub(crate) fn wait(&mut self) -> Result<Unpacked, Error> {
        if let Some(thread) = self.thread.take() {
            thread
                .join()
                .map_err(|_| "the fonts and tables not unpacked")?;
        }
        Ok(unpacked().ok_or("the fonts and tables not unpacked")?)
    }
}

fn run() {
    #[cfg(packed_assets)]
    if let Err(error) = crate::ffi::assets::unpack_with(restore) {
        log::error!("restoring assets: {error}");
    }
}

#[cfg(packed_assets)]
fn restore(packed: &[u8], data: &mut [u8], glyph_bytes: usize) -> Result<(), Error> {
    use femtochess_i18n::{Language, install_sources};

    let start = std::time::Instant::now();
    let languages =
        femtochess_board_logic::assets::restore(packed, data, glyph_bytes, Language::ALL.len())?;
    let mut sources = Language::ALL.map(|_| String::new());
    let mut size = data.len();
    for (language, source) in Language::ALL.into_iter().zip(&mut sources) {
        *source = languages.read(language.code())?;
        size += source.len();
    }
    drop(languages);
    install_sources(sources);
    log::info!(
        "Zstd assets: {} -> {} bytes in {} ms, {} KiB PSRAM free",
        packed.len(),
        size,
        start.elapsed().as_millis(),
        tasks::free_psram() / 1024
    );
    #[cfg(any(feature = "emu", feature = "stack-report"))]
    tasks::report("asset restoration");
    Ok(())
}
