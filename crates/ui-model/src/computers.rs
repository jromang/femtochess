//! The computers of the network, for their engines: the settings' page that lists them, a pairing
//! under way, their news.

use crate::command::NetworkCommand;
use crate::navigation::Touch;
use crate::settings::SettingsPage;
use crate::{
    Applied, Command, Computer, ComputerEvent, ComputerPairing, ComputerRequest, NotPaired, Ui,
    WifiRequest, WifiState, settings, text,
};

/// The computers of the network, and the pairing with one.
#[derive(Clone, Debug, Default)]
pub(crate) struct Computers {
    /// Those heard last.
    pub(crate) found: Vec<Computer>,
    /// A pairing under way: the computer, and its code once known.
    pub(crate) pairing: Option<(String, Option<String>)>,
    /// Why the last pairing failed.
    pub(crate) problem: Option<NotPaired>,
}

impl Ui {
    /// The computers' page, which looks for them as it opens.
    pub(crate) fn computers_page(&mut self, touch: &mut Touch<'_>) -> SettingsPage {
        self.computers.problem = None;
        touch.applied.computers.push(ComputerRequest::Find);
        SettingsPage::Computers
    }

    pub(crate) fn network_command(&mut self, command: NetworkCommand, touch: &mut Touch<'_>) {
        let applied = &mut touch.applied;
        match command {
            // Only a live confirmation can consume this command.
            NetworkCommand::AllowConnection(_) => {}
            NetworkCommand::WifiSetup => {
                applied.wifi.push(WifiRequest::Setup(self.language()));
            }
            NetworkCommand::WifiCancel => applied.wifi.push(WifiRequest::Cancel),
            NetworkCommand::WifiForget => {
                if let WifiState::Connected { ssid, .. } = &self.network.wifi {
                    applied.wifi.push(WifiRequest::Forget(ssid.clone()));
                }
            }
            NetworkCommand::FindComputers => applied.computers.push(ComputerRequest::Find),
            NetworkCommand::CancelPairing => {
                self.computers.pairing = None;
                applied.computers.push(ComputerRequest::CancelPairing);
            }
            NetworkCommand::UseComputer(None) => {
                self.prefs.computer = None;
                applied.preferences_changed = true;
            }
            NetworkCommand::UseComputer(Some(i)) => {
                if self.computers.pairing.is_none()
                    && let Some(c) = self.computers.found.get(i)
                {
                    if c.pairing == ComputerPairing::Paired {
                        self.prefs.computer = Some((c.id.clone(), c.name.clone()));
                        applied.preferences_changed = true;
                    } else {
                        self.computers.pairing = Some((c.id.clone(), None));
                        self.computers.problem = None;
                        applied.computers.push(ComputerRequest::Pair(c.id.clone()));
                    }
                }
            }
        }
    }

    /// The computers of the network, as a list of the settings: the pairing under way, the
    /// board alone, each computer heard, and a new search.
    pub(crate) fn computers_view(&self) -> settings::SettingsView {
        let lang = self.language();
        let chosen = self.prefs.computer.as_ref().map(|c| c.0.as_str());
        let mut rows = Vec::new();
        if let Some((id, code)) = &self.computers.pairing {
            let name = self
                .computers
                .found
                .iter()
                .find(|c| c.id == *id)
                .map_or("", |c| c.name.as_str());
            rows.push(settings::SettingsRow {
                kind: settings::RowKind::Plain,
                label: code.as_deref().map_or_else(
                    || text::pairing(lang),
                    |code| text::pairing_code(lang, code),
                ),
                value: text::accept_on(lang, name),
                hint: text::tap_to_cancel(lang),
                command: Command::CancelPairing,
                enabled: true,
            });
        }
        rows.push(settings::SettingsRow {
            kind: settings::RowKind::Plain,
            label: text::board_only(lang),
            value: if chosen.is_none() {
                text::in_use(lang)
            } else {
                String::new()
            },
            hint: String::new(),
            command: Command::UseComputer(None),
            enabled: true,
        });
        for (i, c) in self.computers.found.iter().enumerate() {
            let state = match c.pairing {
                ComputerPairing::Paired if chosen == Some(c.id.as_str()) => text::in_use(lang),
                ComputerPairing::Paired => text::paired(lang),
                ComputerPairing::Outdated => text::tap_to_pair_again(lang),
                ComputerPairing::None => text::tap_to_pair(lang),
            };
            rows.push(settings::SettingsRow {
                kind: settings::RowKind::Plain,
                label: c.name.clone(),
                value: format!("{state} · {}", c.engine),
                hint: String::new(),
                command: Command::UseComputer(Some(i)),
                enabled: true,
            });
        }
        if let Some((id, name)) = &self.prefs.computer
            && !self.computers.found.iter().any(|c| c.id == *id)
        {
            rows.push(settings::SettingsRow {
                kind: settings::RowKind::Plain,
                label: name.clone(),
                value: text::in_use_not_found(lang),
                hint: String::new(),
                command: Command::FindComputers,
                enabled: true,
            });
        }
        rows.push(settings::SettingsRow {
            kind: settings::RowKind::Plain,
            label: text::search_again(lang),
            value: match (self.computers.problem, self.computers.found.is_empty()) {
                (Some(why), _) => text::not_paired(lang, why),
                (None, true) => text::no_computer(lang),
                (None, false) => String::new(),
            },
            hint: String::new(),
            command: Command::FindComputers,
            enabled: true,
        });
        settings::SettingsView {
            title: text::computer_engine(lang),
            rows,
        }
    }

    /// News of the computers of the network.
    pub(crate) fn on_computers(&mut self, event: ComputerEvent) -> Applied {
        let mut applied = Applied::default();
        match event {
            ComputerEvent::Found(computers) => self.computers.found = computers,
            ComputerEvent::Code { id, code } => {
                if self
                    .computers
                    .pairing
                    .as_ref()
                    .is_some_and(|(p, _)| *p == id)
                {
                    self.computers.pairing = Some((id, Some(code)));
                }
            }
            ComputerEvent::Paired(id) => {
                self.computers.pairing = None;
                self.computers.problem = None;
                if let Some(c) = self.computers.found.iter_mut().find(|c| c.id == id) {
                    c.pairing = ComputerPairing::Paired;
                    self.prefs.computer = Some((c.id.clone(), c.name.clone()));
                    applied.preferences_changed = true;
                }
            }
            ComputerEvent::NotPaired { why, .. } => {
                self.computers.pairing = None;
                self.computers.problem = (why != NotPaired::Cancelled).then_some(why);
            }
        }
        applied
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use femtochess_core::preferences::{Opponent, Preferences};
    use femtochess_core::session::{Session, Settings};

    use crate::{
        Command, Computer, ComputerEvent, ComputerPairing, ComputerRequest, Language, NotPaired,
        Ui, View, text, view,
    };

    const EN: Language = Language::En;

    /// The computers of the network: found, paired with a code, chosen; Gaia's place offered
    /// then, even without Gaia on the board.
    #[test]
    fn a_computers_engine() {
        let t = Duration::from_secs;
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        let rows = |ui: &Ui, s: &Session| -> Vec<(String, String)> {
            let View::Settings(v) = view(s, ui, "Maia", t(1)) else {
                panic!("a list")
            };
            v.rows.into_iter().map(|r| (r.label, r.value)).collect()
        };
        ui.apply(&mut s, Command::OpenSettings, t(1));
        let applied = ui.apply(&mut s, Command::OpenComputers, t(1));
        assert_eq!(applied.computers, [ComputerRequest::Find]);
        assert_eq!(
            rows(&ui, &s),
            [
                (text::board_only(EN), text::in_use(EN)),
                (text::search_again(EN), text::no_computer(EN))
            ]
        );
        let pc = Computer {
            id: "b1d9e".into(),
            name: "Study PC".into(),
            engine: "Gaia 4.5.1".into(),
            host: "192.168.1.20".into(),
            port: 8648,
            pairing: ComputerPairing::None,
        };
        ui.on_computers(ComputerEvent::Found(vec![pc.clone()]));
        assert_eq!(
            rows(&ui, &s)[1].1,
            format!("{} · Gaia 4.5.1", text::tap_to_pair(EN))
        );
        // Pairing: the code shows, then the computer is paired and in use.
        let applied = ui.apply(&mut s, Command::UseComputer(Some(0)), t(2));
        assert_eq!(applied.computers, [ComputerRequest::Pair("b1d9e".into())]);
        assert_eq!(rows(&ui, &s)[0].0, text::pairing(EN));
        ui.on_computers(ComputerEvent::Code {
            id: "b1d9e".into(),
            code: "123456".into(),
        });
        assert_eq!(
            rows(&ui, &s)[0],
            (
                text::pairing_code(EN, "123456"),
                text::accept_on(EN, "Study PC")
            )
        );
        // The way to cancel, on a line of its own.
        let View::Settings(v) = view(&s, &ui, "Maia", t(1)) else {
            panic!("a list")
        };
        assert_eq!(v.rows[0].hint, text::tap_to_cancel(EN));
        assert!(v.rows[1..].iter().all(|r| r.hint.is_empty()));
        assert!(!ui.offers(Opponent::Strong));
        let applied = ui.on_computers(ComputerEvent::Paired("b1d9e".into()));
        assert!(applied.preferences_changed);
        assert_eq!(
            ui.preferences().computer,
            Some(("b1d9e".to_string(), "Study PC".to_string()))
        );
        assert_eq!(
            rows(&ui, &s)[1].1,
            format!("{} · Gaia 4.5.1", text::in_use(EN))
        );
        assert!(ui.offers(Opponent::Strong), "Gaia's place, on the computer");
        // Back to the board alone; a failed pairing says why, a cancelled one does not.
        ui.apply(&mut s, Command::UseComputer(None), t(3));
        assert_eq!(ui.preferences().computer, None);
        ui.on_computers(ComputerEvent::Found(vec![pc]));
        ui.apply(&mut s, Command::UseComputer(Some(0)), t(4));
        ui.on_computers(ComputerEvent::NotPaired {
            id: "b1d9e".into(),
            why: NotPaired::Refused,
        });
        assert_eq!(
            rows(&ui, &s).last().map(|r| r.1.as_str()),
            Some(text::not_paired(EN, NotPaired::Refused).as_str())
        );
        ui.apply(&mut s, Command::UseComputer(Some(0)), t(5));
        let applied = ui.apply(&mut s, Command::CloseSettings, t(6));
        assert_eq!(applied.computers, [ComputerRequest::CancelPairing]);
    }
}
