use super::support::*;
use super::*;

/// The tutor's stand-in judge (Gaia in its place): before 1. g4 it sees three lines, e4, d4 and
/// Nf3, at first sight (depth 5) then deeper (12, 14); after 1. g4, Black's e5 at +3.0; anywhere
/// else, its first legal move at 0. Its moves the provisional engine's. It takes `pause` between
/// its first sight and its deeper lines, and over a move with a time (a hint's), unless stopped.
struct Seer {
    census: Census,
    engine: femtochess_engines::provisional::Provisional,
    pause: Duration,
}

impl Seer {
    /// Waits for its pause, or until `stop`; whether it was stopped.
    fn wait(&self, stop: &femtochess_engines::StopFlag) -> bool {
        let until = Instant::now() + self.pause;
        while Instant::now() < until {
            if stop.is_stopped() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        stop.is_stopped()
    }
}

/// What the Seer sees of `position`.
fn seen_by_seer(position: &Chess) -> Vec<femtochess_engines::Line> {
    use femtochess_core::shakmaty::uci::UciMove;
    let line = |cp: i32, moves: &[&str]| {
        let mut p = position.clone();
        let moves = moves
            .iter()
            .filter_map(|m| {
                let m = UciMove::from_ascii(m.as_bytes()).ok()?.to_move(&p).ok()?;
                p.play_unchecked(m);
                Some(m)
            })
            .collect();
        femtochess_engines::Line {
            score: Some(femtochess_engines::Score::Centipawns(cp)),
            moves,
        }
    };
    let start = Chess::default();
    let mut g4 = start.clone();
    g4.play_unchecked(
        femtochess_core::shakmaty::uci::UciMove::from_ascii(b"g2g4")
            .expect("uci")
            .to_move(&start)
            .expect("legal"),
    );
    if *position == start {
        vec![
            line(30, &["e2e4", "e7e5"]),
            line(25, &["d2d4", "d7d5"]),
            line(20, &["g1f3", "g8f6"]),
        ]
    } else if *position == g4 {
        vec![line(300, &["e7e5", "f2f3"])]
    } else {
        let first = position.legal_moves()[0];
        vec![femtochess_engines::Line {
            score: Some(femtochess_engines::Score::Centipawns(0)),
            moves: vec![first],
        }]
    }
}

impl Engine for Seer {
    fn name(&self) -> &'static str {
        "Gaia"
    }

    fn go(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &femtochess_engines::Limits,
    ) -> Option<femtochess_engines::SearchResult> {
        if limits.movetime.is_some() && self.wait(&limits.stop) {
            return None;
        }
        self.engine.go(position, history, limits)
    }

    fn analyze(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &femtochess_engines::Limits,
        lines: usize,
        report: &mut (dyn FnMut(femtochess_engines::Analysis) + Send),
    ) -> Option<femtochess_engines::SearchResult> {
        for depth in [5, 12, 14] {
            if depth > 5 && self.wait(&limits.stop) {
                return None;
            }
            let mut seen = seen_by_seer(position);
            seen.truncate(lines.max(1));
            report(femtochess_engines::Analysis { depth, lines: seen });
        }
        self.engine.go(position, history, limits)
    }

    fn go_reporting(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &femtochess_engines::Limits,
        report: &mut (dyn FnMut(femtochess_engines::Analysis) + Send),
    ) -> Option<femtochess_engines::SearchResult> {
        self.analyze(position, history, limits, 1, report)
    }
}

impl Drop for Seer {
    fn drop(&mut self) {
        self.census.dropped("Gaia");
    }
}

/// A stand-in Maia with a policy: every legal move as likely.
struct Policied(Box<dyn Engine>);

impl Engine for Policied {
    fn name(&self) -> &str {
        self.0.name()
    }

    fn go(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &femtochess_engines::Limits,
    ) -> Option<femtochess_engines::SearchResult> {
        self.0.go(position, history, limits)
    }

    fn policy(
        &mut self,
        position: &Chess,
        _history: &[Chess],
        _rating: u32,
        _opponent: u32,
        _stop: &femtochess_engines::StopFlag,
    ) -> Option<Vec<(femtochess_core::shakmaty::Move, f32)>> {
        let moves = position.legal_moves();
        let each = 1.0 / moves.len() as f32;
        Some(moves.iter().map(|&m| (m, each)).collect())
    }
}

/// The tutor's makers: Maia with a policy, the Seer for Gaia (taking `pause`), counted.
fn tutor_makers(census: &Census, pause: Duration) -> crate::engines::Makers {
    let (maia, gaia) = (census.clone(), census.clone());
    crate::engines::Makers {
        maia: Arc::new(move |_, _, _, _| {
            Ok(Box::new(Policied(Counted::boxed("Maia", &maia))) as Box<dyn Engine>)
        }),
        gaia: Arc::new(move |_| {
            gaia.built("Gaia");
            Ok(Box::new(Seer {
                census: gaia.clone(),
                engine: femtochess_engines::provisional::Provisional::new(1),
                pause,
            }) as Box<dyn Engine>)
        }),
        is_network: Arc::new(std::path::Path::exists),
    }
}

/// An application for the tutor's tests: Maia's weights and Gaia's network on its card, the
/// stand-ins in their place, `opponent` playing, the tutor at the mistakes' level, Maia and Gaia
/// fitting together or not; the board at its start, the player White and to move.
fn tutor_app(
    name: &str,
    census: &Census,
    opponent: Opponent,
    together: bool,
    board: Receiver<BoardEvent>,
    events: &Sender<BoardEvent>,
) -> (App, PathBuf) {
    tutor_app_pausing(
        name,
        census,
        opponent,
        together,
        board,
        events,
        Duration::ZERO,
    )
}

/// [`tutor_app`], its Gaia taking `pause` over its deeper lines and its hints.
fn tutor_app_pausing(
    name: &str,
    census: &Census,
    opponent: Opponent,
    together: bool,
    board: Receiver<BoardEvent>,
    events: &Sender<BoardEvent>,
    pause: Duration,
) -> (App, PathBuf) {
    let card = empty_card(name);
    let mut caps = capabilities(true);
    caps.maia_and_gaia = together;
    let mut app = app_with(&card, SharedStore::default(), Some(board), caps.clone());
    for file in [
        "engines/maia3/maia3-5m.safetensors",
        femtochess_gaia::NETWORK,
    ] {
        let path = card.join(file);
        std::fs::create_dir_all(path.parent().expect("its folder")).expect("a folder");
        std::fs::write(&path, b"a stand-in").expect("written");
    }
    app.engines.makers = tutor_makers(census, pause);
    let kind = (opponent, app.kind.1.clone(), app.kind.2, app.kind.3.clone());
    app.replace_opponent(kind, 1500);
    // The screens as they would be with these on the card at the start.
    let prefs = Preferences {
        opponent,
        tutor: preferences::TutorLevel::Mistakes,
        ..Preferences::default()
    };
    app.ui = Ui::new(prefs, vec![Opponent::HumanLike, Opponent::Strong], 1);
    app.ui.set_capabilities(caps);
    app.ui.set_maia(true);
    let start = codes_from_board(&Board::new(), Orientation::WhiteBottom);
    events.send(BoardEvent::Pieces(start)).expect("sent");
    tick_until(&mut app, |app| app.session().phase() == Phase::HumanToMove);
    (app, card)
}

/// The whole tutor, as on the PC and the CoreP4X (Maia and Gaia together): Gaia beside Maia
/// judges the player's position while they think, Maia gives its policy; 1. g4, outside Gaia's
/// lines, waits for the score after it, which Gaia's search gives once Maia has answered: a
/// blunder, the tutor's screen; Take back sets the game back to the start, Maia and Gaia both
/// kept.
#[test]
fn the_tutor_against_maia_with_gaia_beside() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = tutor_app(
        "tutor-pc",
        &census,
        Opponent::HumanLike,
        true,
        board,
        &events,
    );
    let sources = app.ui().tutor_sources(app.session());
    assert_eq!(
        (sources.judge, sources.share),
        (
            ui_model::tutor::Judge::Beside,
            ui_model::tutor::ShareFrom::Opponent
        )
    );
    // The judge built beside Maia, and its lines seen, before the move.
    tick_until(&mut app, |app| {
        app.ui().tutor_work(app.session()).judge.is_none()
            && app.ui().tutor_work(app.session()).share.is_none()
    });
    play_on_board(&events, &app, "g2g4");
    // While Maia searches, the judge waits: none of its jobs runs.
    tick_until(&mut app, |app| {
        app.session().phase() == Phase::EngineThinking
    });
    app.tick();
    assert!(
        app.tutor_idle(),
        "the judge works while the opponent searches"
    );
    tick_until(&mut app, |app| app.ui().tutor_verdict(0).is_some());
    let verdict = app.ui().tutor_verdict(0).expect("a verdict");
    assert_eq!(verdict.mark, Some(ui_model::tutor::Mark::Blunder));
    assert_eq!(
        app.ui().tutor_share(0).map(|s| (s.share * 20.0).round()),
        Some(1.0),
        "1 move in 20"
    );
    let ui_model::View::Tutor(screen) = shown(&app) else {
        panic!("the tutor's screen: {:?}", shown(&app))
    };
    assert_eq!(
        (screen.mark.as_str(), screen.eval.as_str()),
        ("??", "+0.3 → \u{2212}3.0")
    );
    assert_eq!(screen.players, "5% of players at 1500 play it");
    // What the voice says of it: the chime, "very bad move", the threat, the better move.
    let verdict = app.ui().tutor_verdict(0).cloned().expect("a verdict");
    let mut after = Chess::default();
    after.play_unchecked(app.session().game().moves()[0]);
    let said = ui_model::tutor::Said {
        mark: ui_model::tutor::Mark::Blunder,
        threat: verdict.reply.first().map(|&t| (after.clone(), t)),
        better: verdict.best.first().map(|&b| (Chess::default(), b)),
    };
    assert_eq!(
        crate::tutor::sentences(&said),
        [
            vec!["pico.picotutor_notify"],
            vec!["pico.verybadmove"],
            vec!["pico.picotutor_threatmove", "sq.e5.end"],
            vec!["pico.picotutor_hintmove", "sq.e4.end"],
        ]
    );
    // Take back: the game at its start again, once the board is.
    app.command(Command::Undo);
    let start = codes_from_board(&Board::new(), Orientation::WhiteBottom);
    events.send(BoardEvent::Pieces(start)).expect("sent");
    tick_until(&mut app, |app| {
        app.session().game().ply_count() == 0 && app.session().phase() == Phase::HumanToMove
    });
    assert!(!matches!(shown(&app), ui_model::View::Tutor(_)));
    assert_eq!(census.events(), ["Maia built", "Gaia built"]);
    assert_eq!(census.most(), 2, "together");
    let _ = std::fs::remove_dir_all(card);
}

/// A hint while the tutor's judge analyses on the same Gaia (Maia and Gaia together): the judge
/// waits for the hint, which comes (its analysis would have taken the hint's place), then goes
/// on to its end.
#[test]
fn a_hint_while_the_tutors_judge_works() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = tutor_app_pausing(
        "tutor-hint",
        &census,
        Opponent::HumanLike,
        true,
        board,
        &events,
        Duration::from_millis(300),
    );
    // The judge at work, its deeper lines to come.
    tick_until(&mut app, |app| {
        app.analyst
            .as_ref()
            .is_some_and(|gaia| gaia.current_id().is_some())
    });
    assert!(app.ui().tutor_work(app.session()).judge.is_some());
    let hint = app.session.hint();
    assert!(!hint.is_empty());
    app.run(hint);
    tick_until(&mut app, |app| app.ui().hint_move(app.session()).is_some());
    tick_until(&mut app, |app| {
        app.ui().tutor_work(app.session()).judge.is_none()
    });
    assert_eq!(census.events(), ["Maia built", "Gaia built"]);
    let _ = std::fs::remove_dir_all(card);
}

/// Where Maia and Gaia do not fit together (other boards; the CoreP4X while Maia was in f32),
/// against Maia without a computer of the network: Maia's policy only, no Gaia ever built for the
/// tutor, and the game's news says once that there is no verdict.
#[test]
fn the_tutor_against_maia_where_gaia_does_not_fit() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = tutor_app(
        "tutor-board",
        &census,
        Opponent::HumanLike,
        false,
        board,
        &events,
    );
    let sources = app.ui().tutor_sources(app.session());
    assert_eq!(
        sources.judge,
        ui_model::tutor::Judge::Missing(ui_model::tutor::Missing::Room)
    );
    tick_until(&mut app, |app| {
        app.ui().tutor_work(app.session()).share.is_none()
    });
    play_on_board(&events, &app, "g2g4");
    tick_until(&mut app, |app| {
        matches!(app.session().phase(), Phase::EngineMoveToPlay(_))
    });
    for _ in 0..10 {
        app.tick();
    }
    assert!(app.ui().tutor_verdict(0).is_none());
    assert!(app.ui().tutor_share(0).is_some(), "Maia's policy");
    assert_eq!(census.events(), ["Maia built"], "no Gaia beside Maia");
    let ui_model::View::EngineMove(_) = shown(&app) else {
        panic!("the engine's move: {:?}", shown(&app))
    };
    let _ = std::fs::remove_dir_all(card);
}

/// Against Gaia where Maia and Gaia fit together (the PC, the CoreP4X): a Maia of the tutor's own
/// beside Gaia gives the players' share, Gaia judging as the opponent.
#[test]
fn the_tutor_against_gaia_with_its_maia_beside() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = tutor_app(
        "tutor-gaia-maia",
        &census,
        Opponent::Strong,
        true,
        board,
        &events,
    );
    let sources = app.ui().tutor_sources(app.session());
    assert_eq!(
        (sources.judge, sources.share),
        (
            ui_model::tutor::Judge::Opponent,
            ui_model::tutor::ShareFrom::Beside
        )
    );
    tick_until(&mut app, |app| {
        let work = app.ui().tutor_work(app.session());
        work.judge.is_none() && work.share.is_none()
    });
    play_on_board(&events, &app, "g2g4");
    tick_until(&mut app, |app| app.ui().tutor_verdict(0).is_some());
    assert_eq!(
        app.ui().tutor_verdict(0).and_then(|v| v.mark),
        Some(ui_model::tutor::Mark::Blunder)
    );
    let share = app.ui().tutor_share(0).cloned().expect("a share");
    assert!(share.maia, "from the tutor's Maia");
    assert_eq!((share.share * 20.0).round(), 1.0, "1 move in 20");
    assert_eq!(census.events(), ["Gaia built", "Maia built"]);
    assert_eq!(census.most(), 2, "together");
    let _ = std::fs::remove_dir_all(card);
}

/// Against Gaia (any board): Gaia judges as the opponent, analysing the player's position on
/// their time; its own search after 1. g4 tells the score after it: the blunder's screen, Keep
/// it, and the game goes on; its saved game has the mark, the comment and the better line.
#[test]
fn the_tutor_against_gaia() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = tutor_app(
        "tutor-gaia",
        &census,
        Opponent::Strong,
        false,
        board,
        &events,
    );
    let sources = app.ui().tutor_sources(app.session());
    assert_eq!(
        (sources.judge, sources.share),
        (
            ui_model::tutor::Judge::Opponent,
            ui_model::tutor::ShareFrom::Tree
        )
    );
    tick_until(&mut app, |app| {
        app.ui().tutor_work(app.session()).judge.is_none()
    });
    play_on_board(&events, &app, "g2g4");
    tick_until(&mut app, |app| app.ui().tutor_verdict(0).is_some());
    assert_eq!(
        app.ui().tutor_verdict(0).and_then(|v| v.mark),
        Some(ui_model::tutor::Mark::Blunder)
    );
    assert!(matches!(shown(&app), ui_model::View::Tutor(_)));
    app.command(Command::KeepMove);
    assert!(!matches!(shown(&app), ui_model::View::Tutor(_)));
    assert_eq!(app.session().game().ply_count(), 1, "kept");
    assert_eq!(census.events(), ["Gaia built"], "Gaia alone");
    app.close();
    let file = std::fs::read_dir(card.join("games"))
        .expect("games")
        .next()
        .expect("a game")
        .expect("its entry")
        .path();
    let pgn = std::fs::read_to_string(file).expect("the game");
    assert!(
        pgn.contains("1. g4 $4 { +0.3 → \u{2212}3.0. Better: e4 (+0.3). } ( 1. e4 e5 )"),
        "{pgn}"
    );
    let _ = std::fs::remove_dir_all(card);
}
