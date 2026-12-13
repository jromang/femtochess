//! The simulator's Wi-Fi radio. The PC is already on a network and opens none of its own, so
//! joining is pretended (a password of 8 characters or more works, as WPA2 asks) and the
//! board's own network is the PC's address: its page opens from a phone on the same network,
//! at the address the screen shows.

use std::io;
use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

use femtochess_platform::{Wifi, WifiFailure, WifiNetwork};

#[derive(Debug, Default)]
pub struct SimWifi;

fn address() -> IpAddr {
    femtochess_lichess::signin::local_ip().unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
}

impl Wifi for SimWifi {
    fn scan(&mut self) -> io::Result<Vec<WifiNetwork>> {
        let network = |ssid: &str, signal, secure| WifiNetwork {
            ssid: ssid.into(),
            signal,
            secure,
        };
        Ok(vec![
            network("Home", 86, true),
            network("Chess club", 64, true),
            network("Neighbours", 31, true),
            network("Café", 22, false),
        ])
    }

    fn connect(&mut self, ssid: &str, password: &str) -> Result<IpAddr, WifiFailure> {
        std::thread::sleep(Duration::from_millis(1500));
        let Some(network) = self
            .scan()
            .ok()
            .and_then(|n| n.into_iter().find(|n| n.ssid == ssid))
        else {
            return Err(WifiFailure::NotFound);
        };
        if network.secure && password.chars().count() < 8 {
            return Err(WifiFailure::WrongPassword);
        }
        Ok(address())
    }

    fn disconnect(&mut self) {}

    fn is_connected(&mut self) -> bool {
        true
    }

    fn start_access_point(&mut self, ssid: &str, _password: &str) -> io::Result<IpAddr> {
        eprintln!("wifi: a PC opens no network ({ssid}); its page is on this network");
        Ok(address())
    }

    fn stop_access_point(&mut self) {}
}

/// Secrets kept in memory: the scripted runs leave the PC's secrets alone.
#[derive(Debug, Default)]
pub struct MemorySecrets(std::collections::HashMap<String, String>);

impl femtochess_platform::Secrets for MemorySecrets {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set(&mut self, key: &str, value: &str) -> io::Result<()> {
        self.0.insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn remove(&mut self, key: &str) -> io::Result<()> {
        self.0.remove(key);
        Ok(())
    }
}
