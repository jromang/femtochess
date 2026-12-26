//! The microSD card in SPI mode (SDMMC's host is ESP-Hosted's, for the C6 module), mounted as
//! M5Stack's factory firmware's `sd_tools` mounts it in SPI mode (`init_spi_mode()`, with the
//! settings its `app_main()` gives it): CS GPIO 50, MOSI GPIO 7, MISO GPIO 8, SCK GPIO 10 on SPI3
//! (its default host) with transfers of 2048 bytes at most; no internal pull-ups in SPI mode; the
//! SPI bus, then `esp_vfs_fat_sdspi_mount`, the bus freed if the mount fails. The card's power is
//! the L3B rail and its detect switch is on the I/O expander (`board.rs`).
//!
//! **The clock: 40 MHz**, where `sd_tools` stays at 20 MHz. It is the SD standard's High Speed mode
//! (50 MHz at most), which ESP-IDF turns on only when the card says it has it, and what the P4
//! allows on pins that go through its GPIO matrix. Whether the board's traces leave the card's
//! answer enough time, only the board tells: once mounted at that speed, [`CHECKED`] bytes are read,
//! each block's CRC checked by the driver, and any error mounts the card again at 20 MHz. A card
//! that says it has no High Speed mode stays at 20 MHz, and nothing is read to check it.
//!
//! FAT at `/sdcard`, never formatted (`sd_tools`' allocation unit, 64 KB, would only serve a
//! format), with long file names and UTF-8 names (`sdkconfig.defaults`) and up to
//! [`driver::MAX_FILES`] files open at once, where `sd_tools` allows 5: the books, the opening tree, a voice, the
//! endgame tables (`shakmaty-syzygy` keeps each table it probed open), a ROM set, a game being
//! written. FatFS's VFS implements `pread` (`vfs_fat_pread` in ESP-IDF v6.1: a seek, a read and a seek
//! back under the file system's lock), so std's `FileExt::read_at`, which the endgame tables use,
//! works.

use std::path::Path;

use esp_idf_svc::sys::{self, EspError, FILINFO, SDMMC_FREQ_DEFAULT, SDMMC_FREQ_HIGHSPEED};

pub(crate) use crate::ffi::sdcard::MOUNT;
use femtochess_core::preferences::{self, Preferences};
use femtochess_ui_model::Language;

use crate::ffi::sdcard::{self as driver, Identity, Mounted, walk};

/// What is read of the card at its high speed before it is trusted: some 0.2 s.
pub(crate) const CHECKED: usize = 512 * 1024;
/// And how much at a time, as a large file's reads.
const CHECKED_AT_ONCE: usize = 32 * 1024;

/// The card, mounted.
#[derive(Debug)]
pub(crate) struct Card {
    pub identity: Identity,
    /// What it was read at when it was checked, in KB/s: at its high speed only.
    pub read_kbs: Option<u32>,
}

/// Whether a directory entry is a folder.
fn is_folder(entry: &FILINFO) -> bool {
    u32::from(entry.fattrib) & sys::AM_DIR != 0
}

/// The endgame tables' folders, with their files' sizes.
pub(crate) fn list_folder(path: &Path) -> Option<Vec<femtochess_app::Listed>> {
    let mut entries = Vec::new();
    walk(path, |name, entry| {
        entries.push(femtochess_app::Listed {
            name: name.to_string(),
            size: entry.fsize,
            folder: is_folder(entry),
        });
    })?;
    Some(entries)
}

/// The ROMs' archives: their size and FAT modification time.
pub(crate) fn rom_directory() -> Option<femtochess_app::RomDirectory> {
    let mut entries = femtochess_app::RomDirectory::new();
    walk(Path::new("/sdcard/engines/retro"), |name, entry| {
        let Some((set, extension)) = name.rsplit_once('.') else {
            return;
        };
        if is_folder(entry) || !extension.eq_ignore_ascii_case("zip") {
            return;
        }
        let modified = (u64::from(entry.fdate) << 16) | u64::from(entry.ftime);
        let set = set.to_ascii_lowercase();
        entries.insert(set, (entry.fsize, modified));
    })?;
    Some(entries)
}

/// Mounts the card at [`MOUNT`]: the SPI bus, the SD SPI host (`SDSPI_HOST_DEFAULT()` and
/// `SDSPI_DEVICE_CONFIG_DEFAULT()` with the board's pins and host), the FAT file system; at 40 MHz
/// when the card and the board can, else at 20 MHz.
pub(crate) fn mount() -> Result<Card, EspError> {
    // After a warm reset the detect switch can be closed while the card still
    // rejects SEND_IF_COND. Give the card time to settle without cycling L3B,
    // which also powers other peripherals. Never retry a filesystem error. The
    // last tries are at the lower speed: the higher one may be what fails.
    for (delay_ms, khz) in [(200, SDMMC_FREQ_HIGHSPEED), (500, SDMMC_FREQ_HIGHSPEED)] {
        match mount_once(khz) {
            Err(e)
                if matches!(
                    e.code(),
                    sys::ESP_ERR_INVALID_RESPONSE | sys::ESP_ERR_TIMEOUT | sys::ESP_ERR_INVALID_CRC
                ) =>
            {
                log::warn!("SD card: {e}, retrying in {delay_ms} ms");
                std::thread::sleep(std::time::Duration::from_millis(delay_ms));
            }
            result => return result,
        }
    }
    mount_once(SDMMC_FREQ_DEFAULT)
}

/// Reads the card's first [`CHECKED`] bytes (the partition table, the file allocation table…),
/// whose blocks' CRC the driver checks: how fast, in KB/s.
fn check(card: &mut Mounted) -> Result<u32, EspError> {
    let sector = card.sectors().size;
    let sectors = (CHECKED / sector).min(card.sectors().count);
    let at_once = CHECKED_AT_ONCE / sector;
    let mut buffer = vec![0u8; at_once * sector];
    let started = std::time::Instant::now();
    let mut at = 0;
    while at < sectors {
        let count = at_once.min(sectors - at);
        card.read_sectors(at, &mut buffer[..count * sector])?;
        at += count;
    }
    let us = started.elapsed().as_micros().max(1) as u64;
    Ok(((sectors * sector) as u64 * 1000 / us) as u32)
}

fn mount_once(khz: u32) -> Result<Card, EspError> {
    let mut card = driver::mount(khz)?;
    let mut read_kbs = None;
    if card.khz() > SDMMC_FREQ_DEFAULT as i32 {
        match check(&mut card) {
            Ok(kbs) => read_kbs = Some(kbs),
            Err(e) => {
                log::warn!(
                    "SD card: {e} while reading at {khz} kHz, back to {SDMMC_FREQ_DEFAULT} kHz"
                );
                card.unmount()?;
                return mount_once(SDMMC_FREQ_DEFAULT);
            }
        }
    }
    Ok(Card {
        identity: card.share(),
        read_kbs,
    })
}

/// The FAT file system's free space now, in bytes (the updates check it before a download).
pub(crate) fn free_space() -> std::io::Result<u64> {
    let space = driver::space().map_err(std::io::Error::other)?;
    Ok(space.free)
}

/// The language of the card's preferences: English without them.
pub(crate) fn language() -> Language {
    let path = Path::new(crate::SD).join(preferences::PATH);
    let text = std::fs::read_to_string(path).unwrap_or_default();
    femtochess_ui_model::language_of(&Preferences::from_toml(&text).0)
}
