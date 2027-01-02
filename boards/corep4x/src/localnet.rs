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

use std::ffi::CString;
use std::io;
use std::net::{Ipv4Addr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use esp_idf_svc::sys::EspError;
use femtochess_platform::{Connection, Found, LocalNetwork};

use crate::ffi::{ethernet, mdns};

/// The most services one look keeps.
const MAX_FOUND: usize = 16;
/// How long a service's address may take when its answer did not carry it.
const ADDRESS_WAIT: Duration = Duration::from_secs(1);

/// Starts Espressif's mDNS (its task, its sockets on the network interfaces as they come up).
pub(crate) fn start_mdns() -> Result<(), EspError> {
    // esp-emu forwards multicast onto the PC's LAN. Its virtual lease must
    // never replace a physical board's address in a neighbour's resolver.
    let hostname = if cfg!(feature = "emu") {
        c"femtochess-emu"
    } else {
        c"femtochess"
    };
    mdns::start(hostname)?;
    #[cfg(feature = "emu")]
    log::info!("emu: announced {}.local", hostname.to_string_lossy());
    Ok(())
}

/// TCP and mDNS on the board's networks.
#[derive(Debug)]
pub(crate) struct LocalNet {
    /// Whether mDNS started.
    pub mdns: bool,
}

impl LocalNetwork for LocalNet {
    fn local_ip(&self) -> Option<std::net::IpAddr> {
        // Match the board's preference for Ethernet. The default route can
        // still point at an interface without a lease during Wi-Fi recovery.
        if let Some(ip) = self.ethernet_ip() {
            return Some(ip.into());
        }
        // Never advertise the setup AP or reuse a cached address from a down station.
        ethernet::station_address().map(Into::into)
    }

    fn ethernet_ip(&self) -> Option<Ipv4Addr> {
        ethernet::address()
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
        let services = mdns::query(&kind, &proto, wait, MAX_FOUND).unwrap_or_else(|e| {
            log::warn!("mDNS: looking for {service}: {e}");
            Vec::new()
        });
        let mut found: Vec<Found> = Vec::new();
        for service in services.into_iter().filter_map(describe) {
            found.retain(|f| f.name != service.name);
            found.push(service);
        }
        found
    }
}

/// A service an answer describes: its instance's name, its IPv4 address (asked for when the
/// answer did not carry it), its port, its TXT record.
fn describe(service: mdns::Service) -> Option<Found> {
    let name = service.instance?;
    let hostname = service.hostname;
    let address = service
        .address
        .or_else(|| query_address(&hostname?))?
        .to_string();
    Some(Found {
        name,
        host: address,
        port: service.port,
        txt: service.txt,
    })
}

/// `host`'s IPv4 address, asked over mDNS (`host` without `.local`).
fn query_address(host: &str) -> Option<Ipv4Addr> {
    let host = CString::new(host).ok()?;
    let address = mdns::query_address(&host, ADDRESS_WAIT);
    address
        .inspect_err(|e| log::debug!("mDNS: the address of {}: {e}", host.to_string_lossy()))
        .ok()
}
