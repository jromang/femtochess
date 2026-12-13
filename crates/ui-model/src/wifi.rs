//! The Wi-Fi screen: where the board stands, and setting a network up from a phone (a QR code
//! joins the board's own network, then a page on the phone takes the password).

use femtochess_platform::WifiFailure;
use femtochess_wifi::service::{Setup, State};

use crate::{Action, Command, Qr, text};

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
}

/// The settings list's line.
pub(crate) fn summary(state: &State) -> String {
    match state {
        State::Starting => text::CHECKING_WIFI.to_string(),
        State::NotSetUp => text::NOT_SET_UP.to_string(),
        State::Offline {
            failed: Some((ssid, failure)),
        } => format!("{ssid}: {}", why(failure)),
        State::Offline { failed: None } => text::NO_NETWORK_IN_RANGE.to_string(),
        State::Connecting { ssid } => text::connecting_to(ssid),
        State::Connected { ssid, .. } => format!("{ssid} · {}", text::ON_IT),
        State::SettingUp(_) => text::SETTING_UP.to_string(),
    }
}

/// Why a network could not be joined.
pub(crate) fn why(failure: &WifiFailure) -> String {
    match failure {
        WifiFailure::WrongPassword => text::WRONG_PASSWORD.to_string(),
        WifiFailure::NotFound => text::NOT_IN_RANGE.to_string(),
        WifiFailure::NoAddress => text::NO_ADDRESS.to_string(),
        WifiFailure::Other(why) => why.clone(),
    }
}

fn view(headline: &str, text: String, actions: Vec<Action>) -> WifiView {
    WifiView {
        title: text::WIFI.to_string(),
        qr: None,
        headline: headline.to_string(),
        text,
        detail: String::new(),
        problem: false,
        actions,
    }
}

pub(crate) fn wifi_view(state: &State) -> WifiView {
    let set_up = Action::new(text::SET_UP_A_NETWORK, Command::WifiSetup);
    match state {
        State::Starting => view(text::WIFI, text::CHECKING_WIFI.into(), Vec::new()),
        State::NotSetUp => view(text::NOT_SET_UP, text::WIFI_WHY.into(), vec![set_up]),
        State::Offline { failed } => {
            let mut v = view(
                text::OFFLINE,
                match failed {
                    Some((ssid, failure)) => text::could_not_join(ssid, &why(failure)),
                    None => text::NONE_IN_RANGE.into(),
                },
                vec![set_up],
            );
            v.problem = failed.is_some();
            v
        }
        State::Connecting { ssid } => view(ssid, text::CONNECTING.into(), Vec::new()),
        State::Connected { ssid, ip } => view(
            ssid,
            format!("{} · {ip}", text::CONNECTED),
            vec![
                Action::new(text::ANOTHER_NETWORK, Command::WifiSetup),
                Action::new(text::FORGET, Command::WifiForget),
            ],
        ),
        State::SettingUp(setup) => setting_up(setup),
    }
}

fn setting_up(setup: &Setup) -> WifiView {
    let cancel = vec![Action::new(text::CANCEL, Command::WifiCancel)];
    if let Some(ssid) = &setup.joining {
        return view(ssid, text::CONNECTING.into(), cancel);
    }
    if !setup.phone {
        let mut v = view(text::SCAN_WITH_PHONE, text::SCAN_WIFI_HINT.into(), cancel);
        v.qr = Qr::new(&setup.qr_text);
        v.detail = text::own_network(&setup.network, &setup.password);
        return v;
    }
    let mut v = view(text::ON_YOUR_PHONE, text::CHOOSE_ON_PHONE.into(), cancel);
    if let Some((ssid, failure)) = &setup.failed {
        v.text = format!(
            "{} {}",
            text::could_not_join(ssid, &why(failure)),
            text::TRY_AGAIN_ON_PHONE
        );
        v.problem = true;
    }
    v.detail = text::page_address(&setup.address);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Ui, View, view as screen};
    use femtochess_core::preferences::{Opponent, Preferences};
    use femtochess_core::session::{Session, Settings};
    use femtochess_wifi::service::Request;
    use std::net::{IpAddr, Ipv4Addr};
    use std::time::Duration;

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
        assert_eq!(row.value, "Not set up");

        ui.apply(&mut s, Command::OpenWifi, t);
        let View::Wifi(page) = screen(&s, &ui, "Maia", t) else {
            panic!("wifi")
        };
        assert_eq!(page.actions[0].command, Command::WifiSetup);
        let applied = ui.apply(&mut s, Command::WifiSetup, t);
        assert_eq!(applied.wifi, [Request::Setup]);

        // The QR code until a phone is on the page; then the page's address and what failed.
        ui.on_wifi(setup(false));
        let View::Wifi(page) = screen(&s, &ui, "Maia", t) else {
            panic!("wifi")
        };
        assert!(page.qr.is_some());
        assert_eq!(page.detail, "FemtoChess-A1B2 · password 48213977");
        ui.on_wifi(setup(true));
        let View::Wifi(page) = screen(&s, &ui, "Maia", t) else {
            panic!("wifi")
        };
        assert!(page.qr.is_none() && page.problem);
        assert!(
            page.text
                .starts_with("Could not join “Home”: wrong password.")
        );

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
            (page.headline.as_str(), page.text.as_str()),
            ("Home", "Connected · 192.168.1.20")
        );
        let applied = ui.apply(&mut s, Command::WifiForget, t);
        assert_eq!(applied.wifi, [Request::Forget("Home".into())]);
    }
}
