//! The network's news: each service works on its own thread, and tells the application where it
//! stands.

use std::time::Duration;

use femtochess_ui_model::LichessEvent;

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
                let now = self.now();
                state.map(|state| self.ui.on_update(state, now)).is_some()
            }
            NewsFrom::Wifi => {
                let state = self.services.wifi().and_then(|s| s.wait(timeout));
                state.map(|state| self.ui.on_wifi(state)).is_some()
            }
        }
    }

    pub(super) fn follow_lichess(&mut self, event: LichessEvent) {
        let now = self.now();
        let applied = self.ui.on_lichess(&mut self.session, event, now);
        self.run(applied.effects);
        for request in applied.online {
            self.online(request);
        }
    }
}
