use super::support::*;
use super::updates::*;
use super::web_study::*;
use super::web_updates::*;
use super::*;

#[test]
fn shared_profiles_survive_restart_and_only_start_replaces_play() {
    use femtochess_core::preferences::{ColorChoice, TutorLevel};
    use serde_json::json;
    let root = empty_card("playing-profiles");
    let store = SharedStore::default();
    let mut device = app(&root, store.clone(), None);
    let status = device
        .browser_action(&json!({"op":"state"}), false)
        .expect("state");
    let mut save = json!({
        "op":"saveProfile","value":"Rapide [B90] {x}","revision":0,"engine":"HumanLike",
        "elo":1650,"color":"Black","clock":"5+3","tutor":"mistakes",
        "id":status["id"],"ply":status["ply"],"position":status["fen"]
    });
    let before = device.ui.preferences().clone();
    assert!(device.browser_action(&save, true).is_none());
    assert_eq!(device.browser_action(&save, false), Some(json!(true)));
    save["value"] = json!("Stale");
    assert!(device.browser_action(&save, false).is_none());
    save["revision"] = json!(1);
    save["voicePack"] = json!("missing-voice");
    assert!(device.browser_action(&save, false).is_none());
    save["voicePack"] = json!("");
    save["clock"] = json!("999999999999999999+0");
    assert!(device.browser_action(&save, false).is_none());
    device.command(Command::OpenNewGame);
    device.command(Command::Color(ColorChoice::White));
    device.command(Command::SetElo(1250));
    device.command(Command::OpenSettings);
    device.command(Command::OpenProfiles);
    device.command(Command::SaveProfile);
    assert_eq!(device.ui.profiles().len(), 2);
    assert_eq!(device.ui.preferences(), &before);
    drop(device);
    let mut device = app(&root, store, None);
    assert_eq!(device.ui.profiles().len(), 2);
    let id = device.session.game_id();
    for (i, elo) in [(0, 1650), (1, 1250), (0, 1650)] {
        device.command(Command::OpenSettings);
        device.command(Command::OpenProfiles);
        device.command(Command::PickProfile(i));
        assert_eq!(device.ui.current_profile().elo, elo);
        assert_eq!(device.session.game_id(), id);
        assert_eq!(device.ui.preferences(), &before);
    }
    device.command(Command::Start);
    let p = device.ui.preferences();
    assert_eq!(p.color, ColorChoice::Black);
    assert_eq!(p.tutor, TutorLevel::Mistakes);
    assert_eq!(p.cadence.text(), "5+3");
    assert_eq!(p.elo, 1650);
    let id = device.session.game_id();
    device.command(Command::OpenSettings);
    device.command(Command::OpenProfiles);
    device.command(Command::PickProfile(1));
    device.command(Command::CloseNewGame);
    assert_eq!(device.session.game_id(), id);
    assert_eq!(device.ui.preferences().elo, 1650);
    drop(device);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn damaged_profile_file_is_kept() {
    let root = empty_card("broken-profiles");
    std::fs::create_dir_all(root.join("config")).expect("dir");
    let path = root.join("config/profiles.json");
    std::fs::write(&path, "bad profile").expect("write");
    let mut device = app(&root, SharedStore::default(), None);
    device.command(Command::OpenSettings);
    device.command(Command::OpenProfiles);
    device.command(Command::SaveProfile);
    assert!(device.ui.profiles().is_empty());
    assert_eq!(std::fs::read_to_string(path).expect("read"), "bad profile");
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn web_diagrams_need_a_legal_confirmed_position_and_the_same_game() {
    use serde_json::json;
    let card = empty_card("web-diagram");
    let (events, board) = mpsc::channel();
    let (tx, requests) = mpsc::channel();
    let mut device = app_lit(&card, board, tx);
    let status = json!({"op":"state"});
    let codes = codes_from_board(&Board::new(), Orientation::WhiteBottom);
    events
        .send(BoardEvent::Occupancy(codes.map(|p| !p.is_empty())))
        .expect("fields");
    events.send(BoardEvent::Pieces(codes)).expect("position");
    device.tick();
    let state = device.browser_action(&status, false).expect("state");
    assert!(state.get("actual").is_none());
    assert_eq!(
        state["occupied"],
        format!("{}{}{}", "1".repeat(16), "0".repeat(32), "1".repeat(16))
    );
    assert!(
        device
            .browser_action(&status, true)
            .expect("spectator")
            .get("occupied")
            .is_none()
    );
    let id = device.session.game_id();
    let legal = "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2";
    let mut play = json!({"op":"position","id":id,"position":state["fen"],"ply":0,"value":legal,"paused":false});
    assert!(device.browser_action(&play, false).is_none());
    play["confirmed"] = json!(true);
    assert!(device.browser_action(&play, true).is_none());
    for bad in [
        "4k3/8/8/8/8/8/8/8 w - - 0 1",
        "4k3/4K3/8/8/8/8/8/8 w - - 0 1",
        "4k3/8/8/8/8/8/4P3/4K3 w K - 0 1",
        "4k3/8/8/8/8/8/4P3/4K3 w - e6 0 1",
        "4k3/8/8/8/8/8/4R3/4K3 w - - 0 1",
    ] {
        play["value"] = json!(bad);
        assert_eq!(
            device.browser_action(&json!({"op":"validatePosition","value":bad}), false),
            Some(json!(false)),
            "{bad}"
        );
        assert!(device.browser_action(&play, false).is_none());
    }
    assert_eq!(device.session.game_id(), id);
    assert!(
        !requests
            .try_iter()
            .any(|r| matches!(r, BoardRequest::Follow(_)))
    );
    assert_eq!(
        device.browser_action(&json!({"op":"validatePosition","value":legal}), false),
        Some(json!(true))
    );
    device.command(Command::OpenSetup);
    play["value"] = json!(legal);
    assert!(
        device.browser_action(&play, false).is_none(),
        "changed pause state"
    );
    play["paused"] = json!(true);
    assert_eq!(device.browser_action(&play, false), Some(json!(true)));
    assert!(!device.session.suspended());
    assert!(device.browser_action(&play, false).is_none(), "stale game");
    assert_eq!(
        device.browser_action(&status, false).expect("live")["fen"],
        legal
    );
    assert!(
        requests.try_iter().any(
            |r| matches!(r,BoardRequest::Follow(pos) if *pos==*device.session.game().current())
        )
    );
    events
        .send(BoardEvent::Disconnected(Lost::Unplugged))
        .expect("offline");
    device.tick();
    let lost = device.browser_action(&status, false).expect("offline");
    assert!(lost.get("occupied").is_none() && lost.get("actual").is_none());
    let _ = std::fs::remove_dir_all(card);
}

#[test]
fn web_practice_never_plays_a_trial_move_or_stops_a_live_game() {
    use serde_json::json;
    let (events, board) = mpsc::channel();
    let (mut device, card) = variation_device("web-practice", board, &events);
    let status = json!({"op":"state"});
    let request = |state: &serde_json::Value| {
        json!({"op":"practice","id":state["id"],
         "position":state["fen"],"ply":state["ply"],"paused":state["paused"],"confirmed":true})
    };
    let original = device.game_pgn();
    let state = device.browser_action(&status, false).unwrap();
    assert_eq!(state["practiceReady"], true);
    let mut req = request(&state);
    assert!(device.browser_action(&req, true).is_none());
    req["confirmed"] = json!(false);
    assert!(device.browser_action(&req, false).is_none());
    req["confirmed"] = json!(true);
    device.browser_action(&req, false).unwrap();
    assert!(device.session.suspended());
    assert!(device.browser_action(&req, false).is_none());
    play_on_board(&events, &device, "d2d4");
    device.tick();
    let reading = device.browser_action(&status, false).unwrap();
    assert_ne!(reading["actual"], state["actual"]);
    assert_eq!(reading["fen"], state["fen"]);
    assert_eq!(reading["practiceReady"], true);
    assert_eq!(original, device.game_pgn());
    device.command(Command::CloseSetup);
    assert_eq!(original, device.game_pgn());
    events
        .send(BoardEvent::Pieces(codes_from_board(
            &Board::new(),
            Orientation::WhiteBottom,
        )))
        .unwrap();
    device.tick();
    play_on_board(&events, &device, "e2e4");
    device.tick();
    let live = device.browser_action(&status, false).unwrap();
    assert_eq!(live["practiceReady"], false);
    assert!(device.browser_action(&request(&live), false).is_none());
    assert!(!device.session.suspended());
    std::fs::remove_dir_all(card).unwrap();
}

#[test]
fn web_reads_piece_sensors_in_the_sessions_orientation() {
    use serde_json::json;
    let (events, board) = mpsc::channel();
    let mut device = app(
        &empty_card("web-flipped"),
        SharedStore::default(),
        Some(board),
    );
    events
        .send(BoardEvent::Pieces(codes_from_board(
            &Board::new(),
            Orientation::BlackBottom,
        )))
        .expect("start");
    device.tick();
    assert_eq!(device.session.orientation(), Orientation::BlackBottom);
    device.command(Command::OpenSetup);
    let placement = "4k3/8/8/8/4P3/8/8/4K3";
    events
        .send(BoardEvent::Pieces(codes_from_board(
            &placement.parse().expect("diagram"),
            Orientation::BlackBottom,
        )))
        .expect("sensors");
    device.tick();
    let live = device
        .browser_action(&json!({"op":"state"}), false)
        .expect("live");
    assert_eq!(live["actual"], placement);
    assert!(live.get("occupied").is_none());
}

/// Live application harness for the headless browser smoke test.
#[test]
#[ignore = "use tools/web/smoke.py"]
fn web_browser_fixture() {
    let dir = empty_card("web-browser");
    if std::env::var_os("WEB_PROGRESS_FIXTURE").is_some() {
        install_test_puzzle(&dir);
        std::fs::create_dir_all(dir.join("config")).unwrap();
        let mut training = puzzle::Progress::new(1500);
        let mut rating = estimate::Estimate::default();
        for solved in [true, false, true] {
            training.score("0000H", 916, solved);
            rating.count(&estimate::Result {
                opponent: "Maia".into(),
                rating: 1500,
                deviation: 80.,
                score: f64::from(solved),
            });
        }
        std::fs::write(dir.join(puzzle::PATH), training.to_toml()).unwrap();
        std::fs::write(dir.join(estimate::PATH), rating.to_toml()).unwrap();
    }
    if std::env::var_os("WEB_PERSONAL_FIXTURE").is_some() {
        std::fs::create_dir_all(dir.join("config")).expect("config");
        let p = Preferences {
            language: "fr".into(),
            computer: Some(("private-bridge".into(), "Private study".into())),
            ..Preferences::default()
        };
        let mut training = puzzle::Progress::new(1520);
        training.solved = 12;
        for (path, text) in [
            (preferences::PATH, p.to_toml()),
            (estimate::PATH, estimate::Estimate::default().to_toml()),
            (puzzle::PATH, training.to_toml()),
            (repertoire::PATH, repertoire::Progress::default().to_toml()),
            ("config/private.toml", "never-export".into()),
        ] {
            std::fs::write(dir.join(path), text).expect("fixture");
        }
    }
    let (events, board) = mpsc::channel();
    let (requests, _receiver) = mpsc::channel();
    let mut device = if std::env::var_os("WEB_VARIATION_FIXTURE").is_some() {
        variation_device("web-variation-fixture", board, &events).0
    } else if std::env::var_os("WEB_OCCUPANCY_FIXTURE").is_some() {
        let device = app_lit(&dir, board, requests);
        let codes = codes_from_board(&Board::new(), Orientation::WhiteBottom);
        events
            .send(BoardEvent::Occupancy(codes.map(|p| !p.is_empty())))
            .expect("fields");
        events.send(BoardEvent::Pieces(codes)).expect("start");
        device
    } else if std::env::var_os("WEB_UPDATES_FIXTURE").is_some() {
        web_updater(&dir, &Releases::publish(), &Arc::default())
    } else {
        let device = app(&dir, SharedStore::default(), Some(board));
        events
            .send(BoardEvent::Pieces(codes_from_board(
                &Board::new(),
                Orientation::WhiteBottom,
            )))
            .expect("start");
        device
    };
    let server =
        femtochess_web::Server::start([127, 0, 0, 1].into(), 0, Some(dir.clone())).expect("listen");
    println!(
        "WEB_FIXTURE {}#pair={}",
        server.address,
        server.pairing_code().expect("pin")
    );
    device.web = Some(server);
    // The browser test can send physical moves and complete setup positions.
    let (tx, physical) = mpsc::sync_channel(1);
    if std::env::var_os("WEB_PRACTICE_FIXTURE").is_some() {
        std::thread::spawn(move || {
            for line in std::io::stdin().lines() {
                if tx.send(line.unwrap()).is_err() {
                    break;
                }
            }
        });
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(180) {
        if let Ok(line) = physical.try_recv() {
            if let Some(fen) = line.strip_prefix("fen ") {
                let position = crate::web::diagram(fen).unwrap();
                events
                    .send(BoardEvent::Pieces(codes_from_board(
                        position.board(),
                        Orientation::WhiteBottom,
                    )))
                    .unwrap();
            } else {
                play_on_board(&events, &device, line.trim());
            }
        }
        device.tick();
        std::thread::sleep(TICK);
    }
}

#[test]
fn web_observers_stale_commands_and_online_games_are_read_only() {
    use femtochess_core::clock::TimeControl;
    use serde_json::json;
    let card = empty_card("web-safety");
    let mut device = app(&card, SharedStore::default(), None);
    let status = json!({"op":"state"});
    let guest = device.browser_action(&status, true).expect("guest view");
    for key in ["actual", "lines", "expected", "pending", "switchSides"] {
        assert!(guest.get(key).is_none());
    }
    let change = |state: &serde_json::Value| {
        json!({"op":"language","value":"fr",
        "id":state["id"],"ply":state["ply"],"position":state["fen"]})
    };
    let valid = change(&guest);
    assert!(device.browser_action(&valid, true).is_none());
    let mut stale = valid.clone();
    stale["ply"] = json!(30);
    assert!(device.browser_action(&stale, false).is_none());
    assert_eq!(device.ui.language(), ui_model::Language::En);
    assert!(device.browser_action(&valid, false).is_some());
    assert_eq!(device.ui.language(), ui_model::Language::Fr);
    device.session.start_remote(
        Chess::default(),
        &[],
        Color::White,
        TimeControl::fischer(5, 0),
        Duration::ZERO,
    );
    let online = device.browser_action(&status, false).expect("live");
    assert_eq!(online["online"], true);
    assert!(
        device
            .browser_action(&json!({"op":"progress"}), false)
            .is_none()
    );
    assert!(online.get("lines").is_none());
    assert!(device.browser_action(&change(&online), false).is_none());
    let mut trial = change(&online);
    trial["op"] = json!("explore");
    trial["confirmed"] = json!(true);
    trial["paused"] = online["paused"].clone();
    trial["value"] = online["fen"].clone();
    assert!(device.browser_action(&trial, false).is_none());
    trial["op"] = json!("reviewPosition");
    assert!(device.browser_action(&trial, false).is_none());
    trial["op"] = json!("practice");
    assert!(device.browser_action(&trial, false).is_none());
    assert!(device.browser_action(&json!({"op":"pgn"}), false).is_none());
}

#[test]
fn web_settings_open_pair_and_revoke() {
    let dir = empty_card("web-settings");
    let mut parts = capabilities(true);
    parts.wifi = true;
    let mut device = app_on_network(&dir, &SharedSecrets::default(), parts);
    let server = femtochess_web::Server::start([127, 0, 0, 1].into(), 0, None).expect("loopback");
    let url = server.address.clone();
    device.command(Command::OpenSettings);
    device.command(Command::OpenWeb);
    let page = |app: &App| {
        let ui_model::View::Wifi(view) = ui_model::view(&app.session, &app.ui, "Maia", app.now())
        else {
            panic!("expected pairing screen")
        };
        view
    };
    assert_eq!(page(&device).actions[0].command, Command::ToggleWeb);
    assert!(page(&device).qr.is_none());
    device
        .ui
        .web_start_error(server.ip, &std::io::Error::other("TCP 8647"));
    let failure = page(&device);
    assert!(failure.problem && failure.qr.is_none());
    assert_eq!(failure.text, "TCP 8647");
    assert_eq!(failure.detail, server.ip.to_string());
    assert_eq!(failure.actions[0].command, Command::ToggleWeb);
    device
        .ui
        .web_status(Some(&url), server.pairing_code(), false);
    assert!(page(&device).qr.is_some());
    assert_eq!(page(&device).text, url);
    device.ui.web_status(Some(&url), Some(""), false);
    assert!(page(&device).qr.is_none());
    assert!(page(&device).detail.is_empty());
    device.web = Some(server);
    device.command(Command::ToggleWeb);
    assert!(device.web.is_none());
    assert_ne!(page(&device).text, url);
}
