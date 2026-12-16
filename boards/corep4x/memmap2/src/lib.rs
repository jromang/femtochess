//! A stand-in for [memmap2](https://github.com/RazrFalcon/memmap2-rs): the part of its interface
//! that Slint's font stack uses, without memory mapping, which ESP-IDF does not have (its libc has
//! no `mmap`, `PROT_*`, `MAP_*` nor `msync`: memmap2 0.9.12 does not build for
//! `riscv32imafc-esp-espidf`).
//!
//! # Why
//!
//! The screen draws its text from the TTF files embedded in the firmware, with Slint's run-time
//! font stack (Slint's `std`: fontique, parley, skrifa, swash). fontique depends on memmap2 for
//! one thing: `Mmap::map(&file)`, to read the fonts it finds as files (`scan.rs`, `font.rs`,
//! `source_cache.rs`). The firmware has none: fontique finds no system fonts on ESP-IDF (its
//! dummy back-end), the screen uses only the fonts it embeds, registered from memory, which never
//! go through here.
//!
//! So mapping a file always fails, as it would on a system without memory mapping, and fontique
//! skips the file. Cargo patches the whole workspace, the build scripts run on the PC included:
//! Slint's compiler, which embeds the fonts as files, never reads any either.
//!
//! The firmware's workspace patches it in (`[patch.crates-io]` in `boards/corep4x/Cargo.toml`);
//! the PC's builds use memmap2 itself.

use std::fs::File;
use std::io;
use std::ops::Deref;

/// A file's bytes, as memmap2's: never mapped here.
#[derive(Debug)]
pub struct Mmap(Vec<u8>);

impl Mmap {
    /// Always fails ([`io::ErrorKind::Unsupported`]): there is no memory mapping on this target.
    ///
    /// # Safety
    ///
    /// Nothing is mapped, so nothing is required: `unsafe` only keeps memmap2's signature, which
    /// its callers use.
    pub unsafe fn map(_file: &File) -> io::Result<Mmap> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no memory mapping on ESP-IDF",
        ))
    }
}

impl Deref for Mmap {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl AsRef<[u8]> for Mmap {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}
