//! The playing profiles, shared by the screen and the browser.

use femtochess_core::preferences::{ColorChoice, TutorLevel};
use femtochess_ui_model::{Command, ProfileTouch, View};
use femtochess_web::api::{
    ColorChoice as Side, Command as Asked, Engine, Profile, Reply, Tutor, WebError,
};

use crate::support::{Card, Setup};

fn save_time_odds(card: &Card) -> String {
    let mut device = Setup::without_board(card).start();
    for command in [
        Command::OpenNewGame,
        Command::Color(ColorChoice::White),
        Command::OpenClock,
        Command::ClockMode(0),
        Command::OpenCustom,
        Command::CustomField(2),
        Command::CustomDown,
        Command::UseCustom,
        Command::OpenSettings,
        Command::OpenProfiles,
        Command::SaveProfile,
    ] {
        device.touch(command);
    }
    device.settings().profiles.items[0].profile.clock.clone()
}

#[test]
fn a_profile_keeps_both_starting_times_across_a_restart() {
    use femtochess_core::pgn::TimeTags;
    use femtochess_core::record::Record;
    let card = Card::new("profile-time-odds");
    let clock = save_time_odds(&card);
    assert_eq!(clock, "15:14+10");
    let mut device = Setup::without_board(&card).start();
    for command in [
        Command::OpenSettings,
        Command::OpenProfiles,
        Command::PickProfile(0),
        Command::Start,
    ] {
        device.touch(command);
    }
    assert_eq!(device.session().settings().cadence.text(), clock);
    let pgn = device.game_pgn();
    let game = Record::read(pgn.as_bytes()).expect("the game's PGN");
    assert_eq!(
        game.tags.time_control,
        Some(TimeTags::Separate {
            white: "900+10".into(),
            black: "840+10".into()
        })
    );
}

#[test]
fn both_editors_keep_the_clocks_of_older_profiles_in_the_same_order() {
    use ProfileTouch as T;
    use femtochess_core::preferences::CADENCES;
    let card = Card::new("profile-clock-choices");
    let prior = save_time_odds(&card);
    // The profile outlives the device settings from which it was saved.
    card.prefer(&femtochess_core::preferences::Preferences::default());
    let mut device = Setup::without_board(&card).start();
    let game = device.session().game_id();
    let settings = device.settings();
    let ids: Vec<_> = settings
        .clocks
        .iter()
        .map(|clock| clock.id.clone())
        .collect();
    let defaults: Vec<_> = CADENCES
        .iter()
        .copied()
        .flatten()
        .map(femtochess_core::clock::Cadence::text)
        .collect();
    assert!(ids.starts_with(&defaults));
    assert_eq!(ids.iter().filter(|id| **id == prior).count(), 1);
    let caption = &settings
        .clocks
        .iter()
        .find(|c| c.id == prior)
        .expect("a profile clock")
        .name;
    assert_ne!(caption, &prior);
    assert!(caption.contains("15") && caption.contains("14"));

    let press = Command::Profile;
    device.touch(Command::OpenSettings);
    device.touch(Command::OpenProfiles);
    device.touch(press(T::Open(0)));
    device.touch(press(T::Edit));
    for _ in &ids {
        device.touch(press(T::Clock));
    }
    device.touch(Command::SaveProfile);
    let after = device.settings();
    assert_eq!(after.profiles.items[0].profile.clock, prior);
    assert_eq!(device.session().game_id(), game);
}

#[test]
fn touchscreen_edits_round_trip_to_the_browser_without_starting_a_game() {
    use ProfileTouch as T;
    let card = Card::new("touch-profiles");
    let mut device = Setup::without_board(&card).start();
    let before = device.ui().preferences().clone();
    let game = device.session().game_id();
    device.touch(Command::OpenSettings);
    device.touch(Command::OpenProfiles);
    let press = Command::Profile;
    device.touch(press(T::New));
    device.touch(Command::SaveProfile);
    assert!(device.ui().profiles().is_empty());
    device.touch(press(T::Key(0)));
    let View::ProfileName(name) = device.view() else {
        panic!("the profile keyboard")
    };
    assert_eq!(name.value.chars().count(), 1);
    device.touch(Command::SaveProfile);
    let original = device.settings().profiles.items[0].clone();
    assert_eq!(original.name, name.value);
    device.touch(press(T::Open(0)));
    device.touch(press(T::Duplicate));
    device.touch(Command::SaveProfile);
    assert_eq!(device.ui().profiles().len(), 1);
    device.touch(press(T::Key(28)));
    device.touch(press(T::Key(1)));
    device.touch(Command::SaveProfile);
    let copy = device.settings().profiles.items[1].clone();
    assert_eq!(copy.name, format!("{}2", original.name));
    assert_eq!(copy.profile, original.profile);
    device.touch(press(T::Open(1)));
    device.touch(press(T::Edit));
    device.touch(press(T::Tutor));
    device.touch(Command::CloseSettings);
    assert_eq!(device.settings().profiles.items[1].profile, copy.profile);
    device.touch(press(T::Edit));
    for field in [T::Tutor, T::Colour, T::Clock, T::Level] {
        device.touch(press(field));
    }
    device.touch(Command::SaveProfile);
    device.touch(press(T::Open(1)));
    device.touch(press(T::Rename));
    device.touch(press(T::Key(27)));
    device.touch(press(T::Key(2)));
    device.touch(Command::SaveProfile);
    let items = device.settings().profiles.items;
    assert_eq!(items[0], original);
    let edited = &items[1];
    assert_ne!(edited.name, copy.name);
    assert_ne!(edited.profile.clock, copy.profile.clock);
    assert_ne!(edited.profile.tutor, copy.profile.tutor);
    assert_ne!(edited.profile.color, copy.profile.color);
    assert_ne!(edited.profile.elo, copy.profile.elo);
    assert_eq!(device.session().game_id(), game);
    assert_eq!(device.ui().preferences(), &before);
    drop(device);
    let mut again = Setup::without_board(&card).start();
    assert_eq!(again.settings().profiles.items, items);
    again.touch(Command::OpenSettings);
    again.touch(Command::OpenProfiles);
    again.touch(press(T::Open(1)));
    again.touch(Command::PickProfile(1));
    assert_eq!(again.ui().current_profile().elo, edited.profile.elo);
    assert_eq!(again.ui().preferences(), &before);
}

#[test]
fn a_browser_write_invalidates_the_touchscreen_draft() {
    let card = Card::new("web-profile-conflict");
    let mut device = Setup::without_board(&card).start();
    device.touch(Command::OpenSettings);
    device.touch(Command::OpenProfiles);
    device.touch(Command::SaveProfile);
    device.touch(Command::Profile(ProfileTouch::Open(0)));
    device.touch(Command::Profile(ProfileTouch::Rename));
    device.touch(Command::Profile(ProfileTouch::Key(2)));
    let item = &device.settings().profiles.items[0];
    let rename = Asked::SaveProfile {
        revision: 1,
        name: "B90".to_string(),
        replaces: Some(item.name.clone()),
        profile: Box::new(item.profile.clone()),
    };
    assert_eq!(device.order(rename), Ok(Reply::Done));
    device.touch(Command::SaveProfile);
    assert_eq!(device.ui().profiles().len(), 1);
    assert_eq!(device.ui().profiles()[0].name, "B90");
}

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
        book_play: femtochess_web::api::BookOptions::default(),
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
fn a_damaged_profile_file_is_kept_aside() {
    const PROFILES: &str = "config/profiles.json";
    let card = Card::new("broken-profiles");
    card.write(PROFILES, "bad profile");
    let mut device = Setup::without_board(&card).start();
    device.touch(Command::OpenSettings);
    device.touch(Command::OpenProfiles);
    device.touch(Command::SaveProfile);
    assert_eq!(device.ui().profiles().len(), 1);
    assert_ne!(card.text(PROFILES), "bad profile");
    assert_eq!(card.text("config/profiles.json.bad"), "bad profile");
}
