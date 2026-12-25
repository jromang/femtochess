//! The firmware's own updates (#58): its version, its install, its confirmation
//! (`platform::Update`), and what the NVS keeps of them for the next start.
//!
//! The application downloads a new image to the card (`update/femtochess.bin`, its signed
//! manifest beside it), then [`BoardUpdate::install`] says in the NVS that the next start installs
//! it, and the application restarts the board. The install itself is the install mode's, early in
//! the next start (`install.rs`): the image read into the PSRAM, checked again, and written over
//! the application's partition by the flasher (`components/femtochess_flasher`).
//!
//! The rescue: every start that follows a crash (a panic, a watchdog) counts as a failed one, kept
//! in the NVS; a start that runs for a while ([`femtochess_app::CONFIRM_AFTER`], the application
//! then calls [`BoardUpdate::confirm`]) forgets them, and so does a start that follows a power-on or
//! a restart of the board's own. After two in a row a start leaves the card's content out; after
//! that one failed too, the install mode puts back the image that ran before the last install
//! (`update/previous.bin`). `femtochess_board_logic::start` decides.

use std::io;

use esp_idf_svc::sys::{
    esp_reset_reason, esp_reset_reason_t_ESP_RST_CPU_LOCKUP, esp_reset_reason_t_ESP_RST_INT_WDT,
    esp_reset_reason_t_ESP_RST_PANIC, esp_reset_reason_t_ESP_RST_SW,
    esp_reset_reason_t_ESP_RST_TASK_WDT, esp_reset_reason_t_ESP_RST_WDT,
};
use femtochess_board_logic::start::{Crash, LastReset};
use femtochess_platform::{Store, Update};
use femtochess_sdpack::Trusted;
use log::{info, warn};

use crate::nvs::NvsStore;

/// The firmware's version. Built for esp-emu, the update's test overrides it at build time
/// (`FEMTOCHESS_EMU_VERSION`, `tools/esp-emu/run.py --scenario update`): a firmware's package
/// version is never changed for a test.
#[cfg(feature = "emu")]
pub const VERSION: &str = match option_env!("FEMTOCHESS_EMU_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
#[cfg(not(feature = "emu"))]
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The keys whose releases are taken: the release key; built for esp-emu, the test key too.
#[cfg(feature = "emu")]
pub(crate) const TRUSTED: Trusted = Trusted::ReleaseAndTest;
#[cfg(not(feature = "emu"))]
pub(crate) const TRUSTED: Trusted = Trusted::Release;

/// The NVS's key (the store's namespace) of the install the next start makes: [`UPDATE`] or
/// [`PREVIOUS`].
pub(crate) const INSTALL_KEY: &str = "fw-install";
/// The downloaded image, `update/femtochess.bin`, checked against its signed manifest.
pub(crate) const UPDATE: &[u8] = b"update";
/// The image that ran before the last install, `update/previous.bin` (the rescue).
pub(crate) const PREVIOUS: &[u8] = b"previous";
/// The NVS's key of the starts that failed in a row (a number, in decimal).
pub(crate) const FAILED_STARTS_KEY: &str = "fw-bad-starts";
/// The NVS's key of why the last install did not happen, or why the board went back to the
/// previous firmware: for the application, once.
pub(crate) const NOTE_KEY: &str = "fw-note";

/// What the last reset was.
pub(crate) fn last_reset() -> LastReset {
    // SAFETY: a read of what ESP-IDF found at the start.
    #[expect(non_upper_case_globals, reason = "ESP-IDF's names")]
    match unsafe { esp_reset_reason() } {
        esp_reset_reason_t_ESP_RST_PANIC | esp_reset_reason_t_ESP_RST_CPU_LOCKUP => {
            LastReset::Crash(Crash::Error)
        }
        esp_reset_reason_t_ESP_RST_INT_WDT
        | esp_reset_reason_t_ESP_RST_TASK_WDT
        | esp_reset_reason_t_ESP_RST_WDT => LastReset::Crash(Crash::Frozen),
        esp_reset_reason_t_ESP_RST_SW => LastReset::Restart,
        _ => LastReset::Other,
    }
}

/// The starts that failed in a row, as the NVS keeps them.
pub(crate) fn failed_starts(store: &NvsStore) -> u32 {
    store
        .get(FAILED_STARTS_KEY)
        .and_then(|bytes| String::from_utf8(bytes).ok()?.parse().ok())
        .unwrap_or(0)
}

/// Keeps `count` failed starts (none: the key removed).
pub(crate) fn set_failed_starts(store: &mut NvsStore, count: u32) -> io::Result<()> {
    if count == 0 {
        store.remove(FAILED_STARTS_KEY)
    } else {
        store.set(FAILED_STARTS_KEY, count.to_string().as_bytes())
    }
}

/// The firmware of this build, its updates kept in the NVS.
pub(crate) struct BoardUpdate {
    store: NvsStore,
}

impl BoardUpdate {
    pub(crate) fn new(store: NvsStore) -> BoardUpdate {
        BoardUpdate { store }
    }
}

impl Update for BoardUpdate {
    fn version(&self) -> String {
        VERSION.to_string()
    }

    /// Says that the next start installs `image` (the downloaded one, its manifest beside it):
    /// the install mode reads and checks it then (`install.rs`).
    fn install(&mut self, image: &str) -> io::Result<()> {
        if image != femtochess_update::FIRMWARE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{image}: only {} is installed", femtochess_update::FIRMWARE),
            ));
        }
        self.store.set(INSTALL_KEY, UPDATE)?;
        info!("update: {image} installs at the next start");
        Ok(())
    }

    /// This start went well: its failed starts before it forgotten, and what the last install
    /// left to say if it was not said. The install asked of the next start stays (the player may
    /// just have said yes to it).
    fn confirm(&mut self) -> io::Result<()> {
        let failed = failed_starts(&self.store);
        if failed > 0 {
            set_failed_starts(&mut self.store, 0)?;
            info!("update: this start runs: the {failed} failed start(s) before it forgotten");
        }
        if self.store.get(NOTE_KEY).is_some() {
            self.store.remove(NOTE_KEY)?;
        }
        Ok(())
    }

    fn failed_install(&mut self) -> Option<String> {
        let note = String::from_utf8_lossy(&self.store.get(NOTE_KEY)?).into_owned();
        if let Err(e) = self.store.remove(NOTE_KEY) {
            warn!("update: the install's note not removed: {e}");
        }
        Some(note)
    }
}
