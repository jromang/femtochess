//! The network: a radio, HTTP that reaches nobody, a local network without a computer.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use femtochess_app::Network;
use femtochess_platform::{
    Connection, Found, Http, HttpRequest, HttpResponse, LocalNetwork, Wifi, WifiFailure,
    WifiNetwork,
};
use femtochess_wifi::known;

use super::SharedSecrets;

/// No network in the air, and nothing on it but this PC.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Silent;

impl Wifi for Silent {
    fn scan(&mut self) -> std::io::Result<Vec<WifiNetwork>> {
        Ok(Vec::new())
    }

    fn connect(&mut self, _: &str, _: &str) -> Result<IpAddr, WifiFailure> {
        Err(WifiFailure::NotFound)
    }

    fn disconnect(&mut self) {}

    fn is_connected(&mut self) -> bool {
        false
    }

    fn start_access_point(&mut self, _: &str, _: &str) -> std::io::Result<IpAddr> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn stop_access_point(&mut self) {}
}

impl Http for Silent {
    fn send(&self, _: &HttpRequest<'_>) -> std::io::Result<HttpResponse> {
        Err(std::io::ErrorKind::NotConnected.into())
    }
}

impl LocalNetwork for Silent {
    fn local_ip(&self) -> Option<IpAddr> {
        Some(Ipv4Addr::LOCALHOST.into())
    }

    fn connect(&self, _: &str, _: u16, _: Duration) -> std::io::Result<Box<dyn Connection>> {
        Err(std::io::ErrorKind::NotConnected.into())
    }

    fn browse(&self, _: &str, _: Duration) -> Vec<Found> {
        Vec::new()
    }
}

/// The network's parts, on a radio that finds nothing.
pub(crate) fn silent_network() -> Network {
    network_of(Silent, Silent)
}

pub(crate) fn network_of(wifi: impl Wifi + 'static, http: impl Http + 'static) -> Network {
    Network {
        wifi: Some(Box::new(wifi)),
        wifi_port: 0,
        http: Arc::new(http),
        local: Arc::new(Silent),
    }
}

/// A radio in reach of a network the device remembers, which it joins once the test lets it.
#[derive(Debug)]
pub(crate) struct Radio(Receiver<()>);

impl Radio {
    /// The radio, what lets it join, and the secrets that remember the network.
    pub(crate) fn new() -> (Radio, Sender<()>, SharedSecrets) {
        let (join, joined) = mpsc::channel();
        let mut secrets = SharedSecrets::default();
        known::remember(&mut secrets, "Home", "password").expect("remembered");
        (Radio(joined), join, secrets)
    }
}

impl Wifi for Radio {
    fn scan(&mut self) -> std::io::Result<Vec<WifiNetwork>> {
        Ok(Vec::new())
    }

    fn connect(&mut self, _: &str, _: &str) -> Result<IpAddr, WifiFailure> {
        self.0.recv().map_err(|_| WifiFailure::NotFound)?;
        Ok(Ipv4Addr::new(192, 168, 1, 20).into())
    }

    fn disconnect(&mut self) {}

    fn is_connected(&mut self) -> bool {
        true
    }

    fn start_access_point(&mut self, _: &str, _: &str) -> std::io::Result<IpAddr> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn stop_access_point(&mut self) {}
}
