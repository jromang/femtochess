//! FemtoChess Web's study: variations, comparisons and reviews on the device's engines, training
//! on the e-board, the player's progress; the game stays as it is.

use femtochess_core::commands::Mode;
use femtochess_core::estimate::{self, Estimate};
use femtochess_core::exercise::Stage;
use femtochess_core::preferences::{Opponent, Preferences};
use femtochess_core::repertoire;
use femtochess_core::shakmaty::{Board, Chess, Color, Position};
use femtochess_ui_model::Command;
use femtochess_web::api::{
    Anchor, Answer, Candidate, Command as Asked, Comparison, Confirmation, EloRange, Exploration,
    Question, Reply, Sample, State, TrainedSide, Training, Verdict, WebError,
};
use femtochess_web::{Job, Outcome};

#[cfg(target_os = "linux")]
use crate::support::Cast;
use crate::support::{Card, Device, Setup, TreeGame};

mod paired;

/// A device with Maia, Gaia beside it and an opening tree, a game ready.
fn study(card: &Card) -> Device {
    card.add_engines();
    card.add_tree();
    Setup::on(card).together(true).play()
}

fn explored(outcome: Outcome) -> Exploration {
    match outcome {
        Ok(Reply::Answer(Answer::ExploreStatus(data))) => *data,
        other => panic!("no exploration: {other:?}"),
    }
}

/// Ticks until the browser's trial is over, polling it as the page does: its results.
fn results(device: &mut Device, game: &Anchor, trial: u32) -> Exploration {
    for _ in 0..100 {
        device.tick();
        let data = explored(device.order_for(game, Asked::ExploreStatus { trial }));
        if !data.busy {
            return data;
        }
    }
    panic!("still busy");
}

/// The number of a trial that was asked for.
#[track_caller]
fn number(outcome: Outcome) -> u32 {
    match outcome {
        Ok(Reply::Answer(Answer::Explore(trial) | Answer::Review(trial))) => trial,
        other => panic!("no trial: {other:?}"),
    }
}

#[test]
fn web_opening_uses_the_physical_training_session_and_keeps_the_game() {
    let card = Card::new("web-opening");
    let mut device = study(&card);
    let tree = || repertoire::Tree::read(&b"1. e4 e5 (1... c5) 2. Nf3 *"[..]).expect("a study");
    let State {
        id,
        ply,
        fen,
        paused,
        ..
    } = device.state();
    let train = |device: &mut Device, ply| {
        device.web(Job::Train {
            current: None,
            training: Training {
                game: Anchor {
                    id,
                    ply,
                    fen: fen.clone(),
                },
                name: "study.pgn".into(),
                digest: String::new(),
                side: TrainedSide::White,
                confirmed: Confirmation { paused },
            },
            tree: tree(),
        })
    };
    assert_eq!(train(&mut device, 55), Err(WebError::StaleGame));
    let original = device.game_pgn();
    assert_eq!(train(&mut device, ply), Ok(Reply::Done));
    assert!(device.session().suspended());
    assert!(device.ui().opening_line().is_some());
    assert_eq!(
        device.ui().repertoires().of_file("study.pgn"),
        Some((Color::White, 0, 1))
    );
    assert_eq!(train(&mut device, ply), Err(WebError::StaleGame));
    assert_eq!(device.web(Job::MayEditRepertoire), Err(WebError::BoardBusy));
    device.until(|device| {
        let line = device.ui().opening_line();
        line.is_some_and(|line| line.stage() == Stage::Find)
    });
    device.play("e2e4");
    device.until(|device| {
        let line = device.ui().opening_line();
        line.is_some_and(|line| line.game().ply_count() > 0)
    });
    assert_eq!(original, device.game_pgn());
    assert!(card.join(repertoire::PATH).is_file());
}

#[test]
fn web_progress_follows_counted_games_in_order() {
    let card = Card::new("web-stats");
    let mut estimate = Estimate::default();
    let mut history = Vec::new();
    for i in 0..12 {
        estimate.count(&estimate::Result {
            opponent: "Maia".into(),
            rating: 1500,
            deviation: 80.,
            score: f64::from(i % 2),
        });
        history.push(estimate.elo().expect("a rating"));
    }
    card.write(estimate::PATH, estimate.to_toml());
    let mut device = study(&card);
    let Ok(Answer::Progress(progress)) = device.ask(Question::Progress) else {
        panic!("no progress");
    };
    let history: Vec<_> = history.into_iter().map(i64::from).collect();
    assert_eq!(progress.history, history[2..]);
    assert_eq!(progress.games, 12);
    assert_eq!(progress.puzzles, None);
}

/// The browser asks for the analysis of a position, in place of the trial before.
fn review(trial: Option<u32>, fen: &str) -> Asked {
    let fen = fen.into();
    Asked::Review { trial, fen }
}

/// Ticks until the analyst has judged the browser's position.
fn verdict(device: &mut Device, game: &Anchor, trial: u32) -> Verdict {
    for _ in 0..100 {
        device.tick();
        match device.order_for(game, Asked::ReviewStatus { trial }) {
            Ok(Reply::Answer(Answer::ReviewStatus(Some(verdict)))) => return verdict,
            Ok(Reply::Answer(Answer::ReviewStatus(None))) => {}
            other => panic!("no verdict: {other:?}"),
        }
    }
    panic!("still busy");
}

#[test]
fn web_game_analysis_yields_to_the_first_live_move_without_pausing() {
    let card = Card::new("web-review");
    let mut device = study(&card);
    let pgn = device.game_pgn();
    let game = device.anchor();
    let trial = number(device.order(review(None, &game.fen)));
    assert_eq!(
        device.order(review(None, &game.fen)),
        Err(WebError::BoardBusy)
    );
    assert_eq!(
        device.order(explore(Some(trial), &game.fen, None, false)),
        Err(WebError::StaleTrial)
    );
    let said = verdict(&mut device, &game, trial);
    assert!(said.share.is_some() && said.best.is_some(), "{said:?}");
    assert_eq!(device.game_pgn(), pgn);
    assert!(!device.session().suspended());
    let end = Asked::EndTrial { trial };
    assert_eq!(device.order(end.clone()), Ok(Reply::Done));
    assert_eq!(device.order(end), Err(WebError::StaleTrial));

    device.cast.hold("Gaia");
    let trial = number(device.order(review(None, &game.fen)));
    device.tick();
    assert!(device.cast.holds_one(), "Gaia is on it");
    device.play("e2e4");
    device.tick();
    assert_eq!(device.plies(), 1);
    assert!(!device.session().suspended());
    assert!(!device.cast.holds_one(), "Gaia is stopped");
    let status = Asked::ReviewStatus { trial };
    assert_eq!(
        device.order_for(&game, status.clone()),
        Err(WebError::StaleGame)
    );
    assert_eq!(device.order(status), Err(WebError::StaleTrial));
    let fen = device.anchor().fen;
    assert_eq!(device.order(review(None, &fen)), Err(WebError::BoardBusy));
}

#[test]
fn web_game_analysis_distinguishes_mate_draw_and_a_missing_engine() {
    let card = Card::new("web-mate");
    let mut device = Setup::without_board(&card).start();
    let game = device.anchor();
    let mut trial = None;
    for (fen, score, share) in [
        ("7k/6Q1/6K1/8/8/8/8/8 b - - 0 1", "1-0", Some(1.0)),
        ("8/8/8/8/8/6k1/6q1/7K w - - 0 1", "0-1", Some(0.0)),
        ("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1", "½-½", Some(0.5)),
        (&game.fen, "", None),
    ] {
        let next = number(device.order(review(trial, fen)));
        trial = Some(next);
        let said = verdict(&mut device, &game, next);
        assert_eq!((said.score.as_str(), said.share), (score, share));
        assert_eq!(said.best, None);
    }
    let trial = trial.expect("a trial");
    assert_eq!(device.order(Asked::EndTrial { trial }), Ok(Reply::Done));
    assert!(!device.session().suspended());
}

fn explore(trial: Option<u32>, fen: &str, compare: Option<Comparison>, paused: bool) -> Asked {
    Asked::Explore {
        trial,
        fen: fen.into(),
        moves: String::new(),
        computers: Vec::new(),
        compare,
        confirmed: Confirmation { paused },
    }
}

/// The browser compares the moves of the position on the board, one rating after the other.
struct Compared {
    game: Anchor,
    trial: Option<u32>,
}

impl Compared {
    fn of(device: &mut Device) -> Compared {
        Compared {
            game: device.anchor(),
            trial: None,
        }
    }

    fn ask(&self, device: &mut Device, elo: u32, band: bool) -> Outcome {
        let compare = Some(Comparison { elo, band });
        let command = explore(self.trial, &self.game.fen, compare, false);
        device.order_for(&self.game, command)
    }

    /// Asks for a comparison, in place of the one before: its results.
    fn at(&mut self, device: &mut Device, elo: u32, band: bool) -> Exploration {
        let trial = number(self.ask(device, elo, band));
        self.trial = Some(trial);
        results(device, &self.game, trial)
    }
}

#[test]
fn web_comparison_changes_rating_without_changing_the_game() {
    let card = Card::new("web-compare");
    let mut device = study(&card);
    let pgn = device.game_pgn();
    let mut compared = Compared::of(&mut device);
    for bad in [599, 2601] {
        let refused = compared.ask(&mut device, bad, true);
        assert_eq!(refused, Err(WebError::NotOffered), "{bad}");
        assert!(!device.session().suspended());
    }
    let stale = number(compared.ask(&mut device, 1600, true));
    compared.trial = Some(stale);
    device.tick();
    let low = compared.at(&mut device, 1100, true);
    let status = Asked::ExploreStatus { trial: stale };
    assert_eq!(device.order(status), Err(WebError::StaleTrial));
    assert_eq!(low.maia[0].probability.to_bits(), 0.375_f32.to_bits());
    assert_eq!(
        low.sample,
        Some(Sample {
            source: "fixture".into(),
            range: Some(EloRange {
                from: 1000,
                to: Some(1199)
            }),
            games: 1
        })
    );
    assert_eq!(low.moves[0].uci, "g1f3");
    assert_eq!(low.moves[0].rating, None);
    let all = compared.at(&mut device, 1600, false);
    assert_eq!(all.source, "Gaia");
    assert!(!all.lines[0].moves.is_empty());
    assert_eq!(all.sample.map(|sample| sample.games), Some(2));
    let expected = Candidate {
        uci: "e2e4".into(),
        probability: 0.625,
    };
    assert_eq!(all.maia, [expected]);
    let trial = compared.trial.expect("a trial");
    assert_eq!(device.order(Asked::EndTrial { trial }), Ok(Reply::Done));
    assert!(!device.session().suspended());
    assert_eq!(device.game_pgn(), pgn);
}

#[test]
fn web_comparison_filters_before_ranking_and_counts_the_long_tail() {
    let card = Card::new("web-compare-tail");
    let moves = Chess::default().legal_moves();
    let game = |first, elo| TreeGame {
        first,
        ratings: (elo, elo),
        winner: None,
    };
    let mut games: Vec<TreeGame> = moves[..8]
        .iter()
        .flat_map(|&m| [game(m, 1100); 2])
        .collect();
    games.push(game(moves[8], 1600));
    card.add_engines();
    card.add_tree_of("tail", &games);
    let mut device = Setup::on(&card).together(true).play();
    let mut compared = Compared::of(&mut device);
    let filtered = compared.at(&mut device, 1600, true);
    assert_eq!(filtered.sample.map(|sample| sample.games), Some(1));
    assert_eq!(filtered.moves[0].draws, 1);
    let all = compared.at(&mut device, 1600, false);
    assert_eq!(all.sample.map(|sample| sample.games), Some(17));
    assert_eq!(all.moves.len(), 8);
    assert!(all.moves.iter().all(|m| m.draws == 2));
}

#[test]
fn web_comparison_degrades_per_source_and_reuses_workers() {
    for together in [true, false] {
        let card = Card::new(if together { "web-both" } else { "web-one" });
        card.add_engines();
        card.prefer(&Preferences {
            opponent: Opponent::Strong,
            ..Preferences::default()
        });
        let mut device = Setup::on(&card).together(together).play();
        let mut compared = Compared::of(&mut device);
        for _ in 0..2 {
            let data = compared.at(&mut device, 1600, true);
            assert_eq!(data.sample, None);
            assert!(!data.lines[0].moves.is_empty());
            assert_eq!(!data.maia.is_empty(), together, "{data:?}");
        }
        let engines: &[&str] = if together {
            &["Gaia built", "Maia built"]
        } else {
            &["Gaia built"]
        };
        assert_eq!(device.cast.events(), engines);
    }
    let card = Card::new("web-missing-models");
    let mut device = Setup::without_board(&card).start();
    let data = Compared::of(&mut device).at(&mut device, 1600, true);
    assert!(data.maia.is_empty() && data.lines.is_empty());
    assert_eq!(data.sample, None);
}

/// Run alone so the process high-water mark excludes other tests.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the fetched data"]
fn web_comparison_memory() {
    let report = |stage: &str| {
        let status = std::fs::read_to_string("/proc/self/status").expect("Linux");
        for line in status
            .lines()
            .filter(|l| l.starts_with("VmRSS:") || l.starts_with("VmHWM:"))
        {
            eprintln!("{stage} {line}");
        }
    };
    let root = femtochess_test_support::data("");
    let card = Card::new("web-real-comparison");
    for file in [
        "engines/maia3/maia3-5m-int8.safetensors",
        femtochess_gaia::NETWORK,
    ] {
        let to = card.join(file);
        std::fs::create_dir_all(to.parent().expect("a folder")).expect("created");
        std::fs::copy(root.join(file), to).expect("copied");
    }
    report("before");
    let mut setup = Setup::on(&card).engines(Cast::real).together(true);
    setup.config.overrides.engine = Some("maia3-5m-int8".into());
    let mut device = setup.play();
    let data = Compared::of(&mut device).at(&mut device, 1600, true);
    report("both");
    assert!(
        !data.maia.is_empty() && !data.lines[0].moves.is_empty(),
        "{data:?}"
    );
}

#[test]
fn web_variations_keep_the_game_and_reject_late_results() {
    let card = Card::new("web-variation");
    let mut device = study(&card);
    let pgn = device.game_pgn();
    let before = device.state();
    let game = device.anchor();
    let try_out = |trial, paused| explore(trial, &game.fen, None, paused);
    let end = |trial| Asked::EndTrial { trial };
    assert_eq!(
        device.order(explore(None, "bad", None, false)),
        Err(WebError::InvalidPosition)
    );
    assert!(!device.session().suspended());
    let first = number(device.order(try_out(None, false)));
    assert!(device.session().suspended());
    assert_eq!(
        device.order(try_out(None, true)),
        Err(WebError::BoardBusy),
        "another browser's"
    );
    device.tick();
    let second = number(device.order(try_out(Some(first), false)));
    assert_eq!(device.order(end(first)), Err(WebError::StaleTrial));
    let data = results(&mut device, &game, second);
    let e4 = data.moves.iter().find(|m| m.uci == "e2e4").expect("1. e4");
    assert_eq!(e4.wins, 1);
    assert!(!data.lines[0].moves.is_empty(), "{data:?}");
    assert_eq!(device.game_pgn(), pgn);
    let review = Asked::ReviewStatus { trial: second };
    assert_eq!(device.order(review), Err(WebError::StaleTrial));
    assert_eq!(device.order(end(second)), Ok(Reply::Done));
    let after = device.state();
    assert_eq!(
        (before.id, before.ply, before.fen, before.phase),
        (after.id, after.ply, after.fen, after.phase)
    );
    assert_eq!(before.paused, after.paused);
    assert_eq!(device.game_pgn(), pgn);

    // A move tried on the board during a trial is none of the game's: the pieces go back first.
    let trial = number(device.order(try_out(None, false)));
    device.play("e2e4");
    device.tick();
    assert_eq!(device.order(end(trial)), Ok(Reply::Done));
    assert!(device.session().suspended());
    device.touch(Command::CloseSetup);
    assert_eq!(device.game_pgn(), pgn);
    assert!(device.session().to_set_up());
    device.show(&Board::new());
    device.tick();
    assert!(!device.session().to_set_up());

    // A game paused before a trial stays so after it.
    device.touch(Command::OpenSetup);
    let trial = number(device.order(try_out(None, true)));
    assert_eq!(device.order(end(trial)), Ok(Reply::Done));
    assert!(device.session().suspended());
}

/// What a browser may start follows what the device does: a judgement of a position while nothing
/// is played, an exercise on the board while no game would suffer from it.
#[test]
fn what_a_browser_may_start_follows_what_the_device_does() {
    let ready = |device: &mut Device| {
        let state = device.state();
        (state.review_ready, state.practice_ready)
    };
    let card = Card::new("web-activity");
    let mut device = study(&card);
    assert_eq!(ready(&mut device), (Some(true), Some(true)), "the start");
    device.touch(Command::OpenSetup);
    assert_eq!(ready(&mut device), (Some(false), Some(true)), "paused");
    device.touch(Command::CloseSetup);
    device.cast.hold("Gaia");
    device.touch(Command::Hint);
    assert_eq!(ready(&mut device), (Some(false), Some(false)), "a hint");
    let fen = device.anchor().fen;
    assert_eq!(device.order(review(None, &fen)), Err(WebError::BoardBusy));
    assert_eq!(
        device.order(explore(None, &fen, None, false)),
        Err(WebError::BoardBusy)
    );
    device.cast.release("Gaia");
    device.until(|device| device.ui().hint_move(device.session()).is_some());
    assert_eq!(ready(&mut device), (Some(true), Some(true)), "given");
    device.touch(Command::SetMode(Mode::Analysis));
    assert_eq!(ready(&mut device), (Some(false), Some(false)), "watching");
    device.touch(Command::SetMode(Mode::Normal));
    device.until(Device::players_turn);
    assert_eq!(ready(&mut device), (Some(true), Some(true)), "back");
    device.play("e2e4");
    device.until(Device::engine_moved);
    assert_eq!(ready(&mut device), (Some(false), Some(false)), "a game");
    device.touch(Command::OpenSetup);
    assert_eq!(ready(&mut device), (Some(false), Some(false)), "suspended");
}

/// A hint asked of Gaia the opponent, overtaken by the player's move, never comes: once the game
/// is over, a browser may analyse and train again.
#[test]
fn a_hint_overtaken_by_a_move_is_waited_for_no_more() {
    let card = Card::new("web-old-hint");
    card.add_engines();
    card.prefer(&Preferences {
        opponent: Opponent::Strong,
        ..Preferences::default()
    });
    let mut device = Setup::on(&card).play();
    device.cast.hold("Gaia");
    device.touch(Command::Hint);
    assert_eq!(device.state().review_ready, Some(false));
    device.play("e2e4");
    device.tick();
    device.cast.release("Gaia");
    device.until(Device::engine_moved);
    device.end_the_game();
    device.tick();
    let state = device.state();
    assert_eq!(state.review_ready, Some(true));
    assert_eq!(state.practice_ready, Some(true));
    let fen = device.anchor().fen;
    number(device.order(review(None, &fen)));
}
