//! The microSD card and FatFs, through ESP-IDF's SD driver in SPI mode.

use std::ffi::{CStr, CString, c_int, c_void};
use std::ptr;
use std::sync::OnceLock;
use std::time::Duration;

use esp_idf_svc::sys;
use esp_idf_svc::sys::{
    EspError, esp, esp_vfs_fat_info, esp_vfs_fat_mount_config_t, esp_vfs_fat_sdcard_unmount,
    esp_vfs_fat_sdspi_mount, gpio_num_t, sdmmc_card_t, sdmmc_command_t,
    sdmmc_current_limit_t_SDMMC_CURRENT_LIMIT_200MA, sdmmc_delay_phase_t_SDMMC_DELAY_PHASE_0,
    sdmmc_driver_strength_t_SDMMC_DRIVER_STRENGTH_B, sdmmc_host_t, sdmmc_read_sectors,
    sdspi_device_config_t, sdspi_host_check_buffer_alignment, sdspi_host_do_transaction,
    sdspi_host_get_real_freq, sdspi_host_init, sdspi_host_io_int_enable, sdspi_host_io_int_wait,
    sdspi_host_remove_device, sdspi_host_set_card_clk, spi_bus_config_t, spi_bus_free,
    spi_bus_initialize, spi_common_dma_t_SPI_DMA_CH_AUTO, spi_host_device_t,
    spi_host_device_t_SPI3_HOST,
};

// exFAT changes the layout of FatFs objects. Bindgen must see the same
// configuration as the C driver, even with an existing ESP-IDF build.
const _: () = assert!(sys::FF_FS_EXFAT == 1 && size_of::<sys::FSIZE_t>() == 8);

/// Where the card is mounted.
pub(crate) const MOUNT: &CStr = c"/sdcard";
/// The card's SPI host and pins.
const HOST: spi_host_device_t = spi_host_device_t_SPI3_HOST;
const CS: gpio_num_t = 50;
const MOSI: gpio_num_t = 7;
const MISO: gpio_num_t = 8;
const SCK: gpio_num_t = 10;
/// The most files open at once.
pub(crate) const MAX_FILES: i32 = 32;
/// The largest SPI transfer (`sd_tools`' `spi_max_transfer_sz`).
const MAX_TRANSFER: i32 = 2048;
/// `sd_tools`' allocation unit (used only to format, which is never done).
const ALLOCATION_UNIT: usize = 64 * 1024;
/// `SDMMC_HOST_FLAG_SPI` and `SDMMC_HOST_FLAG_DEINIT_ARG` (`sd_protocol_types.h`).
const HOST_FLAG_SPI: u32 = 1 << 3;
const HOST_FLAG_DEINIT_ARG: u32 = 1 << 5;
/// The sectors read or written at once through [`bounce`], and their size.
const AT_ONCE: usize = 16;
const SECTOR: usize = 512;
/// What a buffer's address is a multiple of for the DMA and the L1 cache: a cache line.
const CACHE_LINE: usize = 64;
/// The waits before a read that failed is tried again: a second in all.
const AGAIN_AFTER_MS: [u64; 8] = [1, 2, 10, 20, 50, 100, 300, 500];
/// No pin (`GPIO_NUM_NC`).
const NO_PIN: gpio_num_t = -1;

/// FatFs drive number of the one card, mounted for the whole boot.
static DRIVE: OnceLock<u8> = OnceLock::new();

/// The card, mounted at [`MOUNT`], and nobody using it yet.
#[derive(Debug)]
pub(crate) struct Mounted(*mut sdmmc_card_t);

/// The driver's buffer in internal RAM, between the card and the PSRAM, whole for the whole boot.
/// Without one, the driver looks for 8 KB at each read, and the reads fail one after the other when
/// two engines and the network leave the DMA less than that.
fn bounce() -> *mut c_void {
    static BOUNCE: OnceLock<usize> = OnceLock::new();
    let address = *BOUNCE.get_or_init(|| {
        // SAFETY: an allocation, null when there is no room: the driver then looks for its own.
        unsafe {
            sys::heap_caps_aligned_alloc(
                CACHE_LINE,
                AT_ONCE * SECTOR,
                sys::MALLOC_CAP_DMA | sys::MALLOC_CAP_INTERNAL,
            )
        }
        .expose_provenance()
    });
    ptr::with_exposed_provenance_mut(address)
}

/// Sends the card a command without data; whether it took it.
fn told(slot: c_int, opcode: u32, response: u32) -> bool {
    let mut command = sdmmc_command_t {
        opcode,
        flags: (sys::SCF_CMD_AC | response) as c_int,
        timeout_ms: 100,
        ..Default::default()
    };
    // SAFETY: a whole command without data, alive during the call, to a slot that the driver uses.
    let sent = unsafe { sdspi_host_do_transaction(slot, &raw mut command) };
    sent == sys::ESP_OK && command.response[0] == 0
}

/// The driver's transaction, a read that failed tried again: a bit lost on the line (each block has
/// its CRC), a card that answered late, no memory for the DMA at that moment. A write is not: what
/// the card did of it is not known.
unsafe extern "C" fn transaction(slot: c_int, command: *mut sdmmc_command_t) -> sys::esp_err_t {
    // SAFETY: the driver's call, passed on as it came.
    let mut result = unsafe { sdspi_host_do_transaction(slot, command) };
    // SAFETY: the driver's command, valid during its call.
    let (opcode, arg) = unsafe { ((*command).opcode, (*command).arg) };
    if ![sys::MMC_READ_BLOCK_SINGLE, sys::MMC_READ_BLOCK_MULTIPLE].contains(&opcode) {
        return result;
    }
    let first = result;
    for (tries, wait) in (1..).zip(AGAIN_AFTER_MS) {
        if !matches!(
            result,
            sys::ESP_ERR_NO_MEM
                | sys::ESP_ERR_TIMEOUT
                | sys::ESP_ERR_INVALID_CRC
                | sys::ESP_ERR_INVALID_RESPONSE
        ) {
            if tries > 1 {
                log::warn!("SD card: sector {arg} read after {tries} tries (error {first:#x})");
            }
            return result;
        }
        std::thread::sleep(Duration::from_millis(wait));
        // The card may be waiting for a command, or be sending the blocks still: what it answers is
        // then its data, until it is told to stop.
        if !told(slot, sys::MMC_SEND_STATUS, sys::SCF_RSP_R2) {
            told(slot, sys::MMC_STOP_TRANSMISSION, sys::SCF_RSP_R1B);
            told(slot, sys::MMC_SEND_STATUS, sys::SCF_RSP_R2);
        }
        // SAFETY: the same command: the driver only wrote its response and its error.
        result = unsafe { sdspi_host_do_transaction(slot, command) };
    }
    result
}

/// Mounts the card with its clock at `khz` at most: the SPI bus, the SD SPI host
/// (`SDSPI_HOST_DEFAULT()` and `SDSPI_DEVICE_CONFIG_DEFAULT()` with the board's pins and host), the
/// FAT file system.
pub(crate) fn mount(khz: u32) -> Result<Mounted, EspError> {
    let mut bus = spi_bus_config_t {
        max_transfer_sz: MAX_TRANSFER,
        ..Default::default()
    };
    // mosi, miso, sclk, quadwp, quadhd, data4–data7.
    bus.__bindgen_anon_1.iocfg = [
        MOSI, MISO, SCK, NO_PIN, NO_PIN, NO_PIN, NO_PIN, NO_PIN, NO_PIN,
    ];
    // SAFETY: `bus` is a complete configuration, read during the call.
    esp!(unsafe { spi_bus_initialize(HOST, &raw const bus, spi_common_dma_t_SPI_DMA_CH_AUTO) })?;

    let mut sd = sdmmc_host_t {
        flags: HOST_FLAG_SPI | HOST_FLAG_DEINIT_ARG,
        slot: HOST as i32,
        max_freq_khz: khz as i32,
        io_voltage: 3.3,
        driver_strength: sdmmc_driver_strength_t_SDMMC_DRIVER_STRENGTH_B,
        current_limit: sdmmc_current_limit_t_SDMMC_CURRENT_LIMIT_200MA,
        init: Some(sdspi_host_init),
        set_card_clk: Some(sdspi_host_set_card_clk),
        do_transaction: Some(transaction),
        io_int_enable: Some(sdspi_host_io_int_enable),
        io_int_wait: Some(sdspi_host_io_int_wait),
        command_timeout_ms: 0,
        get_real_freq: Some(sdspi_host_get_real_freq),
        input_delay_phase: sdmmc_delay_phase_t_SDMMC_DELAY_PHASE_0,
        unaligned_multi_block_rw_max_chunk_size: AT_ONCE,
        dma_aligned_buffer: bounce(),
        check_buffer_alignment: Some(sdspi_host_check_buffer_alignment),
        ..Default::default()
    };
    sd.__bindgen_anon_1.deinit_p = Some(sdspi_host_remove_device);
    let slot = sdspi_device_config_t {
        host_id: HOST,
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
    // call; `card` receives the driver's card, which lives as long as the mount.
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
        if let Err(freed) = esp!(unsafe { spi_bus_free(HOST) }) {
            log::warn!("SPI bus not freed: {freed}");
        }
        return Err(e);
    }
    Ok(Mounted(card))
}

/// The card's sectors: their size in bytes, their number.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sectors {
    pub size: usize,
    pub count: usize,
}

impl Mounted {
    fn card(&self) -> &sdmmc_card_t {
        // SAFETY: the mount succeeded, so this points to the driver's card, which lives as long as
        // the mount, and which the driver does not change once mounted.
        unsafe { &*self.0 }
    }

    /// Its clock, in kHz.
    pub(crate) fn khz(&self) -> i32 {
        self.card().real_freq_khz
    }

    pub(crate) fn sectors(&self) -> Sectors {
        let csd = self.card().csd;
        Sectors {
            size: csd.sector_size.max(1) as usize,
            count: csd.capacity.max(0) as usize,
        }
    }

    /// Reads the sectors from `first` that `buffer` has room for, their CRC checked.
    pub(crate) fn read_sectors(&mut self, first: usize, buffer: &mut [u8]) -> Result<(), EspError> {
        let count = buffer.len() / self.sectors().size;
        // SAFETY: `buffer` holds `count` sectors; the card, mounted, is not used elsewhere yet
        // (`&mut self`), and refuses what is beyond its capacity.
        esp!(unsafe { sdmmc_read_sectors(self.0, buffer.as_mut_ptr().cast(), first, count) })
    }

    /// Unmounts it and frees its bus.
    pub(crate) fn unmount(self) -> Result<(), EspError> {
        // SAFETY: the card mounted, no file open on it yet: it is given to the others by `share`.
        esp!(unsafe { esp_vfs_fat_sdcard_unmount(MOUNT.as_ptr(), self.0) })?;
        // SAFETY: no device is left on the bus.
        esp!(unsafe { spi_bus_free(HOST) })
    }

    /// Leaves it mounted for the whole boot, for everyone: what it is.
    pub(crate) fn share(self) -> Identity {
        let space = space().unwrap_or_else(|e| {
            log::warn!("the card's free space: {e}");
            Space { total: 0, free: 0 }
        });
        let card = self.card();
        // SAFETY: the card's CID was read by the mount; `name` is a zero-padded array of chars.
        let cid = unsafe { card.__bindgen_anon_1.cid };
        Identity {
            name: cid
                .name
                .iter()
                .take_while(|&&c| c != 0)
                .map(|&c| char::from(c))
                .collect(),
            capacity: card.csd.capacity.max(0) as u64 * card.csd.sector_size.max(0) as u64,
            khz: card.real_freq_khz,
            filesystem: filesystem(card),
            space,
        }
    }
}

/// What the card is.
#[derive(Debug)]
pub(crate) struct Identity {
    /// Its name (its CID's).
    pub name: String,
    /// In bytes.
    pub capacity: u64,
    /// Its clock.
    pub khz: i32,
    pub filesystem: &'static str,
    pub space: Space,
}

/// The mounted volume's type, its drive kept for [`walk`].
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

/// The FAT file system's size and free space, in bytes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Space {
    pub total: u64,
    pub free: u64,
}

/// The card's space now; an error when none is mounted.
pub(crate) fn space() -> Result<Space, EspError> {
    let (mut total, mut free) = (0, 0);
    // SAFETY: `MOUNT` is a C string; the call writes the two sizes, and fails if nothing is
    // mounted there.
    esp!(unsafe { esp_vfs_fat_info(MOUNT.as_ptr(), &raw mut total, &raw mut free) })?;
    Ok(Space { total, free })
}

/// Walks a folder of the shared card (`path`, under [`MOUNT`]). Rust's ESP-IDF `read_dir` uses
/// `readdir_r`, which bypasses ESP-IDF's readdir/stat cache: each file's size asked afterwards reads
/// the folder again from its start. Here they come from the directory entries themselves. `None` on
/// an error.
pub(crate) fn walk(
    path: &std::path::Path,
    mut each: impl FnMut(&str, &sys::FILINFO),
) -> Option<()> {
    let folder = path.to_str()?.strip_prefix(MOUNT.to_str().ok()?)?;
    let path = CString::new(format!("{}:{folder}", DRIVE.get()?)).ok()?;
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
