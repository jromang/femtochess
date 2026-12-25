//! The C6 module (M5Stack's Stamp-AddOn C6, an ESP32-C6-MINI-1 running Espressif's ESP-Hosted
//! firmware) on SDIO slot 1: the Wi-Fi radio, and Bluetooth LE's later (#51). Through our C
//! interface to ESP-Hosted, `components/femtochess_net/shim.c`: the module reset as M5Stack's
//! factory firmware resets it, the link brought up, and the versions of both sides.
//!
//! ESP-Hosted checks the versions itself when the module first speaks (its `compare_fw_version`:
//! major and minor must match, else it warns that RPCs may time out, or that the host should be
//! updated); [`Versions::verdict`] says the same in the bring-up's log.

use std::fmt;

use esp_idf_svc::sys::EspError;

mod ffi {
    use std::ffi::{c_char, c_int};

    use esp_idf_svc::sys::esp_err_t;

    // `components/femtochess_net/shim.c`.
    unsafe extern "C" {
        pub(super) fn fc_hosted_reset(pin: *mut c_int) -> esp_err_t;
        pub(super) fn fc_hosted_connect() -> esp_err_t;
        pub(super) fn fc_hosted_host_version(major: *mut u32, minor: *mut u32, patch: *mut u32);
        pub(super) fn fc_hosted_module_version(
            major: *mut u32,
            minor: *mut u32,
            patch: *mut u32,
        ) -> esp_err_t;
        pub(super) fn fc_hosted_module_chip(
            chip_id: *mut u32,
            name: *mut c_char,
            len: usize,
        ) -> esp_err_t;
        pub(super) fn fc_hosted_module_app(
            project: *mut c_char,
            version: *mut c_char,
            idf: *mut c_char,
            built: *mut c_char,
        ) -> esp_err_t;
    }
}

/// The length of the shim's strings (`FC_HOSTED_TEXT`).
const TEXT: usize = 40;

/// Resets the module as the factory firmware does (`esp_hosted_manual_reset()`): its reset line
/// low 100 ms, then 1.3 s for it to start. The line's GPIO.
pub(crate) fn reset() -> Result<i32, EspError> {
    let mut pin = -1;
    // SAFETY: the shim writes the pin; ESP-Hosted's configuration is set (by its constructor,
    // before `main`), and nothing else drives the reset line meanwhile.
    EspError::convert(unsafe { ffi::fc_hosted_reset(&raw mut pin) })?;
    Ok(pin)
}

/// An ESP-Hosted version.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Version(pub u32, pub u32, pub u32);

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Both sides' versions, and what the module says of itself.
#[derive(Clone, Debug)]
pub(crate) struct Versions {
    pub host: Version,
    pub module: Version,
    /// The module's chip, as ESP-IDF names targets (`esp32c6`), when its firmware tells.
    pub chip: Option<String>,
    /// Its firmware's project, version, ESP-IDF and build date, when it tells.
    pub firmware: Option<String>,
}

impl Versions {
    /// Whether both sides speak the same ESP-Hosted, as ESP-Hosted itself judges it: the same
    /// major and minor versions.
    pub(crate) fn compatible(&self) -> bool {
        (self.host.0, self.host.1) == (self.module.0, self.module.1)
    }

    /// ESP-Hosted's verdict, for the log.
    pub(crate) fn verdict(&self) -> &'static str {
        if self.compatible() {
            "compatible (the same major and minor versions)"
        } else if self.host > self.module {
            "MISMATCH: the module's firmware is older, ESP-Hosted asks for it to be updated \
             (requests may time out)"
        } else {
            "MISMATCH: the module's firmware is newer, ESP-Hosted asks for the host's to be \
             updated"
        }
    }
}

impl fmt::Display for Versions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ESP-Hosted {} here, {} on the module",
            self.host, self.module
        )?;
        let about: Vec<&str> = [self.chip.as_deref(), self.firmware.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        if !about.is_empty() {
            write!(f, " ({})", about.join(", "))?;
        }
        write!(f, ": {}", self.verdict())
    }
}

/// The host's ESP-Hosted, the one built in.
pub(crate) fn host_version() -> Version {
    let (mut major, mut minor, mut patch) = (0, 0, 0);
    // SAFETY: the shim writes the three numbers.
    unsafe { ffi::fc_hosted_host_version(&raw mut major, &raw mut minor, &raw mut patch) };
    Version(major, minor, patch)
}

/// Brings the link up (ESP-Hosted waits for the module: its SDIO card initialised, reset if it
/// does not answer, then its first event; 20 s at most) and asks the module for its version:
/// the link is up when it answers.
pub(crate) fn connect() -> Result<Versions, EspError> {
    // SAFETY: a call into ESP-Hosted, initialised by its constructor; it blocks this thread only.
    let code = unsafe { ffi::fc_hosted_connect() };
    if let Err(e) = EspError::convert(code) {
        log::warn!("ESP-Hosted: connecting: {e}");
    }
    let (mut major, mut minor, mut patch) = (0, 0, 0);
    // SAFETY: the shim writes the three numbers when the module answers.
    EspError::convert(unsafe {
        ffi::fc_hosted_module_version(&raw mut major, &raw mut minor, &raw mut patch)
    })?;
    Ok(Versions {
        host: host_version(),
        module: Version(major, minor, patch),
        chip: chip(),
        firmware: firmware(),
    })
}

/// The module's chip, `esp32c6 (chip id 13)`.
fn chip() -> Option<String> {
    let mut id = 0;
    let mut name = [0u8; TEXT];
    // SAFETY: the shim writes the id and at most `name.len() - 1` bytes of the name, zero-ended.
    let code =
        unsafe { ffi::fc_hosted_module_chip(&raw mut id, name.as_mut_ptr().cast(), name.len()) };
    EspError::convert(code).ok()?;
    Some(format!("{} (chip id {id})", text(&name)))
}

/// The module's firmware: `"<project>" <version>, ESP-IDF <version>, built <date> <time>`.
fn firmware() -> Option<String> {
    let mut project = [0u8; TEXT];
    let mut version = [0u8; TEXT];
    let mut idf = [0u8; TEXT];
    let mut built = [0u8; TEXT];
    // SAFETY: the shim writes each string, zero-ended, within `TEXT` bytes.
    let code = unsafe {
        ffi::fc_hosted_module_app(
            project.as_mut_ptr().cast(),
            version.as_mut_ptr().cast(),
            idf.as_mut_ptr().cast(),
            built.as_mut_ptr().cast(),
        )
    };
    EspError::convert(code).ok()?;
    Some(format!(
        "\"{}\" {}, ESP-IDF {}, built {}",
        text(&project),
        text(&version),
        text(&idf),
        text(&built)
    ))
}

/// A zero-ended C string of the shim's.
fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}
