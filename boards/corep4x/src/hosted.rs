//! The C6 module (M5Stack's Stamp-AddOn C6, an ESP32-C6-MINI-1 running Espressif's ESP-Hosted
//! firmware) on SDIO slot 1: the Wi-Fi radio, and Bluetooth LE's later (#51). Through
//! [`crate::ffi::hosted`]: the module reset as M5Stack's factory firmware resets it, the link
//! brought up, and the versions of both sides.
//!
//! ESP-Hosted checks the versions itself when the module first speaks (its `compare_fw_version`:
//! major and minor must match, else it warns that RPCs may time out, or that the host should be
//! updated); [`Versions::verdict`] says the same in the bring-up's log.

use esp_idf_svc::sys::EspError;
use femtochess_board_logic::hosted::Versions;

pub(crate) use crate::ffi::hosted::reset;
use crate::ffi::hosted::{self as module, Chip, Firmware};

/// Brings the link up and asks the module for its version: the link is up when it answers.
pub(crate) fn connect() -> Result<Versions, EspError> {
    if let Err(e) = module::connect() {
        log::warn!("ESP-Hosted: connecting: {e}");
    }
    let version = module::module_version()?;
    Ok(Versions {
        host: module::host_version(),
        module: version,
        chip: chip(),
        firmware: firmware(),
    })
}

/// The module's chip, `esp32c6 (chip id 13)`: its firmware may not know the request.
fn chip() -> Option<String> {
    let Chip { name, id } = module::module_chip()
        .inspect_err(|e| log::debug!("ESP-Hosted: the module's chip: {e}"))
        .ok()?;
    Some(format!("{name} (chip id {id})"))
}

/// The module's firmware: `"<project>" <version>, ESP-IDF <version>, built <date> <time>`. It may
/// not know the request.
fn firmware() -> Option<String> {
    let Firmware {
        project,
        version,
        idf,
        built,
    } = module::module_firmware()
        .inspect_err(|e| log::debug!("ESP-Hosted: the module's firmware: {e}"))
        .ok()?;
    Some(format!(
        "\"{project}\" {version}, ESP-IDF {idf}, built {built}"
    ))
}
