//! ESP-Hosted, the link to the C6 module, through `components/femtochess_net/shim.c`.

use std::ffi::{c_char, c_int};

use esp_idf_svc::sys::{EspError, esp_err_t};
use femtochess_board_logic::hosted::Version;
use femtochess_board_logic::text::zero_ended;

unsafe extern "C" {
    fn fc_hosted_reset(pin: *mut c_int) -> esp_err_t;
    fn fc_hosted_connect() -> esp_err_t;
    fn fc_hosted_host_version(major: *mut u32, minor: *mut u32, patch: *mut u32);
    fn fc_hosted_module_version(major: *mut u32, minor: *mut u32, patch: *mut u32) -> esp_err_t;
    fn fc_hosted_module_chip(chip_id: *mut u32, name: *mut c_char, len: usize) -> esp_err_t;
    fn fc_hosted_module_app(
        project: *mut c_char,
        version: *mut c_char,
        idf: *mut c_char,
        built: *mut c_char,
    ) -> esp_err_t;
}

/// The length of the shim's strings (`FC_HOSTED_TEXT`).
const TEXT: usize = 40;

/// Resets the module as the factory firmware does (`esp_hosted_manual_reset()`): its reset line
/// low 100 ms, then 1.3 s for it to start. The line's GPIO.
pub(crate) fn reset() -> Result<i32, EspError> {
    let mut pin = -1;
    // SAFETY: the shim writes the pin; ESP-Hosted's configuration is set (by its constructor,
    // before `main`), and nothing else drives the reset line meanwhile.
    EspError::convert(unsafe { fc_hosted_reset(&raw mut pin) })?;
    Ok(pin)
}

/// Brings the link up (ESP-Hosted waits for the module: its SDIO card initialised, reset if it
/// does not answer, then its first event; 20 s at most). Whether it is up, the module tells by its
/// answers.
pub(crate) fn connect() -> Result<(), EspError> {
    // SAFETY: a call into ESP-Hosted, initialised by its constructor; it blocks this thread only.
    EspError::convert(unsafe { fc_hosted_connect() })
}

/// The host's ESP-Hosted, the one built in.
pub(crate) fn host_version() -> Version {
    let (mut major, mut minor, mut patch) = (0, 0, 0);
    // SAFETY: the shim writes the three numbers.
    unsafe { fc_hosted_host_version(&raw mut major, &raw mut minor, &raw mut patch) };
    Version(major, minor, patch)
}

/// The module's ESP-Hosted, when it answers.
pub(crate) fn module_version() -> Result<Version, EspError> {
    let (mut major, mut minor, mut patch) = (0, 0, 0);
    // SAFETY: the shim writes the three numbers when the module answers.
    EspError::convert(unsafe {
        fc_hosted_module_version(&raw mut major, &raw mut minor, &raw mut patch)
    })?;
    Ok(Version(major, minor, patch))
}

/// A chip, as ESP-IDF names targets (`esp32c6`), and its id.
#[derive(Clone, Debug)]
pub(crate) struct Chip {
    pub name: String,
    pub id: u32,
}

/// The module's chip.
pub(crate) fn module_chip() -> Result<Chip, EspError> {
    let mut id = 0;
    let mut name = [0u8; TEXT];
    // SAFETY: the shim writes the id and at most `name.len() - 1` bytes of the name, zero-ended.
    let code = unsafe { fc_hosted_module_chip(&raw mut id, name.as_mut_ptr().cast(), name.len()) };
    EspError::convert(code)?;
    let name = zero_ended(&name);
    Ok(Chip { name, id })
}

/// The module's firmware: its project, its version, its ESP-IDF, its build's date and time.
#[derive(Clone, Debug)]
pub(crate) struct Firmware {
    pub project: String,
    pub version: String,
    pub idf: String,
    pub built: String,
}

pub(crate) fn module_firmware() -> Result<Firmware, EspError> {
    let mut project = [0u8; TEXT];
    let mut version = [0u8; TEXT];
    let mut idf = [0u8; TEXT];
    let mut built = [0u8; TEXT];
    // SAFETY: the shim writes each string, zero-ended, within `TEXT` bytes.
    let code = unsafe {
        fc_hosted_module_app(
            project.as_mut_ptr().cast(),
            version.as_mut_ptr().cast(),
            idf.as_mut_ptr().cast(),
            built.as_mut_ptr().cast(),
        )
    };
    EspError::convert(code)?;
    Ok(Firmware {
        project: zero_ended(&project),
        version: zero_ended(&version),
        idf: zero_ended(&idf),
        built: zero_ended(&built),
    })
}
