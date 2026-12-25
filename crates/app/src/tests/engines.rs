use super::support::*;
use super::*;

/// The computer of the network chosen, its pairing's token in the secrets, and the strong
/// opponent; a device without Wi-Fi keeps them through a save of another preference (Maia plays,
/// no computer is used), and uses them again once Wi-Fi is up, or on a device that has it.
#[test]
fn a_start_without_the_network_keeps_the_computer_chosen() {
    let card = empty_card("computer");
    let computer = ("b1d9e".to_string(), "Study PC".to_string());
    let chosen = Preferences {
        computer: Some(computer.clone()),
        opponent: Opponent::Strong,
        ..Preferences::default()
    };
    std::fs::create_dir_all(card.join("config")).expect("a folder");
    std::fs::write(card.join(preferences::PATH), chosen.to_toml()).expect("written");
    let mut secrets = SharedSecrets::default();
    secrets
        .set(&femtochess_remote::service::token_key("b1d9e"), "token")
        .expect("kept");
    let used = |app: &App| app.engines.computer.as_ref().map(|c| c.0.clone());

    let mut app = app_on_network(&card, &secrets, capabilities(false));
    assert!(!app.capabilities().wifi);
    assert_eq!(used(&app), None, "no network: not used");
    assert_eq!(
        app.kind.0,
        Opponent::HumanLike,
        "Maia plays in Gaia's place"
    );
    assert_eq!(app.ui().preferences().computer, Some(computer.clone()));
    assert_eq!(app.ui().preferences().opponent, Opponent::Strong);
    // Another preference changed: the file keeps the computer and the strong opponent.
    app.command(Command::ToggleHumanTime);
    let saved = card_preferences(&card);
    assert!(!saved.human_time);
    assert_eq!(saved.computer, Some(computer.clone()));
    assert_eq!(saved.opponent, Opponent::Strong);
    // A new game against Maia a level up, the strong opponent not offered on New game: the
    // strong one stays chosen.
    app.command(Command::OpenNewGame);
    app.command(Command::Stronger);
    app.command(Command::Start);
    let saved = card_preferences(&card);
    assert_eq!(saved.elo, Preferences::default().elo + 100);
    assert_eq!(saved.opponent, Opponent::Strong);
    assert_eq!(app.kind.0, Opponent::HumanLike);

    // Wi-Fi up late: its services start, and the computer is used again, in Gaia's place.
    let mut with_wifi = capabilities(false);
    with_wifi.wifi = true;
    app.set_capabilities(with_wifi.clone());
    assert!(app.capabilities().wifi && app.ui().capabilities().wifi);
    assert!(app.lichess.is_some() && app.wifi().is_some());
    assert_eq!(used(&app), Some(computer.0.clone()));
    assert_eq!(app.kind.0, Opponent::Strong);
    // Lost again: kept, unused.
    app.set_capabilities(capabilities(false));
    assert_eq!(used(&app), None);
    assert_eq!(app.ui().preferences().computer, Some(computer.clone()));
    drop(app);

    // The same card in a device with Wi-Fi: used from the start.
    let app = app_on_network(&card, &secrets, with_wifi);
    assert_eq!(used(&app), Some(computer.0.clone()));
    assert_eq!(app.kind.0, Opponent::Strong);
    let _ = std::fs::remove_dir_all(card);
}

/// A file in the place of Gaia's network that is not its network (another network's, a copy cut
/// short): Gaia is not offered and Maia plays in its place, as without the file; the strong
/// opponent stays chosen.
#[test]
fn a_file_that_is_not_gaias_network_leaves_gaia_out() {
    let card = empty_card("not-gaia");
    let chosen = Preferences {
        opponent: Opponent::Strong,
        ..Preferences::default()
    };
    std::fs::create_dir_all(card.join("config")).expect("a folder");
    std::fs::write(card.join(preferences::PATH), chosen.to_toml()).expect("written");
    let network = card.join(femtochess_gaia::NETWORK);
    std::fs::create_dir_all(network.parent().expect("its folder")).expect("a folder");
    std::fs::write(&network, b"not a network").expect("written");
    let app = app(&card, SharedStore::default(), None);
    assert!(app.engines.gaia_network().exists() && !app.engines.has_gaia());
    assert_eq!(
        app.kind.0,
        Opponent::HumanLike,
        "Maia plays in Gaia's place"
    );
    assert_eq!(app.ui().preferences().opponent, Opponent::Strong);
    let _ = std::fs::remove_dir_all(card);
}

/// An engine whose computer answers only once `failures` searches have failed.
struct Failing {
    failures: usize,
    engine: femtochess_engines::provisional::Provisional,
    failed: bool,
}

impl Engine for Failing {
    fn name(&self) -> &'static str {
        "Failing"
    }

    fn go(
        &mut self,
        position: &femtochess_core::shakmaty::Chess,
        history: &[femtochess_core::shakmaty::Chess],
        limits: &femtochess_engines::Limits,
    ) -> Option<femtochess_engines::SearchResult> {
        self.failed = self.failures > 0;
        if self.failed {
            self.failures -= 1;
            return None;
        }
        self.engine.go(position, history, limits)
    }

    fn failure(&self) -> Option<femtochess_engines::EngineError> {
        self.failed
            .then(|| femtochess_engines::EngineError::Unreachable("cut".into()))
    }
}

/// A computer lost during its engine's search ends no game: the game waits and says so, asks
/// again, and goes on once the computer answers.
#[test]
fn an_engine_out_of_reach_does_not_lose_the_game() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = counted_app("out-of-reach", &census, Opponent::HumanLike, board, &events);
    app.engines.makers.maia = Arc::new(|_, _, _, _| {
        Ok(Box::new(Failing {
            failures: 1,
            engine: femtochess_engines::provisional::Provisional::new(1),
            failed: false,
        }))
    });
    let kind = (
        Opponent::HumanLike,
        app.kind.1.clone(),
        app.kind.2,
        app.kind.3.clone(),
    );
    app.replace_opponent(kind, 1500);
    play_on_board(&events, &app, "e2e4");
    tick_until(&mut app, |app| app.session().engine_lost());
    assert_eq!(app.session().phase(), Phase::EngineThinking);
    let now = app.now();
    let ui_model::View::Game(view) = ui_model::view(&app.session, &app.ui, &app.opponent, now)
    else {
        panic!("the game's screen");
    };
    assert!(view.detail.contains(&app.opponent), "{}", view.detail);
    assert!(!view.hurry);

    app.ask_again = Some(Duration::ZERO);
    tick_until(&mut app, |app| {
        matches!(app.session().phase(), Phase::EngineMoveToPlay(_))
    });
    assert!(!app.session().engine_lost());
    let _ = std::fs::remove_dir_all(card);
}

/// A hint during a game against Maia: Maia is put away before Gaia is built for it, and comes
/// back once the hint is given, Gaia gone first; never both at once. Maia then plays its move.
#[test]
fn a_hint_against_maia_puts_maia_away_for_gaia() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = counted_app("hint", &census, Opponent::HumanLike, board, &events);
    assert_eq!(census.events(), ["Maia built"]);
    let hint = app.session.hint();
    assert!(app.game_pgn().contains("[FemtoAids \"hint\"]"));
    assert!(!hint.is_empty());
    app.run(hint);
    tick_until(&mut app, |app| app.ui().hint_move(app.session()).is_some());
    tick_until(&mut app, |_| census.events().len() == 5);
    assert_eq!(
        census.events(),
        [
            "Maia built",
            "Maia dropped",
            "Gaia built",
            "Gaia dropped",
            "Maia built"
        ]
    );
    // Maia plays: no engine built or dropped for it.
    play_on_board(&events, &app, "e2e4");
    tick_until(&mut app, |app| {
        matches!(app.session().phase(), Phase::EngineMoveToPlay(_))
    });
    assert_eq!(census.events().len(), 5);
    assert_eq!(census.most(), 1, "{:?}", census.events());
    let _ = std::fs::remove_dir_all(card);
}

/// Gaia watching a game against Maia (the analysis mode): Maia is put away once for it, Gaia
/// analyses every move without being built again, and Maia comes back when Gaia no longer
/// watches; before Gaia is built again for a hint, Maia goes again (also when Maia's move is
/// asked while it is away).
#[test]
fn gaia_watching_a_game_against_maia_takes_its_place_once() {
    use femtochess_core::commands::Mode;
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = counted_app("watching", &census, Opponent::HumanLike, board, &events);
    let effects = app.session.set_mode(Mode::Analysis, app.now());
    app.run(effects);
    for uci in ["e2e4", "e7e5", "g1f3"] {
        let plies = app.session().game().ply_count();
        play_on_board(&events, &app, uci);
        tick_until(&mut app, |app| {
            app.session().game().ply_count() == plies + 1
        });
    }
    tick_until(&mut app, |_| census.events().len() == 3);
    assert!(app.engine.is_none(), "Maia away");
    assert_eq!(
        census.events(),
        ["Maia built", "Maia dropped", "Gaia built"]
    );
    // Back to a game against Maia, its move to play: Gaia goes, Maia comes back and moves.
    let effects = app.session.set_mode(Mode::Normal, app.now());
    app.run(effects);
    tick_until(&mut app, |app| {
        matches!(app.session().phase(), Phase::EngineMoveToPlay(_))
    });
    assert_eq!(
        census.events(),
        [
            "Maia built",
            "Maia dropped",
            "Gaia built",
            "Gaia dropped",
            "Maia built"
        ]
    );
    // Maia put away again by force, then asked for its move: Gaia (none now) is not built for it.
    app.put_away();
    let effects = vec![Effect::Search {
        id: 1000,
        position: app.session().game().current().clone(),
        history: app.session().game().positions().to_vec(),
        limits: femtochess_core::session::SearchLimits::default(),
    }];
    app.run(effects);
    tick_until(&mut app, |_| census.events().len() == 7);
    assert_eq!(census.events()[5..], ["Maia dropped", "Maia built"]);
    assert_eq!(census.most(), 1, "{:?}", census.events());
    let _ = std::fs::remove_dir_all(card);
}

/// The opponent changed: the old engine goes before the new one is built, the analysing Gaia too
/// before Maia; a Gaia opponent is its own analyst (a hint builds nothing); a vintage machine,
/// small, stays when Gaia is built to give a hint.
#[test]
fn a_new_opponent_is_built_once_the_old_one_is_gone() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = counted_app("opponents", &census, Opponent::Strong, board, &events);
    assert_eq!(census.events(), ["Gaia built"]);
    let hint = app.session.hint();
    app.run(hint);
    tick_until(&mut app, |app| app.ui().hint_move(app.session()).is_some());
    assert_eq!(census.events(), ["Gaia built"], "Gaia gives its own hints");
    let vintage = (Opponent::Vintage, "turochamp".to_string(), 1, "auto".into());
    app.replace_opponent(vintage, 1500);
    assert_eq!(census.events(), ["Gaia built", "Gaia dropped"]);
    // A hint against Turochamp: Gaia is built for it, Turochamp stays.
    let hint = app.session.hint();
    app.run(hint);
    tick_until(&mut app, |app| app.ui().hint_move(app.session()).is_some());
    assert!(app.engine.is_some(), "Turochamp stays");
    assert_eq!(app.opponent, femtochess_retro::turochamp::NAME);
    assert_eq!(census.events()[2..], ["Gaia built"]);
    // Maia now: the analysing Gaia goes first.
    let maia = (
        Opponent::HumanLike,
        "turochamp".to_string(),
        1,
        "auto".into(),
    );
    app.replace_opponent(maia, 1500);
    assert_eq!(census.events()[3..], ["Gaia dropped", "Maia built"]);
    assert_eq!(app.opponent, "Maia");
    // And Gaia again in Maia's place: Maia goes first.
    let strong = (Opponent::Strong, "turochamp".to_string(), 1, "auto".into());
    app.replace_opponent(strong, 1500);
    assert_eq!(census.events()[5..], ["Maia dropped", "Gaia built"]);
    assert_eq!(census.most(), 1, "{:?}", census.events());
    let _ = std::fs::remove_dir_all(card);
}

/// Where Maia and Gaia fit together (the PC, the CoreP4X with Maia in int8): a hint against Maia
/// builds Gaia beside it, Maia never dropped nor read again; Maia then plays at once, and a second
/// hint asks the same Gaia.
#[test]
fn a_hint_against_maia_keeps_maia_where_both_fit() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = counted_app_fitting(
        "hint-together",
        &census,
        Opponent::HumanLike,
        true,
        board,
        &events,
    );
    assert_eq!(census.events(), ["Maia built"]);
    let hint = app.session.hint();
    app.run(hint);
    tick_until(&mut app, |app| app.ui().hint_move(app.session()).is_some());
    tick_until(&mut app, |_| census.events().len() == 2);
    assert_eq!(census.events(), ["Maia built", "Gaia built"]);
    assert!(app.engine.is_some(), "Maia stays beside Gaia");
    // Maia plays: nothing built or dropped for it.
    play_on_board(&events, &app, "e2e4");
    tick_until(&mut app, |app| {
        matches!(app.session().phase(), Phase::EngineMoveToPlay(_))
    });
    let Phase::EngineMoveToPlay(reply) = app.session().phase() else {
        unreachable!("Maia's move");
    };
    let uci = reply.to_uci(CastlingMode::Standard).to_string();
    play_on_board(&events, &app, &uci);
    tick_until(&mut app, |app| app.session().phase() == Phase::HumanToMove);
    // Another hint: the same Gaia.
    let hint = app.session.hint();
    app.run(hint);
    tick_until(&mut app, |app| app.ui().hint_move(app.session()).is_some());
    assert_eq!(census.events(), ["Maia built", "Gaia built"]);
    assert_eq!(census.most(), 2, "together");
    let _ = std::fs::remove_dir_all(card);
}

/// Where both fit, Gaia watching a game against Maia (the analysis mode) is built beside Maia,
/// which stays: back to the game, Maia plays without being read again.
#[test]
fn gaia_watching_a_game_against_maia_stays_beside_it_where_both_fit() {
    use femtochess_core::commands::Mode;
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = counted_app_fitting(
        "watching-together",
        &census,
        Opponent::HumanLike,
        true,
        board,
        &events,
    );
    let effects = app.session.set_mode(Mode::Analysis, app.now());
    app.run(effects);
    for uci in ["e2e4", "e7e5", "g1f3"] {
        let plies = app.session().game().ply_count();
        play_on_board(&events, &app, uci);
        tick_until(&mut app, |app| {
            app.session().game().ply_count() == plies + 1
        });
    }
    tick_until(&mut app, |_| census.events().len() == 2);
    assert!(app.engine.is_some(), "Maia stays");
    assert_eq!(census.events(), ["Maia built", "Gaia built"]);
    let effects = app.session.set_mode(Mode::Normal, app.now());
    app.run(effects);
    tick_until(&mut app, |app| {
        matches!(app.session().phase(), Phase::EngineMoveToPlay(_))
    });
    assert_eq!(census.events(), ["Maia built", "Gaia built"]);
    assert_eq!(census.most(), 2, "together");
    let _ = std::fs::remove_dir_all(card);
}

/// Where both fit, a new opponent: the old one goes first, and the analysing Gaia before Gaia
/// (one Gaia at a time) but not before Maia, beside which it stays.
#[test]
fn a_new_opponent_where_both_fit() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = counted_app_fitting(
        "opponents-together",
        &census,
        Opponent::Vintage,
        true,
        board,
        &events,
    );
    assert!(census.events().is_empty(), "Turochamp is small");
    // A hint against Turochamp: Gaia built beside it.
    let hint = app.session.hint();
    app.run(hint);
    tick_until(&mut app, |app| app.ui().hint_move(app.session()).is_some());
    assert_eq!(census.events(), ["Gaia built"]);
    // Maia now: the analysing Gaia stays beside it.
    let maia = (
        Opponent::HumanLike,
        "turochamp".to_string(),
        1,
        "auto".into(),
    );
    app.replace_opponent(maia, 1500);
    assert_eq!(census.events(), ["Gaia built", "Maia built"]);
    assert!(app.analyst.is_some(), "Gaia stays beside Maia");
    // Gaia in Maia's place: Maia goes, and the analysing Gaia before the new one.
    let strong = (Opponent::Strong, "turochamp".to_string(), 1, "auto".into());
    app.replace_opponent(strong, 1500);
    assert_eq!(
        census.events()[2..],
        ["Maia dropped", "Gaia dropped", "Gaia built"]
    );
    assert_eq!(census.most(), 2, "{:?}", census.events());
    let _ = std::fs::remove_dir_all(card);
}
