//! ESP-IDF's Wi-Fi API, which `esp_wifi_remote` forwards to the C6 module. Each call fails while
//! the driver is not initialised (`wifi.rs` makes it, with `esp-idf-svc`).

use std::sync::atomic::{AtomicBool, Ordering};

use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::sys::{self, EspError, esp, wifi_config_t};

/// The marker that the Wi-Fi driver takes: on the CoreP4X, for the C6 module. Once.
pub(crate) fn take_modem() -> Result<Modem<'static>, EspError> {
    static TAKEN: AtomicBool = AtomicBool::new(false);
    if TAKEN.swap(true, Ordering::AcqRel) {
        return Err(EspError::from_infallible::<{ sys::ESP_ERR_INVALID_STATE }>());
    }
    // SAFETY: the modem is a marker for the Wi-Fi driver, given once (above) and taken nowhere else
    // (the firmware never takes the peripherals).
    Ok(unsafe { Modem::steal() })
}

/// Whether an access point is open beside the station, which is always there (it scans).
pub(crate) fn set_access_point_on(on: bool) -> Result<(), EspError> {
    let mode = if on {
        sys::wifi_mode_t_WIFI_MODE_APSTA
    } else {
        sys::wifi_mode_t_WIFI_MODE_STA
    };
    // SAFETY: takes a value alone.
    esp!(unsafe { sys::esp_wifi_set_mode(mode) })
}

/// Configures the access point: only while the mode has one.
pub(crate) fn configure_access_point(config: sys::wifi_ap_config_t) -> Result<(), EspError> {
    let mut raw = wifi_config_t { ap: config };
    // SAFETY: `raw` is an access point's configuration and lives across the call, which copies it.
    esp!(unsafe { sys::esp_wifi_set_config(sys::wifi_interface_t_WIFI_IF_AP, &raw mut raw) })
}

/// Configures the station: the network that [`connect`] joins.
pub(crate) fn configure_station(config: sys::wifi_sta_config_t) -> Result<(), EspError> {
    let mut raw = wifi_config_t { sta: config };
    // SAFETY: `raw` is a station configuration and lives across the call, which copies it.
    esp!(unsafe { sys::esp_wifi_set_config(sys::wifi_interface_t_WIFI_IF_STA, &raw mut raw) })
}

/// The station's configuration, as the module has it.
#[cfg(feature = "emu-ethernet")]
pub(crate) fn station_config() -> Result<sys::wifi_sta_config_t, EspError> {
    let mut raw = wifi_config_t {
        sta: sys::wifi_sta_config_t::default(),
    };
    // SAFETY: ESP-IDF fills the station member on success, which is then read.
    unsafe {
        esp!(sys::esp_wifi_get_config(
            sys::wifi_interface_t_WIFI_IF_STA,
            &raw mut raw
        ))?;
        Ok(raw.sta)
    }
}

pub(crate) fn connect() -> Result<(), EspError> {
    // SAFETY: a request without arguments.
    esp!(unsafe { sys::esp_wifi_connect() })
}

pub(crate) fn disconnect() -> Result<(), EspError> {
    // SAFETY: a request without arguments.
    esp!(unsafe { sys::esp_wifi_disconnect() })
}

/// The station's MAC address, the module's.
pub(crate) fn station_mac() -> Result<[u8; 6], EspError> {
    let mut mac = [0u8; 6];
    // SAFETY: it writes the 6 bytes of `mac`.
    esp!(unsafe { sys::esp_wifi_get_mac(sys::wifi_interface_t_WIFI_IF_STA, mac.as_mut_ptr()) })?;
    Ok(mac)
}

/// The network that the station is on; an error when it is on none.
pub(crate) fn station_network() -> Result<sys::wifi_ap_record_t, EspError> {
    let mut record = sys::wifi_ap_record_t::default();
    // SAFETY: ESP-IDF fills `record` when the station is joined; an error otherwise.
    esp!(unsafe { sys::esp_wifi_sta_get_ap_info(&raw mut record) })?;
    Ok(record)
}

/// One scan of every channel, waiting for its end: the access points found.
pub(crate) fn scan() -> Result<Vec<sys::wifi_ap_record_t>, EspError> {
    let config = sys::wifi_scan_config_t::default();
    // SAFETY: `config` lives across the blocking call.
    esp!(unsafe { sys::esp_wifi_scan_start(&raw const config, true) })?;
    let mut count: u16 = 0;
    // SAFETY: ESP-IDF writes the number of access points found.
    esp!(unsafe { sys::esp_wifi_scan_get_ap_num(&raw mut count) })?;
    let mut records = vec![sys::wifi_ap_record_t::default(); usize::from(count)];
    let mut fetched = count;
    // SAFETY: `records` holds `fetched` entries; ESP-IDF writes at most that many and says how
    // many it wrote (and frees its own list).
    esp!(unsafe { sys::esp_wifi_scan_get_ap_records(&raw mut fetched, records.as_mut_ptr()) })?;
    records.truncate(usize::from(fetched));
    Ok(records)
}

/// Has SNTP ask for the time now, rather than at its next try.
pub(crate) fn restart_sntp() {
    // SAFETY: lwIP's SNTP restart, queued to its own thread; false when SNTP is off.
    unsafe { sys::sntp_restart() };
}
