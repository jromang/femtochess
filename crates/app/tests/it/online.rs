//! A game on Lichess, played on the e-board.

use femtochess_core::session::Phase;
use femtochess_core::shakmaty::Board;
use femtochess_lichess::TOKEN_KEY;
use femtochess_platform::Secrets;
use femtochess_ui_model::Command;

use crate::support::{Card, Device, Lichess, Setup, Silent, network_of};

/// The player's move goes from the e-board to Lichess, the opponent's comes back lit on it; the
/// game resigned, Lichess ends it, and it is saved as lost.
#[test]
fn a_game_on_lichess_is_played_on_the_board() {
    let card = Card::new("online");
    let mut setup = Setup::on(&card);
    setup.capabilities.wifi = true;
    setup.secrets.set(TOKEN_KEY, "token").expect("kept");
    setup.network = Some(network_of(Silent, Lichess::default()));
    let mut device = setup.start();
    device.show(&Board::new());
    device.play_online();
    device.until(Device::players_turn);
    device.play("e2e4");
    device.until(|device| device.plies() == 1);
    device.until_lichess(Device::engine_moved);
    assert_eq!(device.board_lights().len(), 2, "e7 and e5");
    device.play_engines_move();
    device.until(Device::players_turn);
    assert_eq!(device.plies(), 2);
    // Asked twice.
    device.touch(Command::Resign);
    assert!(device.players_turn());
    device.touch(Command::Resign);
    device.until_lichess(|device| matches!(device.session().phase(), Phase::Over(_)));
    let pgn = card.game();
    assert!(pgn.contains("[White \"Me\"]"), "{pgn}");
    assert!(pgn.trim_end().ends_with("1. e4 e5 0-1"), "{pgn}");
}

/// The account's rating, once Lichess gives it, is the one Maia plays against.
#[test]
fn maia_plays_against_the_rating_on_lichess() {
    let card = Card::new("online-rating");
    card.add_engines();
    let mut setup = Setup::on(&card);
    setup.capabilities.wifi = true;
    setup.secrets.set(TOKEN_KEY, "token").expect("kept");
    setup.network = Some(network_of(Silent, Lichess::default()));
    let mut device = setup.start();
    device.cast.settle();
    assert_eq!(device.cast.option("Maia", "OppoElo"), Some("1500".into()));
    device.until_lichess(|device| device.ui().player_rating().elo == 1720);
    device.cast.settle();
    assert_eq!(device.cast.option("Maia", "OppoElo"), Some("1720".into()));
}
