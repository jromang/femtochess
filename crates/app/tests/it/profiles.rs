//! The playing profiles, shared by the screen and the browser.

use femtochess_core::preferences::{ColorChoice, TutorLevel};
use femtochess_ui_model::Command;
use femtochess_web::api::{
    ColorChoice as Side, Command as Asked, Engine, Profile, Reply, Tutor, WebError,
};

use crate::support::{Card, Setup};

#[test]
fn shared_profiles_survive_restart_and_only_start_replaces_play() {
    let card = Card::new("playing-profiles");
    let mut device = Setup::without_board(&card).start();
    let profile = Profile {
        engine: Engine::HumanLike,
        color: Side::Black,
        elo: 1650,
        vintage: "microchess".into(),
        level: 1,
        module: "auto".into(),
        clock: "5+3".into(),
        voice_pack: String::new(),
        book_file: String::new(),
        tutor: Tutor::Mistakes,
    };
    let save = |revision, name: &str, profile: &Profile| Asked::SaveProfile {
        revision,
        name: name.into(),
        replaces: None,
        profile: Box::new(profile.clone()),
    };
    let before = device.ui().preferences().clone();
    let rapid = "Rapide [B90] {x}";
    assert_eq!(device.order(save(0, rapid, &profile)), Ok(Reply::Done));
    let clock = |clock: &str| Profile {
        clock: clock.into(),
        ..profile.clone()
    };
    let voice = Profile {
        voice_pack: "missing-voice".into(),
        ..profile.clone()
    };
    let elo = Profile {
        elo: 99_999,
        ..profile.clone()
    };
    for (revision, name, profile, code) in [
        (0, "Stale", &profile, WebError::StaleProfiles),
        (1, rapid, &profile, WebError::NameTaken),
        (1, " ", &profile, WebError::InvalidProfileName),
        (1, "Voice", &voice, WebError::MissingPart),
        (1, "Elo", &elo, WebError::NotOffered),
        (
            1,
            "Clock",
            &clock("999999999999999999+0"),
            WebError::NotOffered,
        ),
        (1, "Clock", &clock("7+13"), WebError::NotOffered),
    ] {
        let refused = device.order(save(revision, name, profile));
        assert_eq!(refused, Err(code), "{name}");
    }
    for command in [
        Command::OpenNewGame,
        Command::Color(ColorChoice::White),
        Command::SetElo(1250),
        Command::OpenSettings,
        Command::OpenProfiles,
        Command::SaveProfile,
    ] {
        device.touch(command);
    }
    assert_eq!(device.ui().profiles().len(), 2);
    assert_eq!(device.ui().preferences(), &before);
    drop(device);

    let mut device = Setup::without_board(&card).start();
    assert_eq!(device.ui().profiles().len(), 2);
    let id = device.session().game_id();
    for (i, elo) in [(0, 1650), (1, 1250), (0, 1650)] {
        device.touch(Command::OpenSettings);
        device.touch(Command::OpenProfiles);
        device.touch(Command::PickProfile(i));
        assert_eq!(device.ui().current_profile().elo, elo);
        assert_eq!(device.session().game_id(), id);
        assert_eq!(device.ui().preferences(), &before);
    }
    device.touch(Command::Start);
    let preferences = device.ui().preferences();
    assert_eq!(preferences.color, ColorChoice::Black);
    assert_eq!(preferences.tutor, TutorLevel::Mistakes);
    assert_eq!(preferences.cadence.text(), "5+3");
    assert_eq!(preferences.elo, 1650);
    let id = device.session().game_id();
    device.touch(Command::OpenSettings);
    device.touch(Command::OpenProfiles);
    device.touch(Command::PickProfile(1));
    device.touch(Command::CloseNewGame);
    assert_eq!(device.session().game_id(), id);
    assert_eq!(device.ui().preferences().elo, 1650);
}

/// The card's file is read by devices of other versions.
#[test]
fn a_profile_is_kept_in_the_same_words() {
    const KEPT: &str = r#"[{"bookFile":"","clock":"5+3","color":"Random","elo":1650,
        "engine":"HumanLike","level":1,"module":"auto","name":"Rapide","tutor":"players",
        "vintage":"turochamp","voicePack":""}]"#;
    let card = Card::new("kept-profiles");
    card.write("config/profiles.json", KEPT);
    let mut device = Setup::without_board(&card).start();
    let profiles = device.settings().profiles;
    assert_eq!(profiles.revision, Some(0));
    let item = &profiles.items[0];
    assert_eq!(
        (item.name.as_str(), item.profile.elo, item.profile.tutor),
        ("Rapide", 1650, Tutor::Players)
    );
    let copy = Asked::SaveProfile {
        revision: 0,
        name: "Blitz".into(),
        replaces: Some("Rapide".into()),
        profile: Box::new(item.profile.clone()),
    };
    assert_eq!(device.order(copy), Ok(Reply::Done));
    let read = |text: &str| serde_json::from_str::<serde_json::Value>(text).expect("JSON");
    let wanted = read(&KEPT.replace("Rapide", "Blitz"));
    assert_eq!(read(&card.text("config/profiles.json")), wanted);
    let gone = |revision| Asked::DeleteProfile {
        revision,
        name: "Blitz".into(),
    };
    assert_eq!(device.order(gone(0)), Err(WebError::StaleProfiles));
    assert_eq!(device.order(gone(1)), Ok(Reply::Done));
    assert!(device.settings().profiles.items.is_empty());
}

#[test]
fn damaged_profile_file_is_kept() {
    const PROFILES: &str = "config/profiles.json";
    let card = Card::new("broken-profiles");
    card.write(PROFILES, "bad profile");
    let mut device = Setup::without_board(&card).start();
    device.touch(Command::OpenSettings);
    device.touch(Command::OpenProfiles);
    device.touch(Command::SaveProfile);
    assert!(device.ui().profiles().is_empty());
    let gone = Asked::DeleteProfile {
        revision: 0,
        name: "any".into(),
    };
    assert_eq!(device.order(gone), Err(WebError::UnreadableProfiles));
    assert_eq!(card.text(PROFILES), "bad profile");
}
