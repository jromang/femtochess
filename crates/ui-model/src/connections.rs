//! A browser can request a change. Only the person at the device can authorise it.
use std::time::Duration;

use femtochess_core::session::Session;

use crate::{
    Account, Action, Applied, Command, Computer, ComputerPairing, ComputerRequest, OnlineRequest,
    Ui, WifiRequest, WifiView, text, wifi,
};

#[derive(Clone, Debug)]
pub enum ConnectionChange {
    ForgetNetwork(String),
    SignOut(String),
    UseComputer { id: String, name: String },
    ForgetComputer { id: String, name: String },
    LocalEngine,
}

#[derive(Clone, Debug)]
pub(crate) struct Pending {
    change: ConnectionChange,
    since: Duration,
}

impl Ui {
    pub fn paired_computers(&self) -> impl Iterator<Item = &Computer> {
        self.computers
            .found
            .iter()
            .filter(|c| c.pairing == ComputerPairing::Paired)
    }

    pub(crate) fn request_connection(&mut self, change: ConnectionChange, since: Duration) {
        self.connection_change = Some(Pending { change, since });
    }

    pub fn connection_pending(&self, session: &Session, now: Duration) -> bool {
        self.connection_change.as_ref().is_some_and(|p| {
            now.saturating_sub(p.since) < Duration::from_secs(60)
                && self.can_restore(session)
                && !self.sharing.visible()
                && match &p.change {
                    ConnectionChange::SignOut(name) => {
                        matches!(self.lichess(), Account::SignedIn { user } if user == name)
                    }
                    ConnectionChange::UseComputer { id, name }
                    | ConnectionChange::ForgetComputer { id, name } => self
                        .paired_computers()
                        .any(|c| c.id == *id && c.name == *name),
                    ConnectionChange::LocalEngine => self.prefs.computer.is_some(),
                    ConnectionChange::ForgetNetwork(_) => true,
                }
        })
    }

    pub(crate) fn answer_connection(&mut self, command: Command) -> Applied {
        let mut applied = Applied::default();
        let Some(pending) = self.connection_change.take() else {
            return applied;
        };
        if command != Command::AllowConnection(pending.since) {
            return applied;
        }
        match pending.change {
            ConnectionChange::ForgetNetwork(ssid) => applied.wifi.push(WifiRequest::Forget(ssid)),
            ConnectionChange::SignOut(_) => applied.online.push(OnlineRequest::SignOut),
            ConnectionChange::UseComputer { id, name } => {
                self.prefs.computer = Some((id, name));
                applied.preferences_changed = true;
            }
            ConnectionChange::ForgetComputer { id, .. } => {
                if self
                    .prefs
                    .computer
                    .as_ref()
                    .is_some_and(|(active, _)| *active == id)
                {
                    self.prefs.computer = None;
                    applied.preferences_changed = true;
                }
                applied.computers.push(ComputerRequest::Forget(id));
            }
            ConnectionChange::LocalEngine => {
                self.prefs.computer = None;
                applied.preferences_changed = true;
            }
        }
        applied
    }

    pub(crate) fn connection_view(&self, session: &Session, now: Duration) -> Option<WifiView> {
        if !self.connection_pending(session, now) {
            return None;
        }
        let pending = self.connection_change.as_ref()?;
        let lang = self.language();
        let (headline, body, accept) = match &pending.change {
            ConnectionChange::ForgetNetwork(name) => {
                (name.clone(), "web-forget-network", text::forget(lang))
            }
            ConnectionChange::SignOut(account) => {
                (account.clone(), "web-sign-out", text::sign_out(lang))
            }
            ConnectionChange::ForgetComputer { name, .. } => {
                (name.clone(), "web-forget-engine", text::forget(lang))
            }
            ConnectionChange::UseComputer { name, .. } => {
                (name.clone(), "web-switch-engine", lang.text("web-allow"))
            }
            ConnectionChange::LocalEngine => (
                String::from("FemtoChess"),
                "web-switch-engine",
                lang.text("web-allow"),
            ),
        };
        let mut page = wifi::view(
            lang,
            headline,
            lang.text(body),
            vec![
                Action::new(text::cancel(lang), Command::CloseSettings),
                Action::new(accept, Command::AllowConnection(pending.since)),
            ],
        );
        page.title = text::FEMTOCHESS_WEB.into();
        Some(page)
    }
}
