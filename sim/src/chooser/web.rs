//! The picker stays usable while the LAN replies. Only a visible picker may
//! launch a browser, even if a game starts while discovery is still running.

use super::discovery::{self, Devices};
use crate::threads::StdThreads;
use femtochess_i18n::{Language, message};
use femtochess_platform::{ThreadClass, Threads};
use femtochess_ui::Chooser;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::net::Ipv4Addr;

pub(super) fn connect(window: &Chooser, lang: Language) {
    let weak = window.as_weak();
    window.on_search_web(move || {
        if let Some(window) = weak.upgrade() {
            run(&window, lang, Search::All);
        }
    });
    let weak = window.as_weak();
    window.on_open_web(move |index| {
        let Some(window) = weak.upgrade() else { return };
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        let Some(address) = window.get_addresses().row_data(index) else {
            return;
        };
        match address.parse() {
            Ok(ip) => run(&window, lang, Search::Selected(ip)),
            Err(error) => {
                log::error!("Invalid Web picker address: {error}");
                window.set_web_status(message!(lang, "desktop-network").into());
            }
        }
    });
}

enum Search {
    All,
    Selected(Ipv4Addr),
}

fn run(window: &Chooser, lang: Language, search: Search) {
    if window.get_searching() {
        return;
    }
    window.set_searching(true);
    window.set_addresses(ModelRc::default());
    window.set_web_status(SharedString::default());
    let weak = window.as_weak();
    let job = move || {
        let found = match search {
            Search::All => discovery::find(),
            // The chosen board may have switched interface while the user was deciding.
            Search::Selected(ip) => Ok([ip].into()),
        };
        let result = found.map(discovery::verify);
        if let Err(error) = weak.upgrade_in_event_loop(move |window| {
            if window.window().is_visible() {
                show(&window, lang, result, webbrowser::open);
            }
        }) {
            log::debug!("Web picker closed before discovery finished: {error}");
        }
    };
    if let Err(error) = StdThreads.spawn(ThreadClass::Computers, Box::new(job)) {
        show(window, lang, Err(error.into()), webbrowser::open);
    }
}

fn show(
    window: &Chooser,
    lang: Language,
    result: Result<Devices, discovery::Error>,
    open: impl FnOnce(&str) -> std::io::Result<()>,
) {
    window.set_searching(false);
    let status = match result {
        Ok(Devices::Missing) => message!(lang, "desktop-missing"),
        Ok(Devices::Unreachable) => message!(lang, "desktop-unavailable"),
        Ok(Devices::Several(devices)) => {
            let addresses = devices.iter().map(|ip| SharedString::from(ip.to_string()));
            window.set_addresses(ModelRc::new(addresses.collect::<VecModel<_>>()));
            message!(lang, "desktop-choose")
        }
        Ok(Devices::One(ip)) => {
            let url = discovery::url(ip);
            match open(&url) {
                Ok(()) => message!(lang, "desktop-pin"),
                Err(error) => {
                    log::warn!("Cannot launch the Web browser: {error}");
                    message!(lang, "desktop-browser", url = url.as_str())
                }
            }
        }
        Err(error) => {
            log::warn!("Cannot discover FemtoChess Web: {error}");
            message!(lang, "desktop-network")
        }
    };
    window.set_web_status(status.into());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chooser::labels;
    use femtochess_ui::platform::{self, Rgb565Pixel, SoftwarePlatform};

    #[test]
    fn picker_offers_multiple_boards_and_opens_only_the_chosen_one()
    -> Result<(), slint::PlatformError> {
        SoftwarePlatform::install()?;
        let window = Chooser::new()?;
        platform::set_size(window.window(), 470, 560);
        window.show()?;
        let first = Ipv4Addr::new(192, 168, 1, 3);
        let second = Ipv4Addr::new(192, 168, 1, 4);
        let mut frame = vec![Rgb565Pixel::default(); 470 * 560];
        for lang in Language::ALL {
            window.set_labels(labels(lang));
            let never = |_: &str| panic!("ambiguous or missing boards should not launch a browser");
            show(&window, lang, Ok(Devices::Missing), never);
            assert_eq!(window.get_web_status(), message!(lang, "desktop-missing"));
            show(&window, lang, Ok(Devices::Unreachable), never);
            assert_eq!(
                window.get_web_status(),
                message!(lang, "desktop-unavailable")
            );
            window.set_searching(true);
            show(
                &window,
                lang,
                Ok(Devices::Several(vec![first, second])),
                never,
            );
            assert!(!window.get_searching());
            assert_eq!(window.get_addresses().row_count(), 2);
            assert_eq!(
                window.get_addresses().row_data(1),
                Some(second.to_string().into())
            );
            assert!(platform::render(window.window(), &mut frame).is_some());
            window.set_addresses(ModelRc::default());
            show(&window, lang, Ok(Devices::One(second)), |url| {
                assert_eq!(url, discovery::url(second));
                Ok(())
            });
            assert_eq!(window.get_web_status(), message!(lang, "desktop-pin"));
        }
        window.hide()
    }
}
