//! Consent, local saves and Lichess together, with no external network.
use femtochess_lichess::TOKEN_KEY;
use femtochess_platform::Secrets;
use femtochess_ui_model::{Account, Command, ShareMode, View};

use crate::support::{Card, Device, Lichess, Setup, SharedStore, Silent, network_of};

fn signed_in(card: &Card, store: &SharedStore, server: &Lichess) -> Device {
    card.add_engines();
    let mut setup = Setup::on(card).store(store);
    setup.capabilities.wifi = true;
    setup
        .secrets
        .set(TOKEN_KEY, "token")
        .expect("the fake accepts a token");
    setup.network = Some(network_of(Silent, server.clone()));
    let mut device = setup.play();
    device.until_lichess(|device| matches!(device.ui().lichess(), Account::SignedIn { .. }));
    device
}

fn choose(device: &mut Device, mode: ShareMode) {
    device.touch(Command::OpenSettings);
    device.touch(Command::OpenSharing);
    device.touch(Command::ChooseSharing(mode));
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
