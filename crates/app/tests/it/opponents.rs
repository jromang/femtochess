//! The opponents and the engines behind them: built, put away, brought back; hints; a computer of
//! the network, in reach or not.

use std::time::Duration;

use femtochess_app::Makers;
use femtochess_core::commands::Mode;
use femtochess_core::preferences::{Opponent, Preferences};
use femtochess_core::session::Phase;
use femtochess_core::shakmaty::{CastlingMode, Position};
use femtochess_engines::provisional::Provisional;
use femtochess_platform::{MemorySecrets, Secrets};
use femtochess_ui_model::{Command, View, text};
use serde_json::json;

use crate::support::{Card, Device, Failing, Human, Plain, Setup, capabilities};

/// A device on `card`, with Maia, Gaia and Turochamp, `opponent` playing.
fn against(card: &Card, opponent: Opponent) -> Setup<'_> {
    card.add_engines();
    card.prefer(&Preferences {
        opponent,
        ..Preferences::default()
    });
    Setup::on(card)
}

fn hinted(device: &Device) -> bool {
    device.ui().hint_move(device.session()).is_some()
}

/// The computer of the network chosen, its pairing's token in the secrets, and the strong
/// opponent; a device without Wi-Fi keeps them through a save of another preference (Maia plays,
/// no computer is used), and uses them again once Wi-Fi is up, or on a device that has it.
#[test]
fn a_start_without_the_network_keeps_the_computer_chosen() {
    /// The computer's engine, until it says its name.
    const COMPUTERS: &str = "Engine";
    let card = Card::new("computer");
    card.write("engines/maia3/maia3-5m.safetensors", "a stand-in");
    let computer = ("b1d9e".to_string(), "Study PC".to_string());
    card.prefer(&Preferences {
        computer: Some(computer.clone()),
        opponent: Opponent::Strong,
        ..Preferences::default()
    });
    let mut secrets = MemorySecrets::default();
    secrets
        .set(&femtochess_remote::service::token_key("b1d9e"), "token")
        .expect("kept");
    let device_on = |wifi| {
        let mut setup = Setup::without_board(&card).engines(|cast| Makers {
            // No network on the card: there is no Gaia to build.
            gaia: Makers::default().gaia,
            ..cast.makers(Human::maia, Plain::gaia)
        });
        setup.capabilities.wifi = wifi;
        setup.secrets = secrets.clone();
        setup.start()
    };

    let mut device = device_on(false);
    assert!(!device.capabilities().wifi);
    assert_eq!(device.opponent(), "Maia 1500", "Maia in Gaia's place");
    assert_eq!(device.ui().preferences().computer, Some(computer.clone()));
    assert_eq!(device.ui().preferences().opponent, Opponent::Strong);
    // Another preference changed: the file keeps the computer and the strong opponent.
    device.touch(Command::ToggleHumanTime);
    let saved = card.preferences();
    assert!(!saved.human_time);
    assert_eq!(saved.computer, Some(computer.clone()));
    assert_eq!(saved.opponent, Opponent::Strong);
    // A new game against Maia a level up, the strong opponent not offered on New game: the
    // strong one stays chosen.
    device.touch(Command::OpenNewGame);
    device.touch(Command::Stronger);
    device.touch(Command::Start);
    let saved = card.preferences();
    assert_eq!(saved.elo, Preferences::default().elo + 100);
    assert_eq!(saved.opponent, Opponent::Strong);
    assert_eq!(device.opponent(), "Maia 1600");

    // Wi-Fi up late: its services start, and the computer is used again, in Gaia's place.
    let mut with_wifi = capabilities(false);
    with_wifi.wifi = true;
    device.set_capabilities(with_wifi);
    assert!(device.capabilities().wifi && device.ui().capabilities().wifi);
    assert_eq!(device.web(&json!({"op":"settings"}))["lichess"], true);
    assert!(device.wifi().is_some());
    assert_eq!(device.opponent(), COMPUTERS);
    // Lost again: kept, unused.
    device.set_capabilities(capabilities(false));
    assert_eq!(device.opponent(), "Maia 1600");
    assert_eq!(device.ui().preferences().computer, Some(computer));
    drop(device);

    // The same card in a device with Wi-Fi: used from the start.
    assert_eq!(device_on(true).opponent(), COMPUTERS);
}

/// A file in the place of Gaia's network that is not its network (another network's, a copy cut
/// short): Gaia is not offered and Maia plays in its place, as without the file; the strong
/// opponent stays chosen.
#[test]
fn a_file_that_is_not_gaias_network_leaves_gaia_out() {
    let card = Card::new("not-gaia");
    card.prefer(&Preferences {
        opponent: Opponent::Strong,
        ..Preferences::default()
    });
    card.write(femtochess_gaia::NETWORK, "not a network");
    let device = Setup::without_board(&card)
        .engines(|_| Makers::default())
        .start();
    assert!(!device.ui().offered().contains(&Opponent::Strong));
    assert_eq!(
        device.opponent(),
        Provisional::NAME,
        "Maia's place, without its weights"
    );
    assert_eq!(device.ui().preferences().opponent, Opponent::Strong);
}

/// A computer lost during its engine's search ends no game: the game waits and says so, asks
/// again, and goes on once the computer answers.
#[test]
fn an_engine_out_of_reach_does_not_lose_the_game() {
    let card = Card::new("out-of-reach");
    let mut device = against(&card, Opponent::HumanLike)
        .engines(|cast| cast.makers(|| Failing::maia(1), Plain::gaia))
        .play();
    device.play("e2e4");
    device.until(|device| device.session().engine_lost());
    assert_eq!(device.session().phase(), Phase::EngineThinking);
    let View::Game(view) = device.view() else {
        panic!("the game's screen");
    };
    let language = device.ui().language();
    assert_eq!(view.detail, text::engine_lost(language, device.opponent()));
    assert!(!view.hurry);

    device.pass(Duration::from_secs(4));
    assert_eq!(device.cast.asked("Maia"), 1, "not at once");
    device.until(Device::engine_moved);
    assert_eq!(device.cast.asked("Maia"), 2);
    assert!(!device.session().engine_lost());
}

/// The engine's answer waits, on the device's clock, for the least time it seems to think; not
/// when the player wants its move at once.
#[test]
fn an_answer_found_at_once_waits_unless_the_player_hurries_it() {
    use femtochess_app::MIN_THINKING;
    let card = Card::new("thinking");
    let mut device = against(&card, Opponent::HumanLike).play();
    device.play("e2e4");
    device.pass(Duration::ZERO);
    assert_eq!(device.cast.asked("Maia"), 1);
    device.pass(MIN_THINKING.saturating_sub(Duration::from_millis(1)));
    assert_eq!(device.session().phase(), Phase::EngineThinking);
    device.pass(Duration::from_millis(1));
    assert!(device.engine_moved());

    device.play_engines_move();
    device.pass(Duration::ZERO);
    let m = device.session().game().current().legal_moves()[0];
    device.play(&m.to_uci(CastlingMode::Standard).to_string());
    device.pass(Duration::ZERO);
    device.pass(Duration::ZERO);
    assert_eq!(device.session().phase(), Phase::EngineThinking);
    device.touch(Command::MoveNow);
    device.pass(Duration::ZERO);
    assert!(device.engine_moved());
}

/// A hint during a game against Maia: Maia is put away before Gaia is built for it, and comes
/// back once the hint is given, Gaia gone first; never both at once. Maia then plays its move.
#[test]
fn a_hint_against_maia_puts_maia_away_for_gaia() {
    let card = Card::new("hint");
    let mut device = against(&card, Opponent::HumanLike).play();
    assert_eq!(device.cast.events(), ["Maia built"]);
    device.touch(Command::Hint);
    assert!(device.game_pgn().contains("[FemtoAids \"hint\"]"));
    device.until(hinted);
    let events = [
        "Maia built",
        "Maia dropped",
        "Gaia built",
        "Gaia dropped",
        "Maia built",
    ];
    assert_eq!(device.cast.events(), events);
    // Maia plays: no engine built or dropped for it.
    device.play("e2e4");
    device.until(Device::engine_moved);
    assert_eq!(device.cast.events(), events);
    assert_eq!(device.cast.most(), 1);
}

/// Gaia watching a game against Maia (the analysis mode): Maia is put away once for it, Gaia
/// analyses every move without being built again, and Maia comes back when Gaia no longer
/// watches. Put away again for a hint, Maia is asked for its move before the hint comes: Gaia goes
/// at once, and is not built again.
#[test]
fn gaia_watching_a_game_against_maia_takes_its_place_once() {
    let card = Card::new("watching");
    let mut device = against(&card, Opponent::HumanLike).play();
    device.touch(Command::SetMode(Mode::Analysis));
    for (i, uci) in ["e2e4", "e7e5", "g1f3"].into_iter().enumerate() {
        device.play(uci);
        device.until(|device| device.plies() == i + 1);
    }
    let away = ["Maia built", "Maia dropped", "Gaia built"];
    assert_eq!(device.cast.events(), away);
    assert!(device.cast.asked("Gaia") >= 4, "each position analysed");
    // Back to a game against Maia, its move to play: Gaia goes, Maia comes back and moves.
    device.touch(Command::SetMode(Mode::Normal));
    device.until(Device::engine_moved);
    assert_eq!(device.cast.events()[..3], away);
    assert_eq!(device.cast.events()[3..], ["Gaia dropped", "Maia built"]);
    // The hint does not come before the player moves.
    device.play_engines_move();
    device.until(Device::players_turn);
    device.cast.hold("Gaia");
    device.touch(Command::Hint);
    assert!(device.cast.holds_one());
    assert_eq!(device.cast.events()[5..], ["Maia dropped", "Gaia built"]);
    let m = device.session().game().current().legal_moves()[0];
    device.play(&m.to_uci(CastlingMode::Standard).to_string());
    device.until(Device::engine_moved);
    assert_eq!(device.cast.events()[7..], ["Gaia dropped", "Maia built"]);
    assert_eq!(device.cast.most(), 1, "{:?}", device.cast.events());
}

/// The opponent changed: the old engine goes before the new one is built, the analysing Gaia too
/// before Maia; a Gaia opponent is its own analyst (a hint builds nothing); a vintage machine,
/// small, stays when Gaia is built to give a hint.
#[test]
fn a_new_opponent_is_built_once_the_old_one_is_gone() {
    let card = Card::new("opponents");
    let mut device = against(&card, Opponent::Strong).play();
    assert_eq!(device.cast.events(), ["Gaia built"]);
    device.touch(Command::Hint);
    device.until(hinted);
    let events = device.cast.events();
    assert_eq!(events, ["Gaia built"], "Gaia gives its own hints");
    device.new_game_against(Opponent::Vintage);
    assert_eq!(device.cast.events(), ["Gaia built", "Gaia dropped"]);
    // A hint against Turochamp: Gaia is built for it, Turochamp stays.
    device.touch(Command::Hint);
    device.until(hinted);
    assert_eq!(device.opponent(), femtochess_retro::turochamp::NAME);
    assert_eq!(device.cast.events()[2..], ["Gaia built"]);
    // Maia now: the analysing Gaia goes first.
    device.new_game_against(Opponent::HumanLike);
    assert_eq!(device.cast.events()[3..], ["Gaia dropped", "Maia built"]);
    assert_eq!(device.opponent(), "Maia 1500");
    // And Gaia again in Maia's place: Maia goes first.
    device.new_game_against(Opponent::Strong);
    assert_eq!(device.cast.events()[5..], ["Maia dropped", "Gaia built"]);
    assert_eq!(device.opponent(), "Gaia");
    assert_eq!(device.cast.most(), 1, "{:?}", device.cast.events());
}

/// Where Maia and Gaia fit together (the PC, the CoreP4X with Maia in int8): a hint against Maia
/// builds Gaia beside it, Maia never dropped nor read again; Maia then plays at once, and a second
/// hint asks the same Gaia.
#[test]
fn a_hint_against_maia_keeps_maia_where_both_fit() {
    let card = Card::new("hint-together");
    let mut device = against(&card, Opponent::HumanLike).together(true).play();
    assert_eq!(device.cast.events(), ["Maia built"]);
    device.touch(Command::Hint);
    device.until(hinted);
    let both = ["Maia built", "Gaia built"];
    assert_eq!(device.cast.events(), both, "Maia stays beside Gaia");
    // Maia plays: nothing built or dropped for it.
    device.play("e2e4");
    device.until(Device::engine_moved);
    device.play_engines_move();
    device.until(Device::players_turn);
    assert!(!hinted(&device));
    // Another hint: the same Gaia.
    device.touch(Command::Hint);
    device.until(hinted);
    assert_eq!(device.cast.asked("Gaia"), 2);
    assert_eq!(device.cast.events(), both);
    assert_eq!(device.cast.most(), 2, "together");
}

/// Where both fit, Gaia watching a game against Maia (the analysis mode) is built beside Maia,
/// which stays: back to the game, Maia plays without being read again.
#[test]
fn gaia_watching_a_game_against_maia_stays_beside_it_where_both_fit() {
    let card = Card::new("watching-together");
    let mut device = against(&card, Opponent::HumanLike).together(true).play();
    device.touch(Command::SetMode(Mode::Analysis));
    for (i, uci) in ["e2e4", "e7e5", "g1f3"].into_iter().enumerate() {
        device.play(uci);
        device.until(|device| device.plies() == i + 1);
    }
    let both = ["Maia built", "Gaia built"];
    assert_eq!(device.cast.events(), both, "Maia stays");
    device.touch(Command::SetMode(Mode::Normal));
    device.until(Device::engine_moved);
    assert_eq!(device.cast.events(), both);
    assert_eq!(device.cast.most(), 2, "together");
}

/// Where both fit, a new opponent: the old one goes first, and the analysing Gaia before Gaia
/// (one Gaia at a time) but not before Maia, beside which it stays.
#[test]
fn a_new_opponent_where_both_fit() {
    let card = Card::new("opponents-together");
    let mut device = against(&card, Opponent::Vintage).together(true).play();
    assert!(device.cast.events().is_empty(), "Turochamp is small");
    // A hint against Turochamp: Gaia built beside it.
    device.touch(Command::Hint);
    device.until(hinted);
    assert_eq!(device.cast.events(), ["Gaia built"]);
    // Maia now: the analysing Gaia stays beside it.
    device.new_game_against(Opponent::HumanLike);
    let events = device.cast.events();
    assert_eq!(events, ["Gaia built", "Maia built"], "Gaia stays");
    // Gaia in Maia's place: Maia goes, and the analysing Gaia before the new one.
    device.new_game_against(Opponent::Strong);
    assert_eq!(
        device.cast.events()[2..],
        ["Maia dropped", "Gaia dropped", "Gaia built"]
    );
    assert_eq!(device.cast.most(), 2, "{:?}", device.cast.events());
}
