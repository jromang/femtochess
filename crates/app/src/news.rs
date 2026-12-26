//! The network's news: each service works on its own thread, and tells the application where it
//! stands.

use std::time::Duration;

use femtochess_ui_model::{HostEvent, LichessEvent, NetworkNews};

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
                let event = self.lichess.as_ref().and_then(|s| s.wait(timeout));
                event.map(|event| self.follow_lichess(event)).is_some()
            }
            NewsFrom::Updates => {
                let state = self.updates.as_ref().and_then(|s| s.wait(timeout));
                state.map(|state| self.updates_say(state)).is_some()
            }
            NewsFrom::Wifi => {
                let state = self.wifi.as_ref().and_then(|s| s.wait(timeout));
                let news = state.map(|state| HostEvent::Network(NetworkNews::Wifi(state)));
                news.map(|news| self.tell(news)).is_some()
            }
        }
    }

    pub(super) fn follow_lichess(&mut self, event: LichessEvent) {
        self.tell(HostEvent::Network(NetworkNews::Lichess(event)));
    }
}
