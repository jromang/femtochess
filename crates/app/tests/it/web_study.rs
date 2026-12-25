//! FemtoChess Web's study: variations, comparisons and reviews on the device's engines, training
//! on the e-board, the player's progress; the game stays as it is.

use femtochess_core::estimate::{self, Estimate};
use femtochess_core::exercise::Stage;
use femtochess_core::preferences::{Opponent, Preferences};
use femtochess_core::repertoire;
use femtochess_core::shakmaty::{Board, Chess, Color, Position};
use femtochess_ui_model::Command;
use serde_json::{Value, json};

#[cfg(target_os = "linux")]
use crate::support::Cast;
use crate::support::{Card, Device, Setup, TreeGame};

/// A device with Maia, Gaia beside it and an opening tree, a game ready.
fn study(card: &Card) -> Device {
    card.add_engines();
    card.add_tree();
    Setup::on(card).together(true).play()
}

/// Ticks until the browser's trial is over, polling it as the page does: its results.
fn results(device: &mut Device, trial: &Value) -> Value {
    let mut poll = trial.clone();
    poll["op"] = json!("exploreStatus");
    for _ in 0..100 {
        device.tick();
        let data = device.web(&poll);
        if data["busy"] == false {
            return data;
        }
        assert_eq!(data["busy"], true, "{data}");
    }
    panic!("still busy: {}", device.web(&poll));
}

#[test]
fn web_opening_uses_the_physical_training_session_and_keeps_the_game() {
    let card = Card::new("web-opening");
    let mut device = study(&card);
    let tree = || repertoire::Tree::read(&b"1. e4 e5 (1... c5) 2. Nf3 *"[..]).expect("a study");
    let state = device.state();
    let mut request = device.request("trainOpening");
    request["value"] = json!("study.pgn");
    request["side"] = json!("white");
    request["confirmed"] = json!(true);
    request["paused"] = state["paused"].clone();
    request["ply"] = json!(55);
    assert!(device.train(&request, tree()).is_null());
    request["ply"] = state["ply"].clone();
    assert!(device.guest(&request).is_null());
    assert!(device.web(&request).is_null(), "without the study");
    let original = device.game_pgn();
    assert_eq!(device.train(&request, tree()), json!(true));
    assert!(device.session().suspended());
    assert!(device.ui().opening_line().is_some());
    assert_eq!(
        device.ui().repertoires().of_file("study.pgn"),
        Some((Color::White, 0, 1))
    );
    assert!(device.train(&request, tree()).is_null());
    assert_eq!(device.web(&json!({"op":"editOpening"})), json!(false));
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
    let request = json!({"op":"progress"});
    assert!(device.guest(&request).is_null());
    let progress = device.web(&request);
    assert_eq!(progress["history"], json!(&history[2..]));
    assert_eq!(progress["games"], 12);
    assert!(progress["puzzles"].is_null());
}

/// The browser asks for the analysis of the position on the board.
fn review(device: &mut Device) -> Value {
    let mut request = device.request("reviewPosition");
    request["value"] = request["position"].clone();
    request
}

#[test]
fn web_game_analysis_yields_to_the_first_live_move_without_pausing() {
    let card = Card::new("web-review");
    let mut device = study(&card);
    let pgn = device.game_pgn();
    let mut request = review(&mut device);
    assert!(device.guest(&request).is_null());
    let first = device.web(&request);
    assert!(first.is_number());
    assert!(device.web(&request).is_null());
    request["revision"] = first;
    request["op"] = json!("explore");
    assert!(device.web(&request).is_null());
    let reply = results(&mut device, &request);
    assert!(
        reply["share"].is_number() && reply["best"].is_string(),
        "{reply}"
    );
    assert_eq!(device.game_pgn(), pgn);
    assert!(!device.session().suspended());
    request["op"] = json!("endExplore");
    assert_eq!(device.web(&request), json!(true));
    assert!(device.web(&request).is_null());

    device.cast.hold("Gaia");
    let mut trial = review(&mut device);
    trial["revision"] = device.web(&trial);
    device.tick();
    assert!(device.cast.holds_one(), "Gaia is on it");
    device.play("e2e4");
    device.tick();
    assert_eq!(device.plies(), 1);
    assert!(!device.session().suspended());
    assert!(!device.cast.holds_one(), "Gaia is stopped");
    trial["op"] = json!("exploreStatus");
    assert!(device.web(&trial).is_null());
    let fresh = review(&mut device);
    assert!(device.web(&fresh).is_null());
}

#[test]
fn web_game_analysis_distinguishes_mate_draw_and_a_missing_engine() {
    let card = Card::new("web-mate");
    let mut device = Setup::without_board(&card).start();
    let mut request = device.request("reviewPosition");
    let start = request["position"].as_str().expect("a FEN").to_string();
    for (fen, score, share) in [
        ("7k/6Q1/6K1/8/8/8/8/8 b - - 0 1", "1-0", json!(1.0)),
        ("8/8/8/8/8/6k1/6q1/7K w - - 0 1", "0-1", json!(0.0)),
        ("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1", "½-½", json!(0.5)),
        (start.as_str(), "", json!(null)),
    ] {
        request["value"] = json!(fen);
        request["op"] = json!("reviewPosition");
        request["revision"] = device.web(&request);
        device.tick();
        request["op"] = json!("exploreStatus");
        let data = device.web(&request);
        assert_eq!(data["busy"], false);
        assert_eq!(data["share"], share);
        assert_eq!(data["score"], score);
    }
    request["op"] = json!("endExplore");
    assert_eq!(device.web(&request), json!(true));
    assert!(!device.session().suspended());
}

/// The browser compares the moves of the position on the board, at 1600 and in its band.
fn comparison(device: &mut Device) -> Value {
    let state = device.state();
    let mut request = device.request("explore");
    request["value"] = state["fen"].clone();
    request["paused"] = state["paused"].clone();
    request["confirmed"] = json!(true);
    request["elo"] = json!(1600);
    request["band"] = json!(true);
    request
}

/// Asks for a comparison, in place of the one before: its results.
fn compare(device: &mut Device, request: &mut Value) -> Value {
    request["revision"] = device.web(request);
    results(device, request)
}

#[test]
fn web_comparison_changes_rating_without_changing_the_game() {
    let card = Card::new("web-compare");
    let mut device = study(&card);
    let pgn = device.game_pgn();
    let mut request = comparison(&mut device);
    assert!(device.guest(&request).is_null());
    for bad in [
        json!(599),
        json!(2601),
        json!(1600.5),
        json!("1600"),
        json!(null),
    ] {
        request["elo"] = bad;
        assert!(device.web(&request).is_null());
        assert!(!device.session().suspended());
    }
    request["elo"] = json!(1600);
    request["revision"] = device.web(&request);
    device.tick();
    let stale = request.clone();
    request["elo"] = json!(1100);
    let low = compare(&mut device, &mut request);
    assert!(device.web(&stale).is_null());
    assert_eq!(low["maia"][0]["probability"], 0.375, "{low}");
    assert_eq!(
        low["sample"],
        json!({"range":[1000,1199],"source":"fixture","games":1})
    );
    assert_eq!(low["moves"][0]["uci"], "g1f3");
    assert!(low["moves"][0]["rating"].is_null());
    request["elo"] = json!(1600);
    request["band"] = json!(false);
    let all = compare(&mut device, &mut request);
    assert_eq!(all["source"], "Gaia");
    assert!(all["lines"][0]["moves"][0].is_string());
    assert_eq!(all["sample"]["games"], 2);
    assert_eq!(all["maia"], json!([{"uci":"e2e4","probability":0.625}]));
    request["op"] = json!("endExplore");
    assert_eq!(device.web(&request), json!(true));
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
    let mut request = comparison(&mut device);
    let filtered = compare(&mut device, &mut request);
    assert_eq!(filtered["sample"]["games"], 1);
    assert_eq!(filtered["moves"][0]["draws"], 1);
    request["band"] = json!(false);
    let all = compare(&mut device, &mut request);
    assert_eq!(all["sample"]["games"], 17);
    let top = all["moves"].as_array().expect("moves");
    assert_eq!(top.len(), 8);
    assert!(top.iter().all(|m| m["draws"] == 2));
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
        let mut request = comparison(&mut device);
        for _ in 0..2 {
            let data = compare(&mut device, &mut request);
            assert!(data["sample"].is_null());
            assert!(data["lines"][0]["moves"][0].is_string());
            assert_eq!(data["maia"][0]["uci"].is_string(), together, "{data}");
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
    let mut request = comparison(&mut device);
    let data = compare(&mut device, &mut request);
    assert_eq!(data["maia"], json!([]));
    assert_eq!(data["lines"], json!([]));
    assert!(data["sample"].is_null());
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
    let mut request = comparison(&mut device);
    let data = compare(&mut device, &mut request);
    report("both");
    assert!(
        data["maia"][0]["probability"].is_number() && data["lines"][0]["moves"][0].is_string(),
        "{data}"
    );
}

#[test]
fn web_variations_keep_the_game_and_reject_late_results() {
    let card = Card::new("web-variation");
    let mut device = study(&card);
    let pgn = device.game_pgn();
    let before = device.state();
    let mut request = device.request("explore");
    request["paused"] = json!(false);
    request["confirmed"] = json!(true);
    request["value"] = json!("bad");
    assert!(device.web(&request).is_null());
    assert!(!device.session().suspended());
    request["value"] = before["fen"].clone();
    assert!(device.guest(&request).is_null());
    let first = device.web(&request);
    assert!(first.is_number());
    assert!(device.session().suspended());
    assert!(device.web(&request).is_null());
    device.tick();
    request["revision"] = first;
    let second = device.web(&request);
    request["op"] = json!("endExplore");
    assert!(device.web(&request).is_null(), "the first trial's");
    request["revision"] = second;
    let data = results(&mut device, &request);
    let e4 = data["moves"]
        .as_array()
        .expect("moves")
        .iter()
        .find(|m| m["uci"] == "e2e4")
        .expect("1. e4");
    assert_eq!(e4["wins"], 1);
    assert!(data["lines"][0]["moves"][0].is_string(), "{data}");
    assert_eq!(device.game_pgn(), pgn);
    assert_eq!(device.web(&request), json!(true));
    let after = device.state();
    for field in ["id", "ply", "fen", "phase", "paused"] {
        assert_eq!(before[field], after[field], "{field}");
    }
    assert_eq!(device.game_pgn(), pgn);

    // A move tried on the board during a trial is none of the game's: the pieces go back first.
    request["op"] = json!("explore");
    request["revision"] = json!(null);
    request["revision"] = device.web(&request);
    device.play("e2e4");
    device.tick();
    request["op"] = json!("endExplore");
    assert_eq!(device.web(&request), json!(true));
    assert!(device.session().suspended());
    device.touch(Command::CloseSetup);
    assert_eq!(device.game_pgn(), pgn);
    assert!(device.session().to_set_up());
    device.show(&Board::new());
    device.tick();
    assert!(!device.session().to_set_up());

    // A game paused before a trial stays so after it.
    device.touch(Command::OpenSetup);
    request["op"] = json!("explore");
    request["paused"] = json!(true);
    request["revision"] = json!(null);
    request["revision"] = device.web(&request);
    request["op"] = json!("endExplore");
    assert_eq!(device.web(&request), json!(true));
    assert!(device.session().suspended());
}
