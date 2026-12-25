//! The PC's local network, for the board's errands to the computers of the network: TCP, and
//! mDNS through `mdns-sd` (`esp_mdns` on a board).

use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use femtochess_platform::{Connection, Found, LocalNetwork};

pub(crate) struct PcNetwork {
    mdns: Option<mdns_sd::ServiceDaemon>,
}

impl PcNetwork {
    pub(crate) fn new() -> PcNetwork {
        PcNetwork {
            mdns: mdns_sd::ServiceDaemon::new()
                .map_err(|e| eprintln!("mDNS: {e}"))
                .ok(),
        }
    }
}

impl LocalNetwork for PcNetwork {
    fn connect(
        &self,
        host: &str,
        port: u16,
        timeout: Duration,
    ) -> std::io::Result<Box<dyn Connection>> {
        let address = (host, port)
            .to_socket_addrs()?
            .next()
            .ok_or_else(|| std::io::Error::other(format!("{host}: no address")))?;
        let stream = TcpStream::connect_timeout(&address, timeout)?;
        stream.set_nodelay(true)?;
        Ok(Box::new(stream))
    }

    fn browse(&self, service: &str, wait: Duration) -> Vec<Found> {
        let Some(mdns) = &self.mdns else {
            return Vec::new();
        };
        let kind = format!("{service}.local.");
        let Ok(events) = mdns.browse(&kind) else {
            return Vec::new();
        };
        let deadline = Instant::now() + wait;
        let mut found: Vec<Found> = Vec::new();
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match events.recv_timeout(left) {
                Ok(mdns_sd::ServiceEvent::ServiceResolved(info)) => {
                    let Some(address) = info.get_addresses_v4().into_iter().next() else {
                        continue;
                    };
                    let name = mdns_sd::instance_name_unescaped(&info.fullname);
                    found.retain(|f| f.name != name);
                    found.push(Found {
                        name,
                        host: address.to_string(),
                        port: info.port,
                        txt: info
                            .txt_properties
                            .iter()
                            .map(|p| (p.key().to_string(), p.val_str().to_string()))
                            .collect(),
                    });
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        let _ = mdns.stop_browse(&kind);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A service announced on this computer is heard, with its TXT record. Needs a network
    /// with multicast.
    #[test]
    #[ignore = "needs a network with multicast"]
    fn measure_hears_a_bridge_on_this_computer() {
        let daemon = mdns_sd::ServiceDaemon::new().expect("mDNS");
        let service = mdns_sd::ServiceInfo::new(
            "_femtochess-test._tcp.local.",
            "Test bridge",
            "femtochess-test.local.",
            "",
            8650,
            &[("id", "c0ffee"), ("engine", "Gaia")][..],
        )
        .expect("a service")
        .enable_addr_auto();
        daemon.register(service).expect("announced");
        let found = PcNetwork::new().browse("_femtochess-test._tcp", Duration::from_secs(3));
        let bridge = found
            .iter()
            .find(|f| f.name == "Test bridge")
            .unwrap_or_else(|| panic!("heard: {found:?}"));
        assert_eq!((bridge.port, bridge.txt("id")), (8650, Some("c0ffee")));
    }
}
