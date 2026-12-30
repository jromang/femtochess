//! The Wi-Fi screen: where the board stands, and setting a network up from a phone (a QR code
//! joins the board's own network, then a page on the phone takes the password).

use femtochess_platform::WifiFailure;
use femtochess_wifi::service::{Setup, State};

use crate::{Action, Command, Language, Qr, Ui, text};

/// Only hosts with a local access setting offer a choice of pairing mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebAccess {
    Pin,
    Direct,
}

pub(super) fn may_change_access(
    page: &crate::settings::SettingsPage,
    current: Option<WebAccess>,
    requested: WebAccess,
) -> bool {
    use crate::settings::SettingsPage::{ConfirmDirectAccess, Web};
    matches!(
        (page, current, requested),
        (Web, Some(WebAccess::Direct), WebAccess::Pin)
            | (ConfirmDirectAccess, Some(WebAccess::Pin), WebAccess::Direct)
    )
}

pub(super) fn confirm_direct(lang: Language) -> WifiView {
    WifiView {
        title: text::FEMTOCHESS_WEB.into(),
        problem: true,
        detail: text::web_trusted(lang),
        ..view(
            lang,
            text::web_disable_pin(lang),
            text::web_pin_warning(lang),
            vec![
                Action::new(
                    text::web_disable_pin(lang),
                    Command::SetWebAccess(WebAccess::Direct),
                ),
                Action::new(text::cancel(lang), Command::CloseSettings),
            ],
        )
    }
}

/// The Wi-Fi screen.
#[derive(Clone, Debug, PartialEq)]
pub struct WifiView {
    pub title: String,
    /// The QR code that joins the board's own network, while no phone is on its page.
    pub qr: Option<Qr>,
    pub headline: String,
    pub text: String,
    /// A smaller line: the board's network and its password, or the page's address.
    pub detail: String,
    /// The text says what went wrong.
    pub problem: bool,
    pub actions: Vec<Action>,
    pub palettes: Vec<crate::Choice>,
}

/// The settings list's line.
pub(crate) fn summary(lang: Language, ui: &Ui) -> String {
    if let Some(ip) = ui.network.ethernet {
        return format!("{} · {ip}", text::ETHERNET);
    }
    if !ui.network.has_radio {
        return text::offline(lang);
    }
    match &ui.network.wifi {
        State::Starting => text::checking_wifi(lang),
        State::NotSetUp => text::not_set_up(lang),
        State::Offline {
            failed: Some((ssid, failure)),
        } => text::wifi_failed(lang, ssid, &why(lang, failure)),
        State::Offline { failed: None } => text::no_network_in_range(lang),
        State::Connecting { ssid } => text::connecting_to(lang, ssid),
        State::Connected { ssid, .. } => format!("{ssid} · {}", text::on_it(lang)),
        State::SettingUp(_) => text::setting_up(lang),
    }
}

/// Why a network could not be joined.
pub(crate) fn why(lang: Language, failure: &WifiFailure) -> String {
    match failure {
        WifiFailure::WrongPassword => text::wrong_password(lang),
        WifiFailure::NotFound => text::not_in_range(lang),
        WifiFailure::NoAddress => text::no_address(lang),
        WifiFailure::Other(why) => why.clone(),
    }
}

pub(super) fn view(
    lang: Language,
    headline: impl Into<String>,
    text: String,
    actions: Vec<Action>,
) -> WifiView {
    WifiView {
        title: text::wifi(lang),
        qr: None,
        headline: headline.into(),
        text,
        detail: String::new(),
        problem: false,
        palettes: Vec::new(),
        actions,
    }
}

pub(crate) fn wifi_view(lang: Language, ui: &Ui) -> WifiView {
    if !ui.network.has_radio {
        return view(lang, text::ETHERNET, summary(lang, ui), Vec::new());
    }
    let mut page = station_view(lang, &ui.network);
    if ui.network.ethernet.is_some() && !matches!(ui.network.wifi, State::SettingUp(_)) {
        page.detail = summary(lang, ui);
    }
    page
}

fn web_view(ui: &Ui, url: Option<&str>, code: Option<&str>, error: bool) -> WifiView {
    let lang = ui.language();
    let headline = match (url, code) {
        _ if ui.web_access() == Some(WebAccess::Direct) => text::web_no_pin(lang),
        (None, _) if ui.web_access() == Some(WebAccess::Pin) => text::web_pin_required(lang),
        (None, _) => text::FEMTOCHESS_WEB.into(),
        (Some(_), Some("")) => text::web_paired(lang),
        (Some(_), Some(_)) => text::QR_PIN.into(),
        (Some(_), None) => text::web_restart(lang),
    };
    let words = match url {
        Some(url) => url.into(),
        None if error => text::offline(lang),
        None => text::web_trusted(lang),
    };
    let button = match url {
        None => text::web_enable(lang),
        Some(_) if ui.web_access().is_some() => text::web_stop(lang),
        Some(_) => text::web_disable(lang),
    };
    let actions = vec![Action::new(button, Command::ToggleWeb)];
    let mut page = WifiView {
        title: text::FEMTOCHESS_WEB.into(),
        problem: error,
        ..view(lang, headline, words, actions)
    };
    if let Some(url) = url {
        if ui.web_access() == Some(WebAccess::Direct) {
            page.qr = Qr::new(url);
        } else if let Some(pin) = code.filter(|s| !s.is_empty()) {
            page.qr = Qr::new(&format!("{url}#pair={pin}"));
            page.detail = format!("PIN  {pin}");
        }
    }
    page
}

fn station_view(lang: Language, network: &Network) -> WifiView {
    let set_up = Action::new(text::set_up_a_network(lang), Command::WifiSetup);
    match &network.wifi {
        State::Starting => view(
            lang,
            text::wifi(lang),
            text::checking_wifi(lang),
            Vec::new(),
        ),
        State::NotSetUp => view(
            lang,
            text::not_set_up(lang),
            text::wifi_why(lang),
            vec![set_up],
        ),
        State::Offline { failed } => {
            let mut v = view(
                lang,
                text::offline(lang),
                match failed {
                    Some((ssid, failure)) => text::could_not_join(lang, ssid, &why(lang, failure)),
                    None => text::none_in_range(lang),
                },
                vec![set_up],
            );
            v.problem = failed.is_some();
            v
        }
        State::Connecting { ssid } => view(lang, ssid, text::connecting(lang), Vec::new()),
        State::Connected { ssid, ip } => view(
            lang,
            ssid,
            format!("{} · {ip}", text::wifi_connected(lang)),
            vec![
                Action::new(text::another_network(lang), Command::WifiSetup),
                Action::new(text::forget(lang), Command::WifiForget),
            ],
        ),
        State::SettingUp(setup) => setting_up(lang, setup, network.code.as_ref()),
    }
}

fn setting_up(lang: Language, setup: &Setup, code: Option<&Qr>) -> WifiView {
    let cancel = vec![Action::new(text::cancel(lang), Command::WifiCancel)];
    if let Some(ssid) = &setup.joining {
        return view(lang, ssid, text::connecting(lang), cancel);
    }
    if !setup.phone {
        let mut v = view(lang, text::scan(lang), text::scan_wifi_hint(lang), cancel);
        v.qr = code.cloned();
        v.detail = text::own_network(lang, &setup.network, &setup.password);
        return v;
    }
    let mut v = view(
        lang,
        text::on_your_phone(lang),
        text::choose_on_phone(lang),
        cancel,
    );
    if let Some((ssid, failure)) = &setup.failed {
        v.text = format!(
            "{} {}",
            text::could_not_join(lang, ssid, &why(lang, failure)),
            text::try_again_on_phone(lang)
        );
        v.problem = true;
    }
    v.detail = text::page_address(lang, &setup.address);
    v
}

/// The network as the board has it.
#[derive(Clone, Debug)]
pub(crate) struct Network {
    pub(crate) ethernet: Option<std::net::Ipv4Addr>,
    pub(crate) has_radio: bool,
    /// Where the board stands with Wi-Fi ([`Ui::on_wifi`] sets it, with its code).
    pub(crate) wifi: State,
    /// The code that a phone scans to join the board's own network, while that is offered: made
    /// once, not at each view.
    code: Option<Qr>,
    /// FemtoChess Web's page.
    pub(crate) web: Option<WifiView>,
    pub(crate) web_access: Option<WebAccess>,
}

impl Default for Network {
    fn default() -> Network {
        Network {
            ethernet: None,
            has_radio: true,
            wifi: State::default(),
            code: None,
            web: None,
            web_access: None,
        }
    }
}

impl Ui {
    pub fn web_access(&self) -> Option<WebAccess> {
        self.network.web_access
    }

    pub(crate) fn web_access_error(&mut self) {
        let lang = self.language();
        let mut page = web_view(self, None, None, true);
        page.text = text::web_pin_not_saved(lang);
        self.network.web = Some(page);
    }

    pub(crate) fn web_page(&self) -> WifiView {
        let closed = || web_view(self, None, None, false);
        use femtochess_core::preferences::WebTheme;
        let mut page = self.network.web.clone().unwrap_or_else(closed);
        let lang = self.language();
        match self.web_access() {
            Some(WebAccess::Pin) => page.actions.push(Action::new(
                text::web_disable_pin(lang),
                Command::AskDirectAccess,
            )),
            Some(WebAccess::Direct) => page.actions.push(Action::new(
                text::web_require_pin(lang),
                Command::SetWebAccess(WebAccess::Pin),
            )),
            None => {}
        }
        page.palettes = WebTheme::ALL
            .into_iter()
            .map(|theme| crate::Choice {
                label: self.language().text(match theme {
                    WebTheme::Green => "palette-green",
                    WebTheme::Slate => "palette-slate",
                    WebTheme::Walnut => "palette-walnut",
                }),
                enabled: true,
                selected: self.prefs.web_theme == theme,
            })
            .collect();
        page
    }

    /// News from the Wi-Fi.
    pub(crate) fn on_wifi(&mut self, state: State) {
        self.network.code = match &state {
            State::SettingUp(setup) => Qr::new(&setup.qr_text),
            _ => None,
        };
        self.network.wifi = state;
    }

    pub(crate) fn on_ethernet(&mut self, ip: Option<std::net::Ipv4Addr>, has_radio: bool) {
        self.network.ethernet = ip;
        self.network.has_radio = has_radio;
    }

    pub fn online(&self) -> bool {
        self.network.ethernet.is_some() || matches!(self.network.wifi, State::Connected { .. })
    }

    pub fn wifi(&self) -> &State {
        &self.network.wifi
    }

    pub(crate) fn web_status(&mut self, url: Option<&str>, code: Option<&str>, error: bool) {
        if let Some(view) = &self.network.web
            && view.qr.is_none()
            && url == Some(view.text.as_str())
        {
            return;
        }
        self.network.web = Some(web_view(self, url, code, error));
    }

    /// The network has an address but the local server failed to start.
    pub(crate) fn web_start_error(&mut self, ip: std::net::IpAddr, why: String) {
        let mut view = web_view(self, None, None, true);
        view.text = why;
        view.detail = ip.to_string();
        self.network.web = Some(view);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{View, view as screen};
    use femtochess_core::preferences::{Opponent, Preferences};
    use femtochess_core::session::{Session, Settings};
    use femtochess_wifi::service::Request;
    use std::net::{IpAddr, Ipv4Addr};
    use std::time::Duration;

    const EN: Language = Language::En;

    fn setup(phone: bool) -> State {
        State::SettingUp(Box::new(Setup {
            network: "FemtoChess-A1B2".into(),
            password: "48213977".into(),
            qr_text: "WIFI:T:WPA;S:FemtoChess-A1B2;P:48213977;;".into(),
            address: "http://192.168.4.1/".into(),
            phone,
            joining: None,
            failed: phone.then(|| ("Home".into(), WifiFailure::WrongPassword)),
        }))
    }

    #[test]
    fn sets_up_a_network_from_the_settings() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        let t = Duration::ZERO;
        ui.on_wifi(State::NotSetUp);
        ui.apply(&mut s, Command::OpenNewGame, t);
        ui.apply(&mut s, Command::OpenSettings, t);
        let View::Settings(list) = screen(&s, &ui, "Maia", t) else {
            panic!("settings")
        };
        let row = list
            .rows
            .iter()
            .find(|r| r.command == Command::OpenWifi)
            .expect("a Wi-Fi row");
        assert_eq!(row.value, text::not_set_up(EN));

        ui.apply(&mut s, Command::OpenWifi, t);
        let View::Wifi(page) = screen(&s, &ui, "Maia", t) else {
            panic!("wifi")
        };
        assert_eq!(page.actions[0].command, Command::WifiSetup);
        let applied = ui.apply(&mut s, Command::WifiSetup, t);
        assert_eq!(applied.wifi, [Request::Setup(EN)]);

        // The QR code until a phone is on the page; then the page's address and what failed.
        ui.on_wifi(setup(false));
        let View::Wifi(page) = screen(&s, &ui, "Maia", t) else {
            panic!("wifi")
        };
        assert!(page.qr.is_some());
        assert_eq!(
            page.detail,
            text::own_network(EN, "FemtoChess-A1B2", "48213977")
        );
        ui.on_wifi(setup(true));
        let View::Wifi(page) = screen(&s, &ui, "Maia", t) else {
            panic!("wifi")
        };
        assert!(page.qr.is_none() && page.problem);
        let why = text::could_not_join(EN, "Home", &text::wrong_password(EN));
        assert!(page.text.starts_with(&why));

        // Leaving the screen closes the board's network.
        let applied = ui.apply(&mut s, Command::CloseSettings, t);
        assert_eq!(applied.wifi, [Request::Cancel]);
        assert!(matches!(screen(&s, &ui, "Maia", t), View::Settings(_)));

        ui.on_wifi(State::Connected {
            ssid: "Home".into(),
            ip: IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20)),
        });
        ui.apply(&mut s, Command::OpenWifi, t);
        let View::Wifi(page) = screen(&s, &ui, "Maia", t) else {
            panic!("wifi")
        };
        assert_eq!(
            (page.headline.as_str(), page.text),
            (
                "Home",
                format!("{} · 192.168.1.20", text::wifi_connected(EN))
            )
        );
        let applied = ui.apply(&mut s, Command::WifiForget, t);
        assert_eq!(applied.wifi, [Request::Forget("Home".into())]);
    }
}
