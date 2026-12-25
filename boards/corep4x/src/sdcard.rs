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
//! format), with long file names and UTF-8 names (`sdkconfig.defaults`) and up to [`MAX_FILES`]
//! files open at once, where `sd_tools` allows 5: the books, the opening tree, a voice, the
//! endgame tables (`shakmaty-syzygy` keeps each table it probed open), a ROM set, a game being
//! written. FatFS's VFS implements `pread` (`vfs_fat_pread` in ESP-IDF v6.1: a seek, a read and a seek
//! back under the file system's lock), so std's `FileExt::read_at`, which the endgame tables use,
//! works.

use std::ffi::CStr;
use std::ptr;

use esp_idf_svc::sys;
use esp_idf_svc::sys::{
    EspError, SDMMC_FREQ_DEFAULT, SDMMC_FREQ_HIGHSPEED, esp, esp_vfs_fat_info,
    esp_vfs_fat_mount_config_t, esp_vfs_fat_sdcard_unmount, esp_vfs_fat_sdspi_mount, gpio_num_t,
    sdmmc_card_t, sdmmc_current_limit_t_SDMMC_CURRENT_LIMIT_200MA,
    sdmmc_delay_phase_t_SDMMC_DELAY_PHASE_0, sdmmc_driver_strength_t_SDMMC_DRIVER_STRENGTH_B,
    sdmmc_host_t, sdmmc_read_sectors, sdspi_device_config_t, sdspi_host_check_buffer_alignment,
    sdspi_host_do_transaction, sdspi_host_get_real_freq, sdspi_host_init, sdspi_host_io_int_enable,
    sdspi_host_io_int_wait, sdspi_host_remove_device, sdspi_host_set_card_clk, spi_bus_config_t,
    spi_bus_free, spi_bus_initialize, spi_common_dma_t_SPI_DMA_CH_AUTO,
    spi_host_device_t_SPI3_HOST,
};

// exFAT changes the layout of FatFs objects. Bindgen must see the same
// configuration as the C driver, even with an existing ESP-IDF build.
const _: () = assert!(sys::FF_FS_EXFAT == 1 && size_of::<sys::FSIZE_t>() == 8);

/// Where the card is mounted.
pub(crate) const MOUNT: &CStr = c"/sdcard";
/// The card's pins.
const CS: gpio_num_t = 50;
const MOSI: gpio_num_t = 7;
const MISO: gpio_num_t = 8;
const SCK: gpio_num_t = 10;
/// The most files open at once.
pub(crate) const MAX_FILES: i32 = 32;
/// The largest SPI transfer (`sd_tools`' `spi_max_transfer_sz`).
const MAX_TRANSFER: i32 = 2048;
/// What is read of the card at its high speed before it is trusted: some 0.2 s.
pub(crate) const CHECKED: usize = 512 * 1024;
/// And how much at a time, as a large file's reads.
const CHECKED_AT_ONCE: usize = 32 * 1024;
/// `sd_tools`' allocation unit (used only to format, which is never done).
const ALLOCATION_UNIT: usize = 64 * 1024;
/// `SDMMC_HOST_FLAG_SPI` and `SDMMC_HOST_FLAG_DEINIT_ARG` (`sd_protocol_types.h`).
const HOST_FLAG_SPI: u32 = 1 << 3;
const HOST_FLAG_DEINIT_ARG: u32 = 1 << 5;
/// No pin (`GPIO_NUM_NC`).
const NO_PIN: gpio_num_t = -1;

/// The card, mounted.
#[derive(Debug)]
pub(crate) struct Card {
    /// The card's name (its CID's), its capacity in bytes and its clock in kHz.
    pub name: String,
    pub capacity: u64,
    pub khz: i32,
    /// What it was read at when it was checked, in KB/s: at its high speed only.
    pub read_kbs: Option<u32>,
    pub filesystem: &'static str,
    /// The FAT file system's size and free space, in bytes.
    pub total: u64,
    pub free: u64,
}

/// FatFs drive number of the one card, mounted for the whole boot.
static DRIVE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();

/// Walks a folder of the card (`path`, under [`MOUNT`]). Rust's ESP-IDF read_dir uses readdir_r,
/// which bypasses ESP-IDF's readdir/stat cache: each file's size asked afterwards reads the
/// folder again from its start. Here they come from the directory entries themselves. `None` on
/// an error: the application falls back to individual lookups.
fn walk(path: &std::path::Path, mut each: impl FnMut(&str, &sys::FILINFO)) -> Option<()> {
    let folder = path.to_str()?.strip_prefix(MOUNT.to_str().ok()?)?;
    let path = std::ffi::CString::new(format!("{}:{folder}", DRIVE.get()?)).ok()?;
    let mut dir = sys::FF_DIR::default();
    // SAFETY: the drive is mounted, the path terminated and dir writable.
    if unsafe { sys::f_opendir(&raw mut dir, path.as_ptr()) } != sys::FRESULT_FR_OK {
        return None;
    }
    let mut entry = sys::FILINFO::default();
    let result = loop {
        // SAFETY: dir is open and entry is writable for the call.
        if unsafe { sys::f_readdir(&raw mut dir, &raw mut entry) } != sys::FRESULT_FR_OK {
            break None;
        }
        if entry.fname[0] == 0 {
            break Some(());
        }
        // SAFETY: a successful f_readdir terminates the UTF-8 name in fname.
        let name = unsafe { CStr::from_ptr(entry.fname.as_ptr()) };
        if let Ok(name) = name.to_str() {
            each(name, &entry);
        }
    };
    // SAFETY: close the directory exactly once after either loop exit.
    unsafe { sys::f_closedir(&raw mut dir) };
    result
}

/// Whether a directory entry is a folder.
fn is_folder(entry: &sys::FILINFO) -> bool {
    u32::from(entry.fattrib) & sys::AM_DIR != 0
}

/// The endgame tables' folders, with their files' sizes.
pub(crate) fn list_folder(path: &std::path::Path) -> Option<Vec<femtochess_app::Listed>> {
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
    walk(
        std::path::Path::new("/sdcard/engines/retro"),
        |name, entry| {
            let Some((set, extension)) = name.rsplit_once('.') else {
                return;
            };
            if is_folder(entry) || !extension.eq_ignore_ascii_case("zip") {
                return;
            }
            let modified = (u64::from(entry.fdate) << 16) | u64::from(entry.ftime);
            let set = set.to_ascii_lowercase();
            entries.insert(set, (entry.fsize, modified));
        },
    )?;
    Some(entries)
}

/// Read the mounted volume's type from FatFs before sharing it with other tasks.
fn filesystem(card: &sdmmc_card_t) -> &'static str {
    // SAFETY: the card is mounted and remains registered for the whole boot.
    let drive = unsafe { sys::ff_diskio_get_pdrv_card(card) };
    if drive > 9 {
        return "unknown";
    }
    let _ = DRIVE.set(drive);
    let path = [b'0' + drive, b':', 0];
    let mut clusters = 0;
    let mut fs = ptr::null_mut();
    // SAFETY: path is terminated and both output pointers are writable.
    let status = unsafe { sys::f_getfree(path.as_ptr().cast(), &raw mut clusters, &raw mut fs) };
    if status != sys::FRESULT_FR_OK || fs.is_null() {
        return "unknown";
    }
    // SAFETY: FatFs returned the mounted volume and it cannot be unmounted here.
    match u32::from(unsafe { (*fs).fs_type }) {
        sys::FS_FAT12 => "FAT12",
        sys::FS_FAT16 => "FAT16",
        sys::FS_FAT32 => "FAT32",
        sys::FS_EXFAT => "exFAT",
        _ => "unknown",
    }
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
fn check(card: *mut sdmmc_card_t) -> Result<u32, EspError> {
    // SAFETY: the mount succeeded, so `card` points to the driver's card, not used elsewhere yet.
    let csd = unsafe { (*card).csd };
    let sector = csd.sector_size.max(1) as usize;
    let sectors = (CHECKED / sector).min(csd.capacity.max(0) as usize);
    let at_once = CHECKED_AT_ONCE / sector;
    let mut buffer = vec![0u8; at_once * sector];
    let started = std::time::Instant::now();
    let mut at = 0;
    while at < sectors {
        let count = at_once.min(sectors - at);
        // SAFETY: `buffer` holds `count` sectors, and they are within the card's capacity.
        esp!(unsafe { sdmmc_read_sectors(card, buffer.as_mut_ptr().cast(), at, count) })?;
        at += count;
    }
    let us = started.elapsed().as_micros().max(1) as u64;
    Ok(((sectors * sector) as u64 * 1000 / us) as u32)
}

fn mount_once(khz: u32) -> Result<Card, EspError> {
    let host = spi_host_device_t_SPI3_HOST;
    let mut bus = spi_bus_config_t {
        max_transfer_sz: MAX_TRANSFER,
        ..Default::default()
    };
    // mosi, miso, sclk, quadwp, quadhd, data4–data7.
    bus.__bindgen_anon_1.iocfg = [
        MOSI, MISO, SCK, NO_PIN, NO_PIN, NO_PIN, NO_PIN, NO_PIN, NO_PIN,
    ];
    // SAFETY: `bus` is a complete configuration, read during the call.
    esp!(unsafe { spi_bus_initialize(host, &raw const bus, spi_common_dma_t_SPI_DMA_CH_AUTO) })?;

    let mut sd = sdmmc_host_t {
        flags: HOST_FLAG_SPI | HOST_FLAG_DEINIT_ARG,
        slot: host as i32,
        max_freq_khz: khz as i32,
        io_voltage: 3.3,
        driver_strength: sdmmc_driver_strength_t_SDMMC_DRIVER_STRENGTH_B,
        current_limit: sdmmc_current_limit_t_SDMMC_CURRENT_LIMIT_200MA,
        init: Some(sdspi_host_init),
        set_card_clk: Some(sdspi_host_set_card_clk),
        do_transaction: Some(sdspi_host_do_transaction),
        io_int_enable: Some(sdspi_host_io_int_enable),
        io_int_wait: Some(sdspi_host_io_int_wait),
        command_timeout_ms: 0,
        get_real_freq: Some(sdspi_host_get_real_freq),
        input_delay_phase: sdmmc_delay_phase_t_SDMMC_DELAY_PHASE_0,
        unaligned_multi_block_rw_max_chunk_size: 16,
        check_buffer_alignment: Some(sdspi_host_check_buffer_alignment),
        ..Default::default()
    };
    sd.__bindgen_anon_1.deinit_p = Some(sdspi_host_remove_device);
    let slot = sdspi_device_config_t {
        host_id: host,
        gpio_cs: CS,
        gpio_cd: NO_PIN,
        gpio_wp: NO_PIN,
        gpio_int: NO_PIN,
        gpio_wp_polarity: false,
        duty_cycle_pos: 0,
        wait_for_miso: 0,
    };
    let fat = esp_vfs_fat_mount_config_t {
        format_if_mount_failed: false,
        max_files: MAX_FILES,
        allocation_unit_size: ALLOCATION_UNIT,
        disk_status_check_enable: false,
        use_one_fat: false,
    };
    let mut card: *mut sdmmc_card_t = ptr::null_mut();
    // SAFETY: the SPI bus is initialised; the configurations are complete and read during the
    // call; `card` receives the driver's card, which lives as long as the mount (never undone).
    let mounted = esp!(unsafe {
        esp_vfs_fat_sdspi_mount(
            MOUNT.as_ptr(),
            &raw const sd,
            &raw const slot,
            &raw const fat,
            &raw mut card,
        )
    });
    if let Err(e) = mounted {
        // SAFETY: the bus initialised above, no device left on it after the failed mount.
        if let Err(freed) = esp!(unsafe { spi_bus_free(host) }) {
            log::warn!("SPI bus not freed: {freed}");
        }
        return Err(e);
    }
    // SAFETY: the mount succeeded, so `card` points to the driver's card.
    let read_kbs = if unsafe { (*card).real_freq_khz } > SDMMC_FREQ_DEFAULT as i32 {
        match check(card) {
            Ok(kbs) => Some(kbs),
            Err(e) => {
                log::warn!(
                    "SD card: {e} while reading at {khz} kHz, back to {SDMMC_FREQ_DEFAULT} kHz"
                );
                // SAFETY: the card mounted above, no file open on it yet.
                esp!(unsafe { esp_vfs_fat_sdcard_unmount(MOUNT.as_ptr(), card) })?;
                // SAFETY: no device is left on the bus.
                esp!(unsafe { spi_bus_free(host) })?;
                return mount_once(SDMMC_FREQ_DEFAULT);
            }
        }
    } else {
        None
    };
    let (mut total, mut free) = (0, 0);
    // SAFETY: the file system is mounted at MOUNT; the call writes the two sizes.
    if let Err(e) = esp!(unsafe { esp_vfs_fat_info(MOUNT.as_ptr(), &raw mut total, &raw mut free) })
    {
        log::warn!("the card's free space: {e}");
    }
    // SAFETY: the mount succeeded, so `card` points to the driver's card, which stays.
    let card = unsafe { &*card };
    // SAFETY: the card's CID was read by the mount; `name` is a zero-padded array of chars.
    let cid = unsafe { card.__bindgen_anon_1.cid };
    let name: String = cid
        .name
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| char::from(c))
        .collect();
    Ok(Card {
        name,
        capacity: card.csd.capacity.max(0) as u64 * card.csd.sector_size.max(0) as u64,
        khz: card.real_freq_khz,
        read_kbs,
        filesystem: filesystem(card),
        total,
        free,
    })
}

/// The FAT file system's free space now, in bytes (the updates check it before a download).
pub(crate) fn free_space() -> std::io::Result<u64> {
    let (mut total, mut free) = (0, 0);
    // SAFETY: `MOUNT` is a C string; the call writes the two sizes, and fails if nothing is
    // mounted there.
    esp!(unsafe { esp_vfs_fat_info(MOUNT.as_ptr(), &raw mut total, &raw mut free) })
        .map_err(std::io::Error::other)?;
    Ok(free)
}
