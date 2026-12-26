//! Espressif's mDNS (`espressif/mdns`).

use std::ffi::{CStr, c_char};
use std::net::Ipv4Addr;
use std::time::Duration;

use esp_idf_svc::sys::{self, EspError, esp};

/// Starts it (its task, its sockets on the network interfaces as they come up), once, the
/// interfaces' stack and the default event loop there, and announces `hostname`.
pub(crate) fn start(hostname: &CStr) -> Result<(), EspError> {
    // SAFETY: without its event loop, mDNS fails and frees what it took.
    esp!(unsafe { sys::mdns_init() })?;
    // SAFETY: mDNS copies the NUL-terminated host name.
    esp!(unsafe { sys::mdns_hostname_set(hostname.as_ptr()) })
}

/// A service that an answer describes; what it does not tell is `None`.
#[derive(Clone, Debug)]
pub(crate) struct Service {
    pub instance: Option<String>,
    /// Its host's name, without `.local`.
    pub hostname: Option<String>,
    pub address: Option<Ipv4Addr>,
    pub port: u16,
    /// Its TXT record.
    pub txt: Vec<(String, String)>,
}

/// Asks for the services of type `kind` over `proto`, for `wait`: `most` at most. mDNS started.
pub(crate) fn query(
    kind: &CStr,
    proto: &CStr,
    wait: Duration,
    most: usize,
) -> Result<Vec<Service>, EspError> {
    let mut results: *mut sys::mdns_result_t = std::ptr::null_mut();
    // SAFETY: mDNS's query, blocking this thread for `wait`; the strings live across it, and
    // it writes a list it allocated (or null) into `results`. Not started, it fails.
    let queried = esp!(unsafe {
        sys::mdns_query_ptr(
            kind.as_ptr(),
            proto.as_ptr(),
            wait.as_millis().try_into().unwrap_or(u32::MAX),
            most,
            &raw mut results,
        )
    });
    let mut found = Vec::new();
    let mut at = results;
    while !at.is_null() {
        // SAFETY: a node of the list mDNS gave, alive until it is freed below.
        let result = unsafe { &*at };
        found.push(service(result));
        at = result.next;
    }
    if !results.is_null() {
        // SAFETY: the list mDNS gave, freed once, not used after.
        unsafe { sys::mdns_query_results_free(results) };
    }
    queried.map(|()| found)
}

fn service(result: &sys::mdns_result_t) -> Service {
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
    let mut txt = Vec::new();
    let records = if result.txt.is_null() || result.txt_value_len.is_null() {
        0
    } else {
        result.txt_count
    };
    for i in 0..records {
        // SAFETY: `txt` and `txt_value_len` hold `txt_count` entries.
        let (item, len) = unsafe { (&*result.txt.add(i), *result.txt_value_len.add(i)) };
        // SAFETY: a string of the result's, alive as it is.
        let Some(key) = (unsafe { text(item.key) }) else {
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
    Service {
        // SAFETY: strings of the result's, alive as it is.
        instance: unsafe { text(result.instance_name) },
        // SAFETY: as above.
        hostname: unsafe { text(result.hostname) },
        address,
        port: result.port,
        txt,
    }
}

/// The IPv4 address of `host` (without `.local`), asked for `wait` at most.
pub(crate) fn query_address(host: &CStr, wait: Duration) -> Result<Ipv4Addr, EspError> {
    let mut address = sys::esp_ip4_addr_t::default();
    // SAFETY: mDNS's query, blocking up to its timeout; `host` lives across it, which writes
    // `address`.
    esp!(unsafe { sys::mdns_query_a(host.as_ptr(), wait.as_millis() as u32, &raw mut address) })?;
    Ok(Ipv4Addr::from(address.addr.to_le_bytes()))
}

/// A string of mDNS's (UTF-8 or not), `None` when absent.
///
/// # Safety
///
/// `chars` is null or a zero-ended string, alive for the call.
unsafe fn text(chars: *const c_char) -> Option<String> {
    if chars.is_null() {
        return None;
    }
    // SAFETY: the caller's.
    let text = unsafe { CStr::from_ptr(chars) };
    Some(text.to_string_lossy().into_owned())
}
