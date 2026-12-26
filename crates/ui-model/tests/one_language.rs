//! The screens in a language other than English parse its file alone: English, the reference,
//! is parsed only for a message missing from it (and the tests see that none is). A test of its
//! own, in a process of its own: the bundles are built once per process.

use std::time::Duration;

use femtochess_core::preferences::{Opponent, Preferences};
use femtochess_core::session::{Session, Settings};
use femtochess_ui_model::{
    CardVoice, Command, Found, HostEvent, Language, Region, Ui, VintageTab, view,
};

#[test]
fn the_screens_in_french_parse_french_alone() {
    let prefs = Preferences {
        language: "fr".into(),
        ..Preferences::default()
    };
    let mut ui = Ui::new(
        prefs,
        vec![Opponent::HumanLike, Opponent::Strong, Opponent::Vintage],
        1,
    );
    let mut s = Session::new(Settings::default());
    let t = Duration::ZERO;
    let voices = vec![CardVoice {
        pack: "fr-christina".into(),
        language: "fr".into(),
        name: "Christina".into(),
        woman: Some(true),
    }];
    ui.on(&mut s, HostEvent::Found(Found::Voices(voices)), t);
    let mut shown = Vec::new();
    let mut look = |ui: &Ui, s: &Session| shown.push(format!("{:?}", view(s, ui, "Maia", t)));
    look(&ui, &s);
    for command in [
        Command::OpenNewGame,
        Command::Opponent(Opponent::Vintage),
        Command::OpenVintagePicker,
        Command::VintageTab(VintageTab::Strength),
        Command::VintageTab(VintageTab::Maker),
        Command::OpenVintageMaker(0),
        Command::CloseVintagePicker,
        Command::CloseVintagePicker,
        Command::Opponent(Opponent::Strong),
        Command::OpenClock,
        Command::ClockMode(1),
        Command::ClockMode(4),
        Command::CloseClock,
        Command::OpenSettings,
        Command::OpenLanguages,
        Command::CloseSettings,
        Command::OpenVoices,
        Command::SetVoice(Some(0)),
        Command::CloseSettings,
        Command::OpenSoundSettings,
        Command::CloseSettings,
        Command::OpenDateTime,
        Command::OpenTimeZones,
        Command::TimeZoneRegion(Region::Americas),
        Command::CloseSettings,
        Command::CloseSettings,
        Command::OpenWifi,
        Command::CloseSettings,
        Command::OpenComputers,
        Command::CloseSettings,
        Command::CloseSettings,
        Command::Opponent(Opponent::Vintage),
        Command::CloseNewGame,
        Command::OpenLichess,
        Command::CloseLichess,
        Command::OpenSetup,
        Command::CloseSetup,
    ] {
        ui.on(&mut s, HostEvent::Command(command), t);
        look(&ui, &s);
    }
    assert!(shown.iter().any(|v| v.contains("Réglages")), "in French");
    assert!(Language::Fr.parsed());
    assert!(!Language::En.parsed(), "English parsed besides French");
}
