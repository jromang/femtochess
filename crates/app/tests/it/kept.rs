//! The player's files: a damaged one is kept aside and told, a replacement that a power cut stopped
//! is finished.

use femtochess_core::estimate;
use femtochess_core::interrupted;
use femtochess_core::preferences::{self, Preferences};
use femtochess_core::puzzle;
use femtochess_core::repertoire;
use femtochess_platform::Store;
use femtochess_ui_model::Command;

use crate::support::{Card, Device, Setup, SharedStore};

/// What Home says of files kept aside: their names, whatever the language's words around them.
fn told(device: &Device) -> String {
    let notice = device.ui().notice(device.now());
    notice.unwrap_or_default().to_string()
}

/// The settings' other values apply. The damaged file stays until the settings change, and is told
/// once.
#[test]
fn damaged_settings_are_kept_aside() {
    let card = Card::new("damaged-settings");
    let good = Preferences {
        elo: 1900,
        language: "fr".into(),
        ..Preferences::default()
    };
    let damaged = good.to_toml().replace("book = ", "book = \"My \"best\" ");
    card.write(preferences::PATH, &damaged);
    let device = Setup::without_board(&card).start();
    let read = device.ui().preferences();
    assert_eq!((read.elo, read.language.as_str()), (1900, "fr"));
    assert!(told(&device).contains("settings.toml.bad"));
    assert_eq!(card.text("config/settings.toml.bad"), damaged);
    assert_eq!(card.text(preferences::PATH), damaged);
    drop(device);

    let mut device = Setup::without_board(&card).start();
    assert_eq!(told(&device), "");
    device.touch(Command::OpenNewGame);
    device.touch(Command::SetElo(1250));
    device.touch(Command::Start);
    assert_eq!(card.preferences().elo, 1250);
    assert_eq!(card.preferences().language, "fr");
    assert_eq!(card.text("config/settings.toml.bad"), damaged);
}

/// Every other file: none is lost without a copy. Home names the first and counts the others.
#[test]
fn damaged_progress_is_kept_aside() {
    let card = Card::new("damaged-progress");
    card.add_puzzle();
    let paths = [estimate::PATH, puzzle::PATH, repertoire::PATH];
    for path in paths {
        // A sector of something else, not even text.
        card.write(path, b"\xff\xfe\x00 = [");
    }
    let device = Setup::without_board(&card).start();
    for path in paths {
        let aside = format!("{path}.bad");
        assert_eq!(card.files()[&aside], b"\xff\xfe\x00 = [");
    }
    let told = told(&device);
    assert!(told.contains("rating.toml.bad"), "{told}");
    assert!(told.ends_with("+2"), "{told}");
}

/// A game in progress that cannot be read back leaves the store for the card.
#[test]
fn a_damaged_game_in_progress_is_kept_on_the_card() {
    let card = Card::new("damaged-game");
    let mut store = SharedStore::default();
    let kept = b"version = 1\nmoves = \"e2e5\"\n";
    store.set(interrupted::KEY, kept).expect("kept");
    let device = Setup::on(&card).store(&store).start();
    assert!(device.session().interrupted_offer().is_none());
    assert_eq!(card.files()["config/game.toml.bad"], kept);
    assert!(store.get(interrupted::KEY).is_none());
    assert!(told(&device).contains("game.toml.bad"));
}

/// The old file moved away and the new one not there yet: the start takes the new one.
#[test]
fn a_replacement_cut_by_a_power_cut_is_finished() {
    let card = Card::new("cut-replacement");
    let settings = |elo| Preferences {
        elo,
        ..Preferences::default()
    };
    card.write("config/settings.toml.replaced", settings(1100).to_toml());
    card.write("config/settings.toml.part", settings(1200).to_toml());
    let device = Setup::without_board(&card).start();
    assert_eq!(device.ui().preferences().elo, 1200);
    assert_eq!(told(&device), "");
    drop(device);
    let files = card.files();
    assert_eq!(files.keys().collect::<Vec<_>>(), [preferences::PATH]);
}
