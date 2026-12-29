//! Consent, local saves and Lichess together, with no external network.
use std::time::Duration;

use femtochess_core::preferences::ColorChoice;
use femtochess_ui_model::{Command, ShareMode, View};
use femtochess_web::api::{Broadcast, Command as Asked, Side, WebError};

use crate::support::{Card, Device, Lichess, Setup, SharedStore};

fn signed_in(card: &Card, store: &SharedStore, server: &Lichess) -> Device {
    card.add_engines();
    server.signed_in(Setup::on(card).store(store))
}

fn choose(device: &mut Device, mode: ShareMode) {
    device.touch(Command::OpenSettings);
    device.touch(Command::OpenSharing);
    let View::Settings(page) = device.view() else {
        panic!("a signed-in player can choose a sharing mode");
    };
    for choice in [ShareMode::Never, ShareMode::Ask, ShareMode::Always] {
        let row = page
            .rows
            .iter()
            .find(|row| row.command == Command::ChooseSharing(choice))
            .expect("a row for each choice");
        assert_eq!(row.enabled, choice != device.ui().share_mode());
        if choice == ShareMode::Always {
            assert!(!row.hint.is_empty());
        }
    }
    device.touch(Command::ChooseSharing(mode));
}

#[test]
fn two_players_can_broadcast_and_revoke_from_the_device() {
    let card = Card::new("broadcast-pair");
    let server = Lichess::default();
    let mut device = signed_in(&card, &SharedStore::default(), &server);
    for accept in [false, true] {
        device.touch(Command::OpenNewGame);
        device.touch(Command::TwoPlayers);
        assert!(matches!(device.view(), View::NewGame(v) if v.broadcast.is_some()));
        device.touch(Command::ToggleBroadcast);
        device.touch(Command::Start);
        assert!(device.session().two_players());
        assert_eq!(device.state().broadcast, Some(Broadcast::Confirm));
        assert_eq!(server.tournaments(), 0);
        device.touch(if accept {
            Command::LichessAction
        } else {
            Command::CloseLichess
        });
    }
    device.until_lichess(|d| matches!(d.view(), View::Lichess(v) if v.qr.is_some()));
    assert_eq!(server.tournaments(), 1);
    device.touch(Command::CloseLichess);
    device.play("e2e4");
    device.until(|d| d.plies() == 1);
    device.play("e7e5");
    device.until(|d| d.plies() == 2);
    device.until_told(|_| {
        server
            .scores()
            .iter()
            .any(|score| score.contains("1. e4 e5"))
    });
    assert!(
        server
            .scores()
            .iter()
            .all(|score| !score.contains("Type \"program\""))
    );
    device.touch(Command::OpenMore);
    assert!(
        matches!(device.view(), View::Game(v) if v.menu.iter().any(|row| row.command == Command::ShowBroadcast))
    );
    device.touch(Command::ShowBroadcast);
    assert!(matches!(device.view(), View::Lichess(v) if v.qr.is_some()));
    device.touch(Command::LichessAction);
    assert_eq!(device.state().broadcast, None);
    assert!(device.players_turn());
}

#[test]
fn duo_broadcasts_follow_both_clocks_and_stop_for_either_player() {
    for (choice, side) in [
        (ColorChoice::White, Side::White),
        (ColorChoice::Black, Side::Black),
    ] {
        let card = Card::new("duo-clocks");
        let server = Lichess::default();
        let mut device = signed_in(&card, &SharedStore::default(), &server);
        device.touch(Command::OpenNewGame);
        device.touch(Command::TwoPlayers);
        device.touch(Command::Color(choice));
        device.touch(Command::ToggleBroadcast);
        device.touch(Command::Start);
        assert_eq!(device.state().human, side);
        assert_eq!(device.state().broadcast, Some(Broadcast::Confirm));
        assert_eq!(server.tournaments(), 0);
        device.touch(Command::LichessAction);
        device.until_lichess(|d| matches!(d.view(), View::Lichess(v) if v.qr.is_some()));
        device.touch(Command::CloseLichess);

        for (ply, uci, running) in [(1, "e2e4", Side::Black), (2, "e7e5", Side::White)] {
            device.play(uci);
            device.until(|d| d.plies() == ply);
            let before = device.state();
            assert_eq!(before.running, Some(running));
            let mut expected = before.clock;
            expected[usize::from(u8::from(running))] -= 2000;
            device.pass(Duration::from_secs(2));
            assert_eq!(device.state().clock, expected);
        }
        device.until_told(|_| server.scores().iter().any(|pgn| pgn.contains("1. e4 e5")));
        device
            .order(Asked::StopBroadcast)
            .expect("a live Duo game can stop sharing");
        assert_eq!(device.state().broadcast, None);
        let sent = server.scores();
        device.play("g1f3");
        device.until(|d| d.plies() == 3);
        device.pass(Duration::from_secs(5));
        assert_eq!(device.state().running, Some(Side::Black));
        assert_eq!(server.scores(), sent);
    }
}

#[test]
fn live_games_require_a_separate_device_confirmation_and_stop_on_request() {
    let card = Card::new("broadcast");
    let server = Lichess::default();
    let mut device = signed_in(&card, &SharedStore::default(), &server);
    let prepare = |delay_seconds| Asked::PrepareBroadcast {
        title: "Open".into(),
        round: "First".into(),
        delay_seconds,
    };
    assert_eq!(device.state().broadcast, Some(Broadcast::Available));
    assert!(matches!(
        device.order(prepare(3601)),
        Err(WebError::InvalidBroadcast)
    ));
    device
        .order(prepare(60))
        .expect("local game at the first move");
    assert_eq!(device.state().broadcast, Some(Broadcast::Confirm));
    device.touch(Command::CloseLichess);
    assert_eq!(server.tournaments(), 0);
    device.order(prepare(60)).expect("a new proposal");
    device.touch(Command::LichessAction);
    device.until_lichess(|d| matches!(d.view(),View::Lichess(v) if v.qr.is_some()));
    assert_eq!(server.tournaments(), 1);
    assert!(matches!(device.state().broadcast, Some(Broadcast::Live(_))));
    assert_eq!(device.state_for(true).broadcast, None);
    let before_move = device.anchor();
    let mut previous = before_move.clone();
    previous.id = previous.id.wrapping_sub(1);
    assert!(matches!(
        device.order_for(&previous, Asked::StopBroadcast),
        Err(WebError::StaleGame)
    ));
    device.touch(Command::CloseLichess);
    device.play("e2e4");
    device.until(Device::engine_moved);
    device.until_told(|_| !server.scores().is_empty());
    let scores = server.scores();
    assert!(scores[0].contains("1. e4"));
    assert!(!scores[0].contains('{'));
    device
        .order_for(&before_move, Asked::StopBroadcast)
        .expect("consent may be revoked even if a move arrived first");
    assert_eq!(device.state().broadcast, None);
    assert!(matches!(device.order(prepare(0)), Err(WebError::BoardBusy)));
    device.play_engines_move();
    device.until(Device::players_turn);
    assert_eq!(server.scores(), scores);
    assert_eq!(server.imports(), 0);
}

fn finish(device: &mut Device) {
    device.touch(Command::CloseSettings);
    device.touch(Command::CloseSettings);
    device.play("e2e4");
    device.until(Device::engine_moved);
    device.play_engines_move();
    device.until(Device::players_turn);
    device.end_the_game();
}

fn link(device: &mut Device) {
    device.until_lichess(|d| matches!(d.view(), View::Lichess(v) if v.qr.is_some()));
    let View::Lichess(v) = device.view() else {
        panic!("QR view")
    };
    assert_eq!(v.address, "https://lichess.org/aBCd12Ef");
    assert!(v.action.is_none());
    device.touch(Command::CloseLichess);
}

#[test]
fn asking_allows_cancellation_and_the_saved_game_can_be_sent_later() {
    let card = Card::new("share-once");
    let server = Lichess::default();
    let mut device = signed_in(&card, &SharedStore::default(), &server);
    assert_eq!(device.ui().share_mode(), ShareMode::Never);
    choose(&mut device, ShareMode::Ask);
    assert_eq!(device.ui().share_mode(), ShareMode::Ask);
    finish(&mut device);
    assert!(matches!(device.view(), View::Lichess(v) if v.action.is_some() && v.qr.is_none()));
    device.touch(Command::CloseLichess);
    assert_eq!(server.imports(), 0);
    device.touch(Command::OpenGames);
    device.touch(Command::PickGame(0));
    assert!(
        matches!(device.view(), View::Replay(v) if v.actions.iter().any(|a| a.command == Command::ShareGame))
    );
    device.touch(Command::ShareGame);
    assert!(matches!(device.view(), View::Lichess(v) if v.action.is_some()));
    device.touch(Command::LichessAction);
    link(&mut device);
    assert_eq!(server.imports(), 1);
}

#[test]
fn automatic_sharing_requires_confirmation_and_is_kept_on_the_device() {
    let card = Card::new("share-always");
    let server = Lichess::default();
    let store = SharedStore::default();
    let mut device = signed_in(&card, &store, &server);
    choose(&mut device, ShareMode::Always);
    assert_eq!(device.ui().share_mode(), ShareMode::Never);
    device.touch(Command::CloseLichess);
    assert_eq!(device.ui().share_mode(), ShareMode::Never);
    device.touch(Command::ChooseSharing(ShareMode::Always));
    device.touch(Command::LichessAction);
    assert_eq!(device.ui().share_mode(), ShareMode::Always);
    finish(&mut device);
    link(&mut device);
    device.close();
    let mut again = signed_in(&card, &store, &server);
    assert_eq!(again.ui().share_mode(), ShareMode::Always);
    choose(&mut again, ShareMode::Never);
    assert_eq!(again.ui().share_mode(), ShareMode::Never);
    assert_eq!(server.imports(), 1);
}

#[test]
fn incomplete_online_and_guest_records_have_no_send_action() {
    for (name, site, player, result) in [
        ("open", "FemtoChess", "Camille", "*"),
        ("guest", "FemtoChess", "Guest", "1-0"),
        ("online", "https://lichess.org/abc", "Camille", "1-0"),
    ] {
        let card = Card::new(name);
        let text = format!(
            "[Site \"{site}\"]\n[White \"{player}\"]\n[BlackType \"program\"]\n[Result \"{result}\"]\n\n1. e4 {result}\n"
        );
        card.write("games/game-0001.pgn", text);
        let server = Lichess::default();
        let mut device = signed_in(&card, &SharedStore::default(), &server);
        device.touch(Command::OpenGames);
        device.touch(Command::PickGame(0));
        device.touch(Command::ShareGame);
        assert!(
            matches!(device.view(), View::Replay(v) if !v.actions.iter().any(|a| a.command == Command::ShareGame))
        );
        assert_eq!(server.imports(), 0);
    }
}
