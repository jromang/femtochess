//! The local network ([`platform::LocalNetwork`]): TCP connections to the computers of the
//! network (std's, over lwIP, as on the PC), and the services they announce, found with
//! Espressif's mDNS (`espressif/mdns`, from Espressif's registry), as `sim/src/localnet.rs`
//! finds them with `mdns-sd`.
//!
//! mDNS announces the host and browses on ESP-IDF's predefined interfaces
//! (WIFI_STA_DEF, WIFI_AP_DEF and ETH_DEF). The UCI service belongs to the bridges.
//!
//! The listening sockets (the phone's set-up page and the captive DNS, `femtochess_wifi`; the
//! Lichess sign-in's return page, `femtochess_lichess::signin`) are std's too, opened by the
//! application itself: nothing of the board's.

use std::ffi::{CStr, CString, c_char};
use std::io;
use std::net::{Ipv4Addr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use esp_idf_svc::sys::{self, EspError, esp};
use femtochess_platform::{Connection, Found, LocalNetwork};

/// The most services one look keeps.
const MAX_FOUND: usize = 16;
/// How long a service's address may take when its answer did not carry it.
const ADDRESS_WAIT: Duration = Duration::from_secs(1);

/// Starts Espressif's mDNS (its task, its sockets on the network interfaces as they come up).
pub(crate) fn start_mdns() -> Result<(), EspError> {
    // SAFETY: called once, after ESP-IDF's network interfaces and default event loop exist.
    esp!(unsafe { sys::mdns_init() })?;
    // SAFETY: mDNS copies the NUL-terminated host name.
    esp!(unsafe { sys::mdns_hostname_set(c"femtochess".as_ptr()) })
}

/// TCP and mDNS on the board's networks.
#[derive(Debug)]
pub(crate) struct LocalNet {
    /// Whether mDNS started.
    pub mdns: bool,
}

unsafe extern "C" {
    fn fc_ethernet_ip() -> u32;
}

impl LocalNetwork for LocalNet {
    fn local_ip(&self) -> Option<std::net::IpAddr> {
        // Match the board's preference for Ethernet. The default route can
        // still point at an interface without a lease during Wi-Fi recovery.
        if let Some(ip) = self.ethernet_ip() {
            return Some(ip.into());
        }
        // Never advertise the setup AP or reuse a cached address from a down station.
        let mut info = sys::esp_netif_ip_info_t::default();
        // SAFETY: the installed station lives until reboot, and `info` outlives the calls.
        unsafe {
            let netif = sys::esp_netif_get_handle_from_ifkey(c"WIFI_STA_DEF".as_ptr());
            if netif.is_null() || !sys::esp_netif_is_netif_up(netif) {
                return None;
            }
            esp!(sys::esp_netif_get_ip_info(netif, &raw mut info)).ok()?;
        }
        let ip = Ipv4Addr::from(info.ip.addr.to_ne_bytes());
        (!ip.is_unspecified()).then_some(ip.into())
    }

    fn ethernet_ip(&self) -> Option<Ipv4Addr> {
        // SAFETY: returns a copy in network byte order, zero until DHCP succeeds.
        let ip = unsafe { fc_ethernet_ip() };
        (ip != 0).then(|| Ipv4Addr::from(ip.to_ne_bytes()))
    }

    fn connect(&self, host: &str, port: u16, timeout: Duration) -> io::Result<Box<dyn Connection>> {
        let address = (host, port)
            .to_socket_addrs()?
            .next()
            .ok_or_else(|| io::Error::other(format!("{host}: no address")))?;
        let stream = TcpStream::connect_timeout(&address, timeout)?;
        stream.set_nodelay(true)?;
        Ok(Box::new(stream))
    }

    fn browse(&self, service: &str, wait: Duration) -> Vec<Found> {
        if !self.mdns {
            return Vec::new();
        }
        // `_femtochess-uci._tcp`: the service's type and its protocol.
        let Some((kind, proto)) = service.rsplit_once('.') else {
            return Vec::new();
        };
        let (Ok(kind), Ok(proto)) = (CString::new(kind), CString::new(proto)) else {
            return Vec::new();
        };
        let mut results: *mut sys::mdns_result_t = std::ptr::null_mut();
        // SAFETY: mDNS's query, blocking this thread for `wait`; the strings live across it, and
        // it writes a list it allocated (or null) into `results`.
        let queried = esp!(unsafe {
            sys::mdns_query_ptr(
                kind.as_ptr(),
                proto.as_ptr(),
                wait.as_millis().try_into().unwrap_or(u32::MAX),
                MAX_FOUND,
                &raw mut results,
            )
        });
        if let Err(e) = queried {
            log::warn!("mDNS: looking for {service}: {e}");
        }
        let mut found: Vec<Found> = Vec::new();
        let mut at = results;
        while !at.is_null() {
            // SAFETY: a node of the list mDNS gave, alive until it is freed below.
            let result = unsafe { &*at };
            if let Some(service) = describe(result) {
                found.retain(|f| f.name != service.name);
                found.push(service);
            }
            at = result.next;
        }
        if !results.is_null() {
            // SAFETY: the list mDNS gave, freed once, not used after.
            unsafe { sys::mdns_query_results_free(results) };
        }
        found
    }
}

/// A service an answer describes: its instance's name, its IPv4 address (asked for when the
/// answer did not carry it), its port, its TXT record.
fn describe(result: &sys::mdns_result_t) -> Option<Found> {
    let name = text(result.instance_name)?;
    let mut address = None;
    let mut at = result.addr;
    while !at.is_null() && address.is_none() {
        // SAFETY: a node of the result's address list, alive as the result is.
        let entry = unsafe { &*at };
        if u32::from(entry.addr.type_) == sys::ESP_IPADDR_TYPE_V4 {
            // SAFETY: the address is an IPv4 one (its type), so the union holds `ip4`.
            let raw = unsafe { entry.addr.u_addr.ip4.addr };
            address = Some(Ipv4Addr::from(raw.to_le_bytes()));
        }
        at = entry.next;
    }
    if address.is_none() {
        address = text(result.hostname).and_then(|host| query_address(&host));
    }
    let mut txt = Vec::new();
    let records = if result.txt.is_null() || result.txt_value_len.is_null() {
        0
    } else {
        result.txt_count
    };
    for i in 0..records {
        // SAFETY: `txt` and `txt_value_len` hold `txt_count` entries.
        let (item, len) = unsafe { (&*result.txt.add(i), *result.txt_value_len.add(i)) };
        let Some(key) = text(item.key) else {
            continue;
        };
        let value = if item.value.is_null() {
            String::new()
        } else {
            // SAFETY: the value holds `len` bytes.
            let bytes = unsafe { std::slice::from_raw_parts(item.value.cast::<u8>(), len.into()) };
            String::from_utf8_lossy(bytes).into_owned()
        };
        txt.push((key, value));
    }
    Some(Found {
        name,
        host: address?.to_string(),
        port: result.port,
        txt,
    })
}

/// `host`'s IPv4 address, asked over mDNS (`host` without `.local`).
fn query_address(host: &str) -> Option<Ipv4Addr> {
    let host = CString::new(host).ok()?;
    let mut address = sys::esp_ip4_addr_t::default();
    // SAFETY: mDNS's query, blocking up to its timeout; `host` lives across it, which writes
    // `address`.
    esp!(unsafe {
        sys::mdns_query_a(
            host.as_ptr(),
            ADDRESS_WAIT.as_millis() as u32,
            &raw mut address,
        )
    })
    .ok()?;
    Some(Ipv4Addr::from(address.addr.to_le_bytes()))
}

/// A string of mDNS's (UTF-8 or not), `None` when absent.
fn text(chars: *const c_char) -> Option<String> {
    if chars.is_null() {
        return None;
    }
    // SAFETY: mDNS's strings are zero-ended, alive as their result is.
    Some(
        unsafe { CStr::from_ptr(chars) }
            .to_string_lossy()
            .into_owned(),
    )
}
