//! The playing profiles, shared by the screen and the browser.

use femtochess_core::preferences::{ColorChoice, TutorLevel};
use femtochess_ui_model::Command;
use serde_json::json;

use crate::support::{Card, Setup};

#[test]
fn shared_profiles_survive_restart_and_only_start_replaces_play() {
    let card = Card::new("playing-profiles");
    let mut device = Setup::without_board(&card).start();
    let mut save = device.request("saveProfile");
    for (key, value) in [
        ("value", json!("Rapide [B90] {x}")),
        ("revision", json!(0)),
        ("engine", json!("HumanLike")),
        ("elo", json!(1650)),
        ("color", json!("Black")),
        ("clock", json!("5+3")),
        ("tutor", json!("mistakes")),
    ] {
        save[key] = value;
    }
    let before = device.ui().preferences().clone();
    assert!(device.guest(&save).is_null());
    assert_eq!(device.web(&save), json!(true));
    save["value"] = json!("Stale");
    assert!(device.web(&save).is_null());
    save["revision"] = json!(1);
    save["voicePack"] = json!("missing-voice");
    assert!(device.web(&save).is_null());
    save["voicePack"] = json!("");
    save["clock"] = json!("999999999999999999+0");
    assert!(device.web(&save).is_null());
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
