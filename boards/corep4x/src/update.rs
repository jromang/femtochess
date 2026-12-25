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
use femtochess_board_logic::install::{self, Image};
use femtochess_board_logic::start::{Crash, LastReset};
use femtochess_platform::{NewImage, Store, Update};
use femtochess_sdpack::{Trusted, Version};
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

/// The NVS's key (the store's namespace) of the install the next start makes: the version and the
/// SHA-256 of the image asked for (`femtochess_board_logic::install::request`).
pub(crate) const INSTALL_KEY: &str = "fw-install";
/// The NVS's key of the image that ran before the last install, `update/previous.bin`: the only one
/// the rescue puts back (`femtochess_board_logic::install::Previous`).
pub(crate) const PREVIOUS_KEY: &str = "fw-previous";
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

    /// Says that the next start installs `image` (the downloaded one, its manifest beside it) and no
    /// other: the install mode reads and checks it then (`install.rs`).
    fn install(&mut self, image: &NewImage<'_>) -> io::Result<()> {
        let invalid = |why| io::Error::new(io::ErrorKind::InvalidInput, why);
        let path = image.path;
        if path != femtochess_update::FIRMWARE {
            let only = femtochess_update::FIRMWARE;
            return Err(invalid(format!("{path}: only {only} is installed")));
        }
        let image = Image {
            version: Version::parse(image.version).map_err(|e| invalid(e.to_string()))?,
            sha256: image.sha256.to_owned(),
        };
        self.store
            .set(INSTALL_KEY, install::request(&image).as_bytes())?;
        info!("update: {path} installs at the next start: {image}");
        Ok(())
    }

    /// This start went well: its failed starts before it forgotten, and what the last install
    /// left to say if it was not said; what the card has to go back to is the flash's to know from
    /// now on. The install asked of the next start stays (the player may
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
        crate::install::adopt_previous(&mut self.store)?;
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
