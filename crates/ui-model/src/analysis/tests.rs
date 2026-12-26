use super::*;
use femtochess_core::shakmaty::Chess;
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_engines::Line;
use femtochess_test_support::position;

const EN: Language = Language::En;

fn moves(position: &Chess, ucis: &[&str]) -> Vec<Move> {
    let mut pos = position.clone();
    ucis.iter()
        .map(|u| {
            let m = u
                .parse::<UciMove>()
                .expect("uci")
                .to_move(&pos)
                .expect("legal");
            pos.play_unchecked(m);
            m
        })
        .collect()
}

/// The tables' verdict: a result, the distance to zeroing, a full bar for a won ending.
#[test]
fn the_tables_verdict() {
    let pos = position("8/8/8/4k3/8/8/8/R3K3 b - - 0 1");
    let analysis = Analysis {
        depth: 0,
        lines: vec![Line {
            score: Some(Score::Tablebase {
                wdl: -2,
                dtz: Some(30),
            }),
            moves: moves(&pos, &["e5d4"]),
        }],
    };
    let view = analysis_view(EN, &pos, Some(&analysis), None, Vec::new());
    assert_eq!(
        (view.eval.as_str(), view.engine.as_str(), view.white_share),
        ("1-0", "Syzygy · DTZ 30", 1.0)
    );
    assert_eq!(view.lines[0].moves, "1…♚d4  DTZ 30");
    assert_eq!(kibitz(EN, &pos, &analysis), "1-0 · DTZ 30");
    let draw = Some(Score::Tablebase { wdl: 0, dtz: None });
    assert_eq!(eval_text(draw, Color::White), "½-½");
    assert_eq!(white_share(draw, Color::White), 0.5);
}

#[test]
fn the_evaluation_bar() {
    assert_eq!(white_share(Some(Score::Centipawns(0)), Color::White), 0.5);
    let up = white_share(Some(Score::Centipawns(300)), Color::White);
    assert!((0.74..0.76).contains(&up), "{up}");
    // The same evaluation, Black to move: Black's.
    let down = white_share(Some(Score::Centipawns(300)), Color::Black);
    assert!((up + down - 1.0).abs() < 1e-6);
    assert_eq!(white_share(Some(Score::Mate(3)), Color::White), 1.0);
    assert_eq!(white_share(Some(Score::Mate(3)), Color::Black), 0.0);
    assert_eq!(white_share(None, Color::White), 0.5);
}

#[test]
fn evaluations_from_whites_side() {
    assert_eq!(
        eval_text(Some(Score::Centipawns(32)), Color::White),
        "+0.32"
    );
    assert_eq!(
        eval_text(Some(Score::Centipawns(32)), Color::Black),
        "-0.32"
    );
    assert_eq!(eval_text(Some(Score::Centipawns(0)), Color::Black), "0.00");
    assert_eq!(eval_text(Some(Score::Mate(3)), Color::White), "#3");
    assert_eq!(eval_text(Some(Score::Mate(2)), Color::Black), "#-2");
    assert_eq!(eval_text(None, Color::White), "");
}

/// The mockup's line: Black to move at move 5 of a Ruy Lopez.
#[test]
fn lines_numbered_in_figurines() {
    let pos = position("r1bqkb1r/1ppp1ppp/p1n2n2/4p3/B3P3/5N2/PPPP1PPP/RNBQ1RK1 b kq - 5 5");
    let line = moves(&pos, &["f8e7", "f1e1", "b7b5", "a4b3", "d7d6"]);
    assert_eq!(line_text(&pos, &line, 8), "5…♝e7 6.♖e1 b5 7.♗b3 d6");
    let analysis = Analysis {
        depth: 22,
        lines: vec![Line {
            score: Some(Score::Centipawns(-32)),
            moves: line,
        }],
    };
    let depth = text::depth_value(EN, 22);
    assert_eq!(
        best(EN, &pos, &analysis),
        Some(("♝e7".to_string(), format!("+0.32 · {depth}")))
    );
    let view = analysis_view(EN, &pos, Some(&analysis), None, Vec::new());
    assert_eq!(
        (view.eval.as_str(), view.engine, view.to_move),
        ("+0.32", format!("Gaia · {depth}"), text::black_to_move(EN))
    );
}

#[test]
fn what_to_ask_lichess() {
    let start = Chess::default();
    let opening = ask(&start, true, 1500);
    assert_eq!((opening.tablebase, opening.explorer), (false, Some(1500)));
    assert_eq!(
        ask(&start, false, 1500).explorer,
        None,
        "the explorer needs the account"
    );
    let ending = ask(&position("8/8/8/4k3/8/8/2P5/R2K3r w - - 0 1"), true, 1500);
    assert_eq!((ending.tablebase, ending.explorer), (true, None));
    assert_eq!(ending.fen, "8/8/8/4k3/8/8/2P5/R2K3r w - - 0 1");
}

/// Lichess's answers on screen: its players, its cloud, its tablebase.
#[test]
fn lichess_on_screen() {
    use femtochess_lichess::analysis::{CloudLine, ExplorerMove, TablebaseMove};
    let after_e4 = position("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1");
    let explorer = Explorer {
        white: 10,
        draws: 5,
        black: 5,
        moves: vec![ExplorerMove {
            uci: "g8f6".into(),
            san: "Nf6".into(),
            white: 6,
            draws: 2,
            black: 2,
        }],
    };
    let help = Help {
        explorer: Some(explorer),
        cloud: Some(CloudEval {
            depth: 60,
            pvs: vec![CloudLine {
                moves: "e7e5 g1f3".into(),
                cp: Some(22),
                mate: None,
            }],
        }),
        tablebase: None,
    };
    let section = lichess_section(EN, &after_e4, &help, 1500).expect("a section");
    assert_eq!(
        section.title,
        format!("Lichess 1400–1599 · {}", text::games(EN, 20))
    );
    assert_eq!(
        (
            section.rows[0].label.as_str(),
            section.rows[0].text.as_str(),
            section.rows[0].share
        ),
        ("♞f6", "50%", Some(0.5))
    );
    let cloud_only = Help {
        explorer: None,
        ..help
    };
    let section = lichess_section(EN, &after_e4, &cloud_only, 1500).expect("the cloud");
    let title = |depth| {
        format!(
            "{} · {}",
            text::lichess_cloud(EN),
            text::depth_value(EN, depth)
        )
    };
    assert_eq!(section.title, title(60));
    assert_eq!(
        (
            section.rows[0].label.as_str(),
            section.rows[0].text.as_str()
        ),
        ("-0.22", "1…e5 2.♘f3")
    );

    let ending = position("8/8/8/4k3/8/8/2P5/R2K3r w - - 0 1");
    let answer = TablebaseAnswer {
        category: Category::Loss,
        dtz: Some(-2),
        moves: vec![TablebaseMove {
            uci: "d1d2".into(),
            category: Category::Win,
            dtz: Some(1),
        }],
    };
    let analysis = tablebase_analysis(&ending, &answer).expect("the tables");
    assert_eq!(
        analysis.lines[0].score,
        Some(Score::Tablebase {
            wdl: -2,
            dtz: Some(2)
        })
    );
    assert_eq!(Language::En.thousands(1_234_567), "1\u{a0}234\u{a0}567");
}

mod flows {
    use super::*;
    use crate::{Command, Found, OnlineRequest, TreeNews, Ui, View, view};
    use femtochess_core::board::{Orientation, codes_from_board};
    use femtochess_core::commands::{BoardCommand, Mode};
    use femtochess_core::preferences::{Opponent, Preferences};
    use femtochess_core::session::{Effect, Session, Settings};
    use femtochess_core::shakmaty::{Board, Square};
    use std::time::Duration;

    const T: fn(u64) -> Duration = Duration::from_millis;

    fn started(gaia: bool) -> (Session, Ui) {
        let mut s = Session::new(Settings::default());
        s.on_board(
            &codes_from_board(&Board::new(), Orientation::WhiteBottom),
            T(0),
        );
        let mut available = vec![Opponent::HumanLike];
        if gaia {
            available.push(Opponent::Strong);
        }
        (s, Ui::new(Preferences::default(), available, 1))
    }

    fn e4(s: &mut Session, now: Duration) -> Vec<Effect> {
        let mut board = s.game().current().board().clone();
        let pawn = board.remove_piece_at(Square::E2).expect("pawn");
        board.set_piece_at(Square::E4, pawn);
        s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), now)
    }

    fn analysis_id(effects: &[Effect]) -> u64 {
        effects
            .iter()
            .find_map(|e| match e {
                Effect::Analyze { id, .. } => Some(*id),
                _ => None,
            })
            .expect("an analysis")
    }

    fn news(s: &Session, depth: u32, ucis: &[&str], cp: i32) -> Analysis {
        Analysis {
            depth,
            lines: vec![Line {
                score: Some(Score::Centipawns(cp)),
                moves: moves(s.game().current(), ucis),
            }],
        }
    }

    /// The white queen on c5: Gaia analyses, its news on the analysis screen; news of a
    /// position no longer on the board are dropped.
    #[test]
    fn analysis_mode_from_the_board() {
        let (mut s, mut ui) = started(true);
        let applied = ui.on_board_command(&mut s, BoardCommand::Mode(Mode::Analysis), T(10));
        assert!(applied.preferences_changed);
        let id = analysis_id(&applied.effects);
        assert_eq!(ui.preferences().mode, Mode::Analysis);
        ui.on_analysis(&s, id, news(&s, 14, &["e2e4", "e7e5"], 31));
        let View::Analysis(a) = view(&s, &ui, "Maia", T(20)) else {
            panic!("the analysis screen")
        };
        assert_eq!(a.eval, "+0.31");
        assert_eq!(a.engine, format!("Gaia · {}", text::depth_value(EN, 14)));
        assert_eq!(a.lines[0].moves, "1.e4 e5");

        let next = analysis_id(&e4(&mut s, T(1000)));
        ui.on_analysis(&s, id, news(&s, 20, &["e7e5"], 0));
        let View::Analysis(a) = view(&s, &ui, "Maia", T(1010)) else {
            panic!("the analysis screen")
        };
        assert_eq!(a.eval, "", "the old position's news are not shown");
        ui.on_analysis(&s, next, news(&s, 9, &["c7c5"], 20));
        let View::Analysis(a) = view(&s, &ui, "Maia", T(1020)) else {
            panic!("the analysis screen")
        };
        assert_eq!(
            (a.eval.as_str(), a.to_move.as_str()),
            ("-0.20", text::black_to_move(EN).as_str())
        );

        // Back to playing: the analysis stops, Black is the engine's.
        let applied = ui.apply(&mut s, Command::SetMode(Mode::Normal), T(2000));
        assert!(matches!(
            applied.effects.first(),
            Some(Effect::StopAnalysis)
        ));
        assert!(
            applied
                .effects
                .iter()
                .any(|e| matches!(e, Effect::Search { .. }))
        );
    }

    /// The settings' row goes through the modes, Brain first after Normal; Brain thinks on
    /// the player's time.
    #[test]
    fn the_modes_in_turn() {
        let (mut s, mut ui) = started(true);
        let applied = ui.apply(&mut s, Command::NextMode, T(10));
        assert_eq!(ui.preferences().mode, Mode::Brain);
        assert!(matches!(
            applied.effects.as_slice(),
            [Effect::Ponder { .. }]
        ));
        for mode in [
            Mode::Analysis,
            Mode::Kibitz,
            Mode::Observe,
            Mode::Ponder,
            Mode::Normal,
        ] {
            ui.apply(&mut s, Command::NextMode, T(20));
            assert_eq!(ui.preferences().mode, mode);
        }
    }

    /// Watching, Lichess is asked about each position, and its answer shows while it is of
    /// the position on the board.
    #[test]
    fn lichess_helps_while_gaia_watches() {
        use femtochess_lichess::analysis::{CloudLine, Help};
        let (mut s, mut ui) = started(true);
        assert!(
            ui.on_analyze(&s, 1).online.is_empty(),
            "not playing against the engine"
        );
        let id = analysis_id(
            &ui.apply(&mut s, Command::SetMode(Mode::Analysis), T(10))
                .effects,
        );
        let asked = ui.on_analyze(&s, id).online;
        let [OnlineRequest::Analyse { ask, .. }] = asked.as_slice() else {
            panic!("a question for Lichess: {asked:?}")
        };
        assert!(
            !ask.tablebase && ask.explorer.is_none(),
            "signed out: no explorer"
        );
        let help = Help {
            cloud: Some(CloudEval {
                depth: 50,
                pvs: vec![CloudLine {
                    moves: "e2e4".into(),
                    cp: Some(20),
                    mate: None,
                }],
            }),
            ..Help::default()
        };
        let event = femtochess_lichess::service::Event::Analysis { id, help };
        ui.on_lichess(&mut s, event, T(20));
        let View::Analysis(a) = view(&s, &ui, "Maia", T(30)) else {
            panic!("the analysis screen")
        };
        assert_eq!(
            a.lichess.expect("Lichess's part").title,
            format!(
                "{} · {}",
                text::lichess_cloud(EN),
                text::depth_value(EN, 50)
            )
        );
        // Another position: the cloud of the first is gone.
        e4(&mut s, T(1000));
        let View::Analysis(a) = view(&s, &ui, "Maia", T(1010)) else {
            panic!("the analysis screen")
        };
        assert!(a.lichess.is_none());
    }

    /// The card's opening tree: what players of the player's band play here, in place of
    /// Lichess's explorer, which is not asked then.
    #[test]
    fn the_opening_tree_shows_what_players_play() {
        use femtochess_otree::{Builder, Tree};
        let start = Chess::default();
        let first = |uci: &str| {
            UciMove::from_ascii(uci.as_bytes())
                .expect("UCI")
                .to_move(&start)
                .expect("legal")
        };
        let mut builder = Builder::new(4, 1000);
        for (uci, games, rating) in [("e2e4", 30, 1500), ("d2d4", 10, 1450), ("c2c4", 50, 2600)] {
            for _ in 0..games {
                builder.add_game(&[first(uci)], rating, rating, None);
            }
        }
        let mut file = Vec::new();
        builder.write(&mut file, 1, "tests").expect("written");
        let mut tree = Tree::open(std::io::Cursor::new(file)).expect("a tree");
        let (mut s, mut ui) = started(true);
        ui.found(Found::Tree(tree.header().clone()));
        ui.on_lichess(
            &mut s,
            crate::LichessEvent::Account(crate::Account::SignedIn { user: "Me".into() }),
            T(5),
        );
        let id = analysis_id(
            &ui.apply(&mut s, Command::SetMode(Mode::Analysis), T(10))
                .effects,
        );
        let asked = ui.on_analyze(&s, id);
        assert!(asked.online.is_empty(), "the card first");
        let request = asked.tree.expect("a position to read");
        let moves = tree.moves(&request.position).expect("read");
        let asked = ui.on_tree(&s, TreeNews { request, moves }, T(20)).online;
        let [OnlineRequest::Analyse { ask, .. }] = asked.as_slice() else {
            panic!("a question for Lichess: {asked:?}")
        };
        assert_eq!(ask.explorer, None, "the tree knows the position");
        let View::Analysis(a) = view(&s, &ui, "Maia", T(30)) else {
            panic!("the analysis screen")
        };
        let players = a.lichess.expect("the tree's part");
        // Maia's level stands for the player's: 1500, the 1400–1599 band.
        assert_eq!(
            players.title,
            format!("{} 1400–1599 · {}", text::players(EN), text::games(EN, 40))
        );
        let rows: Vec<(&str, &str)> = players
            .rows
            .iter()
            .map(|r| (r.label.as_str(), r.text.as_str()))
            .collect();
        assert_eq!(rows, [("e4", "75%"), ("d4", "25%")]);
        // A band that rarely played here: all players.
        let View::Analysis(_) = view(&s, &ui, "Maia", T(40)) else {
            panic!("the analysis screen")
        };
        let (moves, header) = ui.current_tree(&s).expect("the tree's moves");
        let all = tree_section(EN, &start, moves, header, 900).expect("a section");
        assert_eq!(
            all.title,
            format!("{} · {}", text::players(EN), text::games(EN, 90))
        );
        assert_eq!(all.rows[0].label, "c4");
        // Another position: not the tree's news of the first.
        e4(&mut s, T(1000));
        assert!(ui.current_tree(&s).is_none());
    }

    #[test]
    fn without_gaia_no_watching() {
        let (mut s, mut ui) = started(false);
        let applied = ui.on_board_command(&mut s, BoardCommand::Mode(Mode::Kibitz), T(10));
        assert!(applied.effects.is_empty());
        assert_eq!(ui.preferences().mode, Mode::Normal);
        assert_eq!(
            ui.notice(T(20)),
            Some(text::needs_gaia(EN, Mode::Kibitz).as_str())
        );
        let View::Game(g) = view(&s, &ui, "Maia", T(5000)) else {
            panic!("the game")
        };
        assert!(
            g.actions.iter().all(|a| a.command != Command::Hint),
            "no hint without Gaia"
        );
    }

    /// Kibitz: the evaluation and the depth under the last move; ponder: the best move.
    #[test]
    fn kibitz_and_ponder() {
        let (mut s, mut ui) = started(true);
        let id = analysis_id(
            &ui.apply(&mut s, Command::SetMode(Mode::Kibitz), T(10))
                .effects,
        );
        ui.on_analysis(&s, id, news(&s, 12, &["d2d4"], 25));
        let View::Game(g) = view(&s, &ui, "Maia", T(5000)) else {
            panic!("the game")
        };
        assert_eq!(g.detail, format!("+0.25 · {}", text::depth_value(EN, 12)));

        ui.apply(&mut s, Command::SetMode(Mode::Ponder), T(6000));
        let id = s.analysis_id().expect("an analysis");
        ui.on_analysis(&s, id, news(&s, 12, &["g1f3"], 25));
        let View::Game(g) = view(&s, &ui, "Maia", T(9000)) else {
            panic!("the game")
        };
        assert_eq!(
            (g.caption, g.headline.as_str()),
            (text::best_move(EN), "♘f3")
        );
    }

    /// Observing: the clocks run, the analysis comes on request.
    #[test]
    fn observing() {
        let (mut s, mut ui) = started(true);
        ui.apply(&mut s, Command::SetMode(Mode::Observe), T(10));
        let View::Game(g) = view(&s, &ui, "Maia", T(5000)) else {
            panic!("the game")
        };
        assert_eq!(g.actions[0].command, Command::ShowAnalysis);
        ui.apply(&mut s, Command::ShowAnalysis, T(5100));
        let View::Analysis(a) = view(&s, &ui, "Maia", T(5200)) else {
            panic!("the analysis on request")
        };
        assert_eq!(a.actions[0].command, Command::CloseAnalysis);
        ui.apply(&mut s, Command::CloseAnalysis, T(5300));
        assert!(matches!(view(&s, &ui, "Maia", T(5400)), View::Game(_)));
    }

    /// A hint against the engine: Gaia's move for the player, until they play.
    #[test]
    fn a_hint() {
        let (mut s, mut ui) = started(true);
        let View::Game(g) = view(&s, &ui, "Maia", T(5000)) else {
            panic!("the game")
        };
        assert_eq!(g.actions[0].command, Command::Hint);
        let applied = ui.apply(&mut s, Command::Hint, T(5100));
        let Some(Effect::Hint { id, .. }) = applied.effects.first() else {
            panic!("a hint search")
        };
        let best = moves(s.game().current(), &["g1f3"])[0];
        ui.on_hint(&s, *id, best);
        let View::Game(g) = view(&s, &ui, "Maia", T(9000)) else {
            panic!("the game")
        };
        assert_eq!(g.detail, text::hint_move(EN, "♘f3"));
        e4(&mut s, T(10_000));
        let View::Game(g) = view(&s, &ui, "Maia", T(14_000)) else {
            panic!("the game")
        };
        assert_ne!(
            g.detail,
            text::hint_move(EN, "♘f3"),
            "no longer once played"
        );
    }
}
