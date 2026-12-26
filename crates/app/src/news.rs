//! The network's news: each service works on its own thread, and tells the application where it
//! stands.

use std::time::Duration;

use femtochess_remote::service::Service as Computers;
use femtochess_ui_model::{HostEvent, LichessEvent, NetworkNews};
use femtochess_wifi::service::Service as Wifi;

use crate::App;

/// A service of the network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewsFrom {
    Lichess,
    Updates,
    Wifi,
}

impl App {
    /// Follows a service's next news, waiting for it at most `timeout`: whether it came. For a
    /// run that has nothing else to do meanwhile, as the tests and the scripted runs;
    /// [`App::tick`] follows what has come and never waits.
    pub fn wait_for(&mut self, service: NewsFrom, timeout: Duration) -> bool {
        match service {
            NewsFrom::Lichess => {
                let event = self.services.lichess().and_then(|s| s.wait(timeout));
                event.map(|event| self.follow_lichess(event)).is_some()
            }
            NewsFrom::Updates => {
                let state = self.updates.service().and_then(|s| s.wait(timeout));
                state.map(|state| self.updates_say(state)).is_some()
            }
            NewsFrom::Wifi => {
                let state = self.services.wifi().and_then(|s| s.wait(timeout));
                let news = state.map(|state| HostEvent::Network(NetworkNews::Wifi(state)));
                news.map(|news| self.tell(news)).is_some()
            }
        }
    }

    /// The uplinks and the computers of the network.
    pub(super) fn follow_network(&mut self) {
        let wired = self.services.local().and_then(|n| n.ethernet_ip());
        // With no station driver there is no Wi-Fi setup to keep available
        // offline. Expose network services only while Ethernet has a lease.
        if self.services.wifi().is_none()
            && self.services.are_started()
            && self.capabilities.wifi != wired.is_some()
        {
            let mut capabilities = self.capabilities.clone();
            capabilities.wifi = wired.is_some();
            self.set_capabilities(capabilities);
        }
        let radio = self.services.wifi().is_some();
        self.tell(HostEvent::Network(NetworkNews::Ethernet {
            ip: wired,
            radio,
        }));
        while let Some(state) = self.services.wifi().and_then(Wifi::poll) {
            self.tell(HostEvent::Network(NetworkNews::Wifi(state)));
        }
        while let Some(event) = self.services.computers().and_then(Computers::poll) {
            self.tell(HostEvent::Network(NetworkNews::Computers(event)));
        }
    }

    pub(super) fn follow_lichess(&mut self, event: LichessEvent) {
        self.tell(HostEvent::Network(NetworkNews::Lichess(event)));
    }
}
