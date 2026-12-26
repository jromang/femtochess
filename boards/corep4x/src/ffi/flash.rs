//! What reads and writes the flash: the application's partition, the flasher
//! (`components/femtochess_flasher`), the NVS's values.

use std::ffi::CStr;

use esp_idf_svc::handle::RawHandle;
use esp_idf_svc::nvs::{EspNvs, NvsDefault};
use esp_idf_svc::sys::{
    ESP_ERR_INVALID_SIZE, EspError, esp, esp_err_t, esp_partition_find_first, esp_partition_read,
    esp_partition_subtype_t_ESP_PARTITION_SUBTYPE_APP_FACTORY, esp_partition_t,
    esp_partition_type_t_ESP_PARTITION_TYPE_APP, nvs_commit, nvs_set_blob,
};
use femtochess_board_logic::frame::Area;
use femtochess_ui::platform::Rgb565Pixel;

use super::lcd::Frame;

/// The flasher's job (`components/femtochess_flasher/flasher.h`, `fc_flasher_job_t`).
#[repr(C)]
struct Job {
    image: *const u8,
    size: u32,
    sha256: [u8; 32],
    offset: u32,
    partition_size: u32,
    frame: *mut u16,
    full: *const u16,
    width: u32,
    height: u32,
    bar_x0: u32,
    bar_x1: u32,
    bar_y0: u32,
    bar_y1: u32,
    bar_reversed: bool,
}

unsafe extern "C" {
    /// Returns only when it refused the job, before writing anything.
    fn fc_flasher_install(job: *const Job) -> esp_err_t;
    /// Whether the bootloader would start the image on this chip (its chip id, the chip and
    /// eFuse block revisions it accepts): ESP-IDF's own checks.
    fn fc_flasher_check_image(image: *const u8, size: u32) -> esp_err_t;
}

/// The application's partition.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Factory {
    partition: &'static esp_partition_t,
}

impl Factory {
    pub(crate) fn find() -> Option<Factory> {
        // SAFETY: a look-up in the partition table, which ESP-IDF keeps for the firmware's life:
        // null, or an entry of it.
        let partition = unsafe {
            esp_partition_find_first(
                esp_partition_type_t_ESP_PARTITION_TYPE_APP,
                esp_partition_subtype_t_ESP_PARTITION_SUBTYPE_APP_FACTORY,
                std::ptr::null(),
            )
            .as_ref()
        };
        partition.map(|partition| Factory { partition })
    }

    pub(crate) fn size(&self) -> u32 {
        self.partition.size
    }

    /// Reads `buf.len()` bytes at `at` in the partition.
    pub(crate) fn read(&self, at: usize, buf: &mut [u8]) -> Result<(), EspError> {
        // SAFETY: a read of the partition into `buf`, valid for its length, by ESP-IDF's flash
        // driver (which checks the range against the partition).
        esp!(unsafe { esp_partition_read(self.partition, at, buf.as_mut_ptr().cast(), buf.len()) })
    }
}

/// Whether this chip's bootloader would start `image`.
pub(crate) fn check_image(image: &[u8]) -> Result<(), EspError> {
    // SAFETY: the image, whole, alive across the call, which only reads it, and not beyond its
    // size.
    esp!(unsafe { fc_flasher_check_image(image.as_ptr(), image.len() as u32) })
}

/// The screen that the flasher keeps on the panel.
#[derive(Debug)]
pub(crate) struct Screen {
    /// What the panel shows, its progress bar empty.
    pub shown: Frame,
    /// The same with its bar full, the same way up, for the flasher to copy from.
    pub full: Vec<Rgb565Pixel>,
    pub width: u32,
    pub height: u32,
    /// Where the two differ; empty without a bar.
    pub bar: Area,
    /// The bar fills from its last column to its first: the panel is mounted upside down.
    pub reversed: bool,
}

/// Writes `image`, whose SHA-256 is `sha256`, over `factory` with nothing else running, then
/// restarts the chip. The flasher copies whole words: `image` has room for its last one. Returns
/// only when it is refused, before writing anything: why.
pub(crate) fn install(
    factory: Factory,
    image: &Vec<u8>,
    sha256: [u8; 32],
    screen: Option<&Screen>,
) -> esp_err_t {
    if image.capacity() < image.len().next_multiple_of(4) {
        return ESP_ERR_INVALID_SIZE;
    }
    let job = Job {
        image: image.as_ptr(),
        size: image.len() as u32,
        sha256,
        offset: factory.partition.address,
        partition_size: factory.partition.size,
        frame: screen.map_or(std::ptr::null_mut(), |s| s.shown.pixels().cast()),
        full: screen.map_or(std::ptr::null(), |s| s.full.as_ptr().cast()),
        width: screen.map_or(0, |s| s.width),
        height: screen.map_or(0, |s| s.height),
        bar_x0: screen.map_or(0, |s| s.bar.columns.start),
        bar_x1: screen.map_or(0, |s| s.bar.columns.end),
        bar_y0: screen.map_or(0, |s| s.bar.rows.start),
        bar_y1: screen.map_or(0, |s| s.bar.rows.end),
        bar_reversed: screen.is_some_and(|s| s.reversed),
    };
    // SAFETY: the job's image and frames are borrowed for the call, which does not return once it
    // writes: they are alive until the chip restarts. The flasher reads them (the image up to a
    // whole word, which its allocation has: above), and writes only the
    // frame shown and the factory partition, which it checks against the partition table; it
    // checks that the image and the frames are in PSRAM and that this thread's stack is in
    // internal RAM.
    unsafe { fc_flasher_install(&raw const job) }
}

/// Writes `value` whole or not at all: the NVS keeps the old value until the new one is
/// written (`EspNvs::set_blob` erases it first, which a power cut must not catch).
pub(crate) fn set_value(
    namespace: &EspNvs<NvsDefault>,
    key: &CStr,
    value: &[u8],
) -> Result<(), EspError> {
    let handle = namespace.handle();
    // SAFETY: `handle` is the namespace's, open as long as it is; `key` is a zero-ended
    // string and `value` a slice, both alive across the call, which only reads them.
    esp!(unsafe { nvs_set_blob(handle, key.as_ptr(), value.as_ptr().cast(), value.len()) })?;
    // SAFETY: as above; the commit only uses the handle.
    esp!(unsafe { nvs_commit(handle) })
}
