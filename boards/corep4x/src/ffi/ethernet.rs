//! The Ethernet port, through `components/femtochess_net/ethernet.c`, and the station's interface.

use std::net::Ipv4Addr;

use esp_idf_svc::sys::{self, EspError, esp, esp_eth_handle_t};

unsafe extern "C" {
    fn fc_ethernet_start(driver: *mut esp_eth_handle_t) -> i32;
    fn fc_ethernet_ip() -> u32;
}

/// The started port's driver, for the emulator's test to unplug it.
#[cfg(feature = "emu-ethernet")]
static DRIVER: std::sync::atomic::AtomicPtr<std::ffi::c_void> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

/// Starts the port, once, on the event loop and the network interfaces that Wi-Fi shares.
pub(crate) fn start() -> Result<(), EspError> {
    let mut driver = std::ptr::null_mut();
    // SAFETY: a writable handle slot. The network's stack and the default event loop are there
    // (`net.rs` starts them first); without them, or a second time, ESP-IDF's calls fail and the
    // shim undoes what it did.
    let code = unsafe { fc_ethernet_start(&raw mut driver) };
    #[cfg(feature = "emu-ethernet")]
    DRIVER.store(driver, std::sync::atomic::Ordering::Release);
    EspError::convert(code)
}

/// Its address, while it has one.
pub(crate) fn address() -> Option<Ipv4Addr> {
    // SAFETY: returns a copy in network byte order, zero until DHCP succeeds.
    let ip = unsafe { fc_ethernet_ip() };
    (ip != 0).then(|| Ipv4Addr::from(ip.to_ne_bytes()))
}

/// The Wi-Fi station's address, while its interface is up and has one.
pub(crate) fn station_address() -> Option<Ipv4Addr> {
    let mut info = sys::esp_netif_ip_info_t::default();
    // SAFETY: a look-up by a static key: null, or the station's interface, which lives until the
    // reboot once installed; `info` outlives the calls.
    unsafe {
        let netif = sys::esp_netif_get_handle_from_ifkey(c"WIFI_STA_DEF".as_ptr());
        if netif.is_null() || !sys::esp_netif_is_netif_up(netif) {
            return None;
        }
        esp!(sys::esp_netif_get_ip_info(netif, &raw mut info)).ok()?;
    }
    let ip = Ipv4Addr::from(info.ip.addr.to_ne_bytes());
    (!ip.is_unspecified()).then_some(ip)
}

/// Stops the driver, as an unplugged cable would, or starts it again.
#[cfg(feature = "emu-ethernet")]
pub(crate) fn plug(plugged: bool) -> Result<(), EspError> {
    let driver = DRIVER.load(std::sync::atomic::Ordering::Acquire);
    // SAFETY: the installed driver, which lives until the reboot, or null, which ESP-IDF refuses.
    esp!(unsafe {
        if plugged {
            sys::esp_eth_start(driver)
        } else {
            sys::esp_eth_stop(driver)
        }
    })
}
