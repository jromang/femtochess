//! The same player, selected through the screens or the paired browser.

use femtochess_core::interrupted;
use femtochess_core::shakmaty::Board;
use femtochess_platform::Store;
use femtochess_ui_model::{Command, PlayerStatus, View};
use femtochess_web::Job;
use femtochess_web::api::{Command as Asked, Reply, WebError};

use crate::support::{Card, Device, Setup, SharedStore};

fn active(device: &mut Device) -> String {
    device
        .state()
        .player
        .expect("paired browser on a device with a card")
}

fn ready(device: &mut Device) {
    device.until_told(|d| {
        d.ui()
            .local_players()
            .is_some_and(|p| p.status != PlayerStatus::Loading)
    });
    assert_eq!(
        device.ui().local_players().map(|p| p.status),
        Some(PlayerStatus::Ready)
    );
}

fn add(device: &mut Device, name: &str) {
    let current = active(device);
    assert_eq!(
        device.order(Asked::AddPlayer {
            current,
            name: name.into()
        }),
        Ok(Reply::Done)
    );
    ready(device);
}

#[test]
fn read_only_access_follows_only_the_player_who_granted_it() {
    let card = Card::new("web-readers");
    let store = SharedStore::default();
    let mut device = Setup::on(&card).store(&store).play();
    let first = active(&mut device);
    assert!(matches!(
        device.web(Job::LocalProgress {
            player: first.clone()
        }),
        Ok(Reply::Answer(_))
    ));
    add(&mut device, "Noé");
    for job in [
        Job::LocalFiles {
            player: first.clone(),
        },
        Job::LocalProgress { player: first },
    ] {
        assert_eq!(device.web(job), Err(WebError::StalePlayer));
    }
}

#[test]
fn the_screen_and_browser_switch_the_same_library_without_moving_old_files() {
    let card = Card::new("web-players");
    card.add_puzzle();
    card.write("config/puzzles.toml", "solved = 9\n");
    card.write(
        "config/rating.toml",
        "rating = 1410.0\ndeviation = 65.0\nvolatility = 0.06\ngames = 18\n",
    );
    card.write(
        "config/repertoires.toml",
        "[files.\"A.pgn\"]\nlines = 5\nknown = 2\n",
    );
    card.write("games/first.pgn", "1. d4 d5 *");
    let store = SharedStore::default();
    let mut device = Setup::on(&card).store(&store).play();
    assert!(device.state_for(true).player.is_none());
    let first = active(&mut device);
    add(&mut device, "Noé");
    let second = active(&mut device);
    assert_ne!(first, second);
    assert_eq!(device.ui().estimate().games, 0);
    assert_eq!(device.ui().puzzle_progress().map(|p| p.solved), Some(0));
    assert_eq!(device.ui().repertoires().of_file("A.pgn"), None);
    assert_eq!(
        device.web(Job::PlayerFiles {
            current: Some(first.clone())
        }),
        Err(WebError::StalePlayer)
    );
    assert_eq!(
        device.web(Job::PlayerFiles { current: None }),
        Err(WebError::StalePlayer)
    );
    assert_eq!(
        device.order(Asked::RenamePlayer {
            current: first,
            name: "Old".into()
        }),
        Err(WebError::StalePlayer)
    );
    assert_eq!(
        device.order(Asked::RenamePlayer {
            current: second,
            name: "Camille".into()
        }),
        Ok(Reply::Done)
    );
    ready(&mut device);
    let list = device.settings().players;
    assert_eq!(list.len(), 2);
    assert_eq!(list[1].name, "Camille");
    let current = active(&mut device);
    let Ok(Reply::Directory(Some(dir))) = device.web(Job::PlayerFiles {
        current: Some(current),
    }) else {
        panic!("a second player should have a separate library")
    };
    card.write(&format!("{dir}/config/puzzles.toml"), "solved = 5\n");
    device.touch(Command::OpenSettings);
    device.touch(Command::OpenPlayers);
    let View::Settings(rows) = device.view() else {
        panic!("a list of players")
    };
    assert_eq!(rows.rows.len(), 3);
    assert_eq!(rows.rows[1].label, "Camille");
    device.touch(Command::PickPlayer(0));
    ready(&mut device);
    assert_eq!(device.ui().estimate().games, 18);
    assert_eq!(device.ui().puzzle_progress().map(|p| p.solved), Some(9));
    assert!(device.ui().repertoires().of_file("A.pgn").is_some());
    device.touch(Command::PickPlayer(1));
    ready(&mut device);
    assert_eq!(device.ui().puzzle_progress().map(|p| p.solved), Some(5));
    drop(device);
    let mut again = Setup::on(&card).store(&store).play();
    assert_eq!(again.settings().players, list);
    assert_eq!(again.ui().puzzle_progress().map(|p| p.solved), Some(5));
    again.show(&Board::new());
    again.play("e2e4");
    again.until(|d| d.plies() == 1);
    let current = active(&mut again);
    assert_eq!(
        again.order(Asked::SelectPlayer {
            current,
            key: list[0].id.clone()
        }),
        Err(WebError::GameInProgress)
    );
    again.close();
    assert_eq!(card.game(), "1. d4 d5 *");
    assert!(
        card.files()
            .iter()
            .any(|(path, bytes)| path.starts_with(&format!("{dir}/games/"))
                && String::from_utf8_lossy(bytes).contains("[White \"Camille\"]"))
    );
}

#[test]
fn a_temporary_guest_has_neither_a_library_nor_a_resume_offer() {
    let card = Card::new("temporary-player");
    let store = SharedStore::default();
    let mut d = Setup::on(&card).store(&store).play();
    let current = active(&mut d);
    assert_eq!(
        d.order(Asked::SelectPlayer {
            current,
            key: "guest".into()
        }),
        Ok(Reply::Done)
    );
    ready(&mut d);
    assert!(d.ui().guest());
    let current = Some(active(&mut d));
    assert_eq!(
        d.web(Job::PlayerFiles { current }),
        Err(WebError::TemporaryGuest)
    );
    d.show(&Board::new());
    d.play("e2e4");
    d.until(|d| d.plies() == 1);
    d.close();
    assert!(card.games().is_empty());
    assert!(store.get(interrupted::KEY).is_none());
    drop(d);
    assert!(!Setup::on(&card).store(&store).play().ui().guest());
}

#[test]
fn invalid_or_duplicate_player_names_cannot_replace_the_list() {
    let card = Card::new("bad-player");
    let mut d = Setup::on(&card).play();
    add(&mut d, "Sasha");
    let current = active(&mut d);
    let before = card.files();
    for label in ["  ", "Guest", "a\nb", "a\"b", "[name]", &"x".repeat(33)] {
        assert_eq!(
            d.order(Asked::AddPlayer {
                current: current.clone(),
                name: label.into()
            }),
            Err(WebError::InvalidPlayerName)
        );
    }
    assert_eq!(
        d.order(Asked::AddPlayer {
            current,
            name: " SASHA ".into()
        }),
        Err(WebError::NameTaken)
    );
    assert_eq!(card.files(), before);
}
