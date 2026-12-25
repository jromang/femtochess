use super::support::*;
use super::*;

pub(super) fn variation_device(
    name: &str,
    board: Receiver<BoardEvent>,
    events: &Sender<BoardEvent>,
) -> (App, PathBuf) {
    use femtochess_core::shakmaty::uci::UciMove;
    let (mut device, card) = counted_app_fitting(
        name,
        &Census::default(),
        Opponent::HumanLike,
        true,
        board,
        events,
    );
    let mut builder = femtochess_otree::Builder::new(8, 64);
    let mv = UciMove::from_ascii(b"e2e4")
        .unwrap()
        .to_move(&Chess::default())
        .unwrap();
    builder.add_game(&[mv], 1600, 1650, Some(Color::White));
    let other = UciMove::from_ascii(b"g1f3")
        .unwrap()
        .to_move(&Chess::default())
        .unwrap();
    builder.add_game(&[other], 1100, 1100, None);
    let mut bytes = Vec::new();
    builder.write(&mut bytes, 1, "fixture").unwrap();
    let source: Box<dyn femtochess_platform::ReadSeek> = Box::new(std::io::Cursor::new(bytes));
    device
        .ui
        .set_tree(femtochess_otree::Tree::open(source).unwrap());
    (device, card)
}

#[test]
fn web_opening_uses_the_physical_training_session_and_keeps_the_game() {
    use serde_json::json;
    let (events, board) = mpsc::channel();
    let (mut device, card) = variation_device("web-opening", board, &events);
    let status = device
        .browser_action(&json!({"op":"state"}), false)
        .unwrap();
    let tree = || repertoire::Tree::read(&b"1. e4 e5 (1... c5) 2. Nf3 *"[..]).unwrap();
    let mut req = json!({"op":"trainOpening","value":"study.pgn","side":"white","confirmed":true,
       "paused":status["paused"],"id":status["id"],"position":status["fen"],"ply":55});
    assert!(device.start_web_opening(&req, tree()).is_none());
    req["ply"] = status["ply"].clone();
    assert!(device.browser_action(&req, true).is_none());
    assert!(device.browser_action(&req, false).is_none());
    let original = device.game_pgn();
    assert_eq!(device.start_web_opening(&req, tree()), Some(json!(true)));
    assert!(device.session.suspended());
    assert!(device.ui.opening_line().is_some());
    assert_eq!(
        device.ui.repertoires().of_file("study.pgn"),
        Some((Color::White, 0, 1))
    );
    assert!(device.start_web_opening(&req, tree()).is_none());
    assert_eq!(
        device.browser_action(&json!({"op":"editOpening"}), false),
        Some(json!(false))
    );
    tick_until(&mut device, |app| {
        app.ui
            .opening_line()
            .is_some_and(|line| line.stage() == femtochess_core::exercise::Stage::Find)
    });
    play_on_board(&events, &device, "e2e4");
    tick_until(&mut device, |app| {
        app.ui
            .opening_line()
            .is_some_and(|line| line.game().ply_count() > 0)
    });
    assert_eq!(original, device.game_pgn());
    assert!(card.join(repertoire::PATH).is_file());
    let _ = std::fs::remove_dir_all(card);
}

#[test]
fn web_progress_follows_counted_games_in_order() {
    use femtochess_core::estimate::{Estimate, Result};
    use serde_json::json;
    let (events, board) = mpsc::channel();
    let (mut device, card) = variation_device("web-stats", board, &events);
    let request = json!({"op":"progress"});
    assert!(device.browser_action(&request, true).is_none());
    let mut estimate = Estimate::default();
    let mut history = Vec::new();
    for i in 0..12 {
        estimate.count(&Result {
            opponent: "Maia".into(),
            rating: 1500,
            deviation: 80.,
            score: f64::from(i % 2),
        });
        history.push(estimate.elo().unwrap());
    }
    device.ui.set_estimate(&estimate.to_toml());
    let progress = device.browser_action(&request, false).unwrap();
    assert_eq!(progress["history"], json!(&history[2..]));
    assert_eq!(progress["games"], 12);
    assert!(progress["puzzles"].is_null());
    std::fs::remove_dir_all(card).unwrap();
}

#[test]
fn web_game_analysis_yields_to_the_first_live_move_without_pausing() {
    use serde_json::json;
    let (events, board) = mpsc::channel();
    let (mut device, card) = variation_device("web-review", board, &events);
    let pgn = device.game_pgn();
    let request = |device: &mut App| {
        let state = device
            .browser_action(&json!({"op":"state"}), false)
            .unwrap();
        json!({"op":"reviewPosition","id":state["id"],"ply":state["ply"],"position":state["fen"], "value":state["fen"]})
    };
    let mut req = request(&mut device);
    assert!(device.browser_action(&req, true).is_none());
    let first = device.browser_action(&req, false).unwrap();
    assert!(device.browser_action(&req, false).is_none());
    req["revision"] = first;
    req["op"] = json!("explore");
    assert!(device.browser_action(&req, false).is_none());
    req["op"] = json!("exploreStatus");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        device.tick();
        let reply = device.browser_action(&req, false).unwrap();
        if reply["busy"] == false {
            assert!(
                reply["share"].is_number() && reply["best"].is_string(),
                "{reply}"
            );
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(device.game_pgn(), pgn);
    assert!(!device.session.suspended());
    req["op"] = json!("endExplore");
    assert_eq!(device.browser_action(&req, false), Some(json!(true)));
    assert!(device.browser_action(&req, false).is_none());
    let mut trial = request(&mut device);
    trial["revision"] = device.browser_action(&trial, false).unwrap();
    device.tick();
    assert!(device.analyst.as_ref().unwrap().current_id().is_some());
    play_on_board(&events, &device, "e2e4");
    device.tick();
    assert_eq!(device.session.game().ply_count(), 1);
    assert!(!device.session.suspended());
    assert!(device.analyst.as_ref().unwrap().current_id().is_none());
    trial["op"] = json!("exploreStatus");
    assert!(device.browser_action(&trial, false).is_none());
    let fresh = request(&mut device);
    assert!(device.browser_action(&fresh, false).is_none());
    std::fs::remove_dir_all(card).unwrap();
}

#[test]
fn web_game_analysis_distinguishes_mate_draw_and_a_missing_engine() {
    use serde_json::json;
    let card = empty_card("web-mate");
    let mut device = app(&card, SharedStore::default(), None);
    let state = device
        .browser_action(&json!({"op":"state"}), false)
        .unwrap();
    let mut req = json!({"id":state["id"],"ply":state["ply"],"position":state["fen"]});
    for (fen, score, share) in [
        ("7k/6Q1/6K1/8/8/8/8/8 b - - 0 1", "1-0", json!(1.0)),
        ("8/8/8/8/8/6k1/6q1/7K w - - 0 1", "0-1", json!(0.0)),
        ("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1", "½-½", json!(0.5)),
        (state["fen"].as_str().unwrap(), "", json!(null)),
    ] {
        req["value"] = json!(fen);
        req["op"] = json!("reviewPosition");
        req["revision"] = device.browser_action(&req, false).unwrap();
        device.tick();
        req["op"] = json!("exploreStatus");
        let data = device.browser_action(&req, false).unwrap();
        assert_eq!(data["busy"], false);
        assert_eq!(data["share"], share);
        assert_eq!(data["score"], score);
    }
    req["op"] = json!("endExplore");
    device.browser_action(&req, false).unwrap();
    assert!(!device.session.suspended());
}

pub(super) fn comparison_request(device: &mut App) -> serde_json::Value {
    use serde_json::json;
    let state = device
        .browser_action(&json!({"op":"state"}), false)
        .unwrap();
    json!({"op":"explore","id":state["id"],"ply":state["ply"],"position":state["fen"],
        "value":state["fen"],"paused":state["paused"],"confirmed":true,"elo":1600,"band":true})
}

pub(super) fn compare_moves(
    device: &mut App,
    request: &mut serde_json::Value,
) -> serde_json::Value {
    use serde_json::json;
    request["revision"] = device.browser_action(request, false).unwrap();
    let mut poll = request.clone();
    poll["op"] = json!("exploreStatus");
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        device.tick();
        let data = device.browser_action(&poll, false).unwrap();
        if data["busy"] == false {
            return data;
        }
        assert!(Instant::now() < deadline, "{data}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn web_comparison_changes_rating_without_changing_the_game() {
    use serde_json::json;
    let (events, board) = mpsc::channel();
    let (mut device, card) = variation_device("web-compare", board, &events);
    let pgn = device.game_pgn();
    let mut req = comparison_request(&mut device);
    assert!(device.browser_action(&req, true).is_none());
    for bad in [
        json!(599),
        json!(2601),
        json!(1600.5),
        json!("1600"),
        json!(null),
    ] {
        req["elo"] = bad;
        assert!(device.browser_action(&req, false).is_none());
        assert!(!device.session.suspended());
    }
    req["elo"] = json!(1600);
    req["revision"] = device.browser_action(&req, false).unwrap();
    device.tick();
    let stale = req.clone();
    req["elo"] = json!(1100);
    let low = compare_moves(&mut device, &mut req);
    assert!(device.browser_action(&stale, false).is_none());
    assert_eq!(low["maia"][0]["probability"], 0.375, "{low}");
    assert_eq!(
        low["sample"],
        json!({"range":[1000,1199],"source":"fixture","games":1})
    );
    assert_eq!(low["moves"][0]["uci"], "g1f3");
    assert!(low["moves"][0]["rating"].is_null());
    req["elo"] = json!(1600);
    req["band"] = json!(false);
    let all = compare_moves(&mut device, &mut req);
    assert_eq!(all["source"], "Gaia");
    assert!(all["lines"][0]["moves"][0].is_string());
    assert_eq!(all["sample"]["games"], 2);
    assert_eq!(all["maia"], json!([{"uci":"e2e4","probability":0.625}]));
    req["op"] = json!("endExplore");
    device.browser_action(&req, false).unwrap();
    assert!(!device.session.suspended());
    assert_eq!(device.game_pgn(), pgn);
    std::fs::remove_dir_all(card).unwrap();
}

#[test]
fn web_comparison_filters_before_ranking_and_counts_the_long_tail() {
    let (events, board) = mpsc::channel();
    let (mut device, card) = variation_device("web-compare-tail", board, &events);
    let mut builder = femtochess_otree::Builder::new(8, 64);
    let moves = Chess::default().legal_moves();
    for &mv in &moves[..8] {
        for _ in 0..2 {
            builder.add_game(&[mv], 1100, 1100, None);
        }
    }
    builder.add_game(&[moves[8]], 1600, 1600, None);
    let mut bytes = Vec::new();
    builder.write(&mut bytes, 1, "tail").unwrap();
    let source: Box<dyn femtochess_platform::ReadSeek> = Box::new(std::io::Cursor::new(bytes));
    device
        .ui
        .set_tree(femtochess_otree::Tree::open(source).unwrap());
    let mut req = comparison_request(&mut device);
    let filtered = compare_moves(&mut device, &mut req);
    assert_eq!(filtered["sample"]["games"], 1);
    assert_eq!(filtered["moves"][0]["draws"], 1);
    req["band"] = serde_json::json!(false);
    let all = compare_moves(&mut device, &mut req);
    assert_eq!(all["sample"]["games"], 17);
    let top = all["moves"].as_array().unwrap();
    assert_eq!(top.len(), 8);
    assert!(top.iter().all(|m| m["draws"] == 2));
    std::fs::remove_dir_all(card).unwrap();
}

#[test]
fn web_comparison_degrades_per_source_and_reuses_workers() {
    for (name, together) in [("web-both", true), ("web-one", false)] {
        let census = Census::default();
        let (events, board) = mpsc::channel();
        let (mut device, card) =
            counted_app_fitting(name, &census, Opponent::Strong, together, board, &events);
        let mut req = comparison_request(&mut device);
        for _ in 0..2 {
            let data = compare_moves(&mut device, &mut req);
            assert!(data["sample"].is_null());
            assert!(data["lines"][0]["moves"][0].is_string());
            assert_eq!(data["maia"][0]["uci"].is_string(), together, "{data}");
        }
        assert_eq!(census.most(), if together { 2 } else { 1 });
        std::fs::remove_dir_all(card).unwrap();
    }
    let card = empty_card("web-missing-models");
    std::fs::create_dir_all(&card).unwrap();
    let mut device = app(&card, SharedStore::default(), None);
    let mut req = comparison_request(&mut device);
    let data = compare_moves(&mut device, &mut req);
    assert_eq!(data["maia"], serde_json::json!([]));
    assert_eq!(data["lines"], serde_json::json!([]));
    assert!(data["sample"].is_null());
    std::fs::remove_dir_all(card).unwrap();
}

/// Run alone so the process high-water mark excludes other tests.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the fetched data"]
fn web_comparison_memory() {
    let report = |stage: &str| {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        for line in status
            .lines()
            .filter(|l| l.starts_with("VmRSS:") || l.starts_with("VmHWM:"))
        {
            eprintln!("{stage} {line}");
        }
    };
    let root = femtochess_test_support::data("");
    let card = empty_card("web-real-comparison");
    for file in [
        "engines/maia3/maia3-5m-int8.safetensors",
        femtochess_gaia::NETWORK,
    ] {
        let dest = card.join(file);
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::copy(root.join(file), dest).unwrap();
    }
    let (events, board) = mpsc::channel();
    let mut caps = capabilities(true);
    caps.maia_and_gaia = true;
    report("before");
    let mut device = app_overridden(
        &card,
        SharedStore::default(),
        Some(board),
        caps,
        TestClock::at(Some(DEC_15_2330)),
        Overrides {
            engine: Some("maia3-5m-int8".into()),
            ..Default::default()
        },
    );
    events
        .send(BoardEvent::Pieces(codes_from_board(
            &Board::new(),
            Orientation::WhiteBottom,
        )))
        .unwrap();
    tick_until(&mut device, |app| {
        app.session().phase() == Phase::HumanToMove
    });
    let mut req = comparison_request(&mut device);
    let data = compare_moves(&mut device, &mut req);
    report("both");
    assert!(
        data["maia"][0]["probability"].is_number() && data["lines"][0]["moves"][0].is_string(),
        "{data}"
    );
    std::fs::remove_dir_all(card).unwrap();
}

#[test]
fn web_variations_keep_the_game_and_reject_late_results() {
    use serde_json::json;
    let (events, board) = mpsc::channel();
    let (mut device, card) = variation_device("web-variation", board, &events);
    let pgn = device.game_pgn();
    let state = json!({"op":"state"});
    let before = device.browser_action(&state, false).unwrap();
    let mut req = json!({"id":before["id"],"ply":before["ply"],"position":before["fen"],
        "op":"explore","paused":false,"confirmed":true,"value":"bad"});
    assert!(device.browser_action(&req, false).is_none());
    assert!(!device.session.suspended());
    req["value"] = before["fen"].clone();
    assert!(device.browser_action(&req, true).is_none());
    let first = device.browser_action(&req, false).unwrap();
    assert!(device.session.suspended());
    assert!(device.browser_action(&req, false).is_none());
    device.tick();
    req["revision"] = first.clone();
    let second = device.browser_action(&req, false).unwrap();
    req["op"] = json!("endExplore");
    assert!(device.browser_action(&req, false).is_none());
    req["revision"] = second;
    req["op"] = json!("exploreStatus");
    let deadline = Instant::now() + Duration::from_secs(5);
    let data = loop {
        device.tick();
        let data = device.browser_action(&req, false).unwrap();
        if data["busy"] == false {
            break data;
        }
        assert!(Instant::now() < deadline, "{data}");
        std::thread::sleep(Duration::from_millis(10));
    };
    let e4 = data["moves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["uci"] == "e2e4")
        .unwrap();
    assert_eq!(e4["wins"], 1);
    assert!(data["lines"][0]["moves"][0].is_string(), "{data}");
    assert_eq!(device.game_pgn(), pgn);
    req["op"] = json!("endExplore");
    device.browser_action(&req, false).unwrap();
    let after = device.browser_action(&state, false).unwrap();
    for field in ["id", "ply", "fen", "phase", "paused"] {
        assert_eq!(before[field], after[field], "{field}");
    }
    assert_eq!(device.game_pgn(), pgn);
    req["op"] = json!("explore");
    req["revision"] = json!(null);
    req["revision"] = device.browser_action(&req, false).unwrap();
    play_on_board(&events, &device, "e2e4");
    device.tick();
    req["op"] = json!("endExplore");
    device.browser_action(&req, false).unwrap();
    assert!(device.session.suspended());
    device.command(Command::CloseSetup);
    assert_eq!(device.game_pgn(), pgn);
    assert!(device.session.to_set_up());
    events
        .send(BoardEvent::Pieces(codes_from_board(
            &Board::new(),
            Orientation::WhiteBottom,
        )))
        .unwrap();
    device.tick();
    assert!(!device.session.to_set_up());

    device.command(Command::OpenSetup);
    req["op"] = json!("explore");
    req["paused"] = json!(true);
    req["revision"] = json!(null);
    req["revision"] = device.browser_action(&req, false).unwrap();
    req["op"] = json!("endExplore");
    device.browser_action(&req, false).unwrap();
    assert!(device.session.suspended());
    std::fs::remove_dir_all(card).unwrap();
}
