//! What goes through the flash's driver: the application's partition, the flasher
//! (`components/femtochess_flasher`), the NVS.
//!
//! The driver turns the caches off, to read as to write, and a stack in PSRAM goes with them: ESP-IDF
//! ends the firmware on such a thread. Each function here asks for an [`Access`], which only a
//! thread whose stack is in internal RAM gets.

use std::ffi::CStr;
use std::fmt;
use std::marker::PhantomData;

use esp_idf_svc::handle::RawHandle;
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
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
    /// ESP-IDF's own check (`esp_memory_utils.h`), before it turns the caches off.
    fn esp_task_stack_is_sane_cache_disabled() -> bool;
}

/// The running thread may use the flash's driver: it stays on that thread.
#[derive(Debug)]
pub(crate) struct Access(PhantomData<*const ()>);

/// The running thread's stack is in PSRAM.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StackInPsram;

impl fmt::Display for StackInPsram {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("?");
        write!(
            f,
            "the thread {name} has its stack in PSRAM: no access to the flash"
        )
    }
}

impl std::error::Error for StackInPsram {}

impl Access {
    pub(crate) fn here() -> Result<Access, StackInPsram> {
        // SAFETY: a look at the calling task's stack pointer.
        if unsafe { esp_task_stack_is_sane_cache_disabled() } {
            Ok(Access(PhantomData))
        } else {
            Err(StackInPsram)
        }
    }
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
    pub(crate) fn read(&self, _: &Access, at: usize, buf: &mut [u8]) -> Result<(), EspError> {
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
    _: &Access,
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
    // checks that the image and the frames are in PSRAM. This thread's stack is in internal RAM
    // (`Access`).
    unsafe { fc_flasher_install(&raw const job) }
}

/// A namespace of the NVS, opened for reading and writing.
pub(crate) struct Namespace(EspNvs<NvsDefault>);

impl Namespace {
    /// Opens the namespace `name`, made if it is not there.
    pub(crate) fn open(
        _: &Access,
        partition: EspDefaultNvsPartition,
        name: &str,
    ) -> Result<Namespace, EspError> {
        EspNvs::new(partition, name, true).map(Namespace)
    }

    pub(crate) fn get(&self, _: &Access, key: &str) -> Result<Option<Vec<u8>>, EspError> {
        let Some(len) = self.0.blob_len(key)? else {
            return Ok(None);
        };
        let mut value = vec![0; len];
        let read = self.0.get_blob(key, &mut value)?.map(<[u8]>::len);
        Ok(read.map(|read| {
            value.truncate(read);
            value
        }))
    }

    /// Writes `value` whole or not at all: the NVS keeps the old value until the new one is
    /// written (`EspNvs::set_blob` erases it first, which a power cut must not catch).
    pub(crate) fn set(&mut self, _: &Access, key: &CStr, value: &[u8]) -> Result<(), EspError> {
        let handle = self.0.handle();
        // SAFETY: `handle` is the namespace's, open as long as it is; `key` is a zero-ended
        // string and `value` a slice, both alive across the call, which only reads them.
        esp!(unsafe { nvs_set_blob(handle, key.as_ptr(), value.as_ptr().cast(), value.len()) })?;
        // SAFETY: as above; the commit only uses the handle.
        esp!(unsafe { nvs_commit(handle) })
    }

    pub(crate) fn remove(&mut self, _: &Access, key: &str) -> Result<(), EspError> {
        self.0.remove(key).map(|_| ())
    }
}
