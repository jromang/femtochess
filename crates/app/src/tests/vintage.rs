use super::support::*;
use super::*;

/// Every program offered on a ROM is played by a machine of `femtochess_retro`.
#[test]
fn every_rom_program_is_played_by_a_machine() {
    for set in rom_programs() {
        assert!(femtochess_retro::machines::plays(set), "{set}");
    }
}

/// Exercise the actual menu values, including non-consecutive levels.
#[test]
#[ignore = "needs the ROMs"]
fn hmcs_menu_levels_play_from_their_roms() {
    check_menu_levels(&["cpchess2", "pchess", "electrio", "mk12", "pmicrodx"]);
    check_menu_levels(&["sjunior", "sroyal", "granada", "supra"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn elite_2265_menu_levels_play_from_their_roms() {
    check_menu_levels(&["feagv2", "feagv3"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn elite_2325_menu_levels_play_from_their_roms() {
    check_menu_levels(&["feagv6", "feagv6_oc", "feagv7a_oc", "feagv7c_oc"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn elite_v9_menu_levels_play_from_their_roms() {
    check_menu_levels(&[
        "feagv9",
        "feagv9_oc",
        "feagv9a",
        "feagv9a_oc",
        "feagv9b",
        "feagv9b_oc",
        "feagv9c",
        "feagv9c_oc",
    ]);
}

#[test]
#[ignore = "needs the ROMs"]
fn genius66_menu_levels_play_from_their_roms() {
    check_menu_levels(&["gen32_oc", "gen32a_oc", "gen32l_oc"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn modular24_menu_levels_play_from_their_roms() {
    check_menu_levels(&[
        "port32_oc",
        "port32a_oc",
        "port32b_oc",
        "lyon32_oc",
        "van32_oc",
        "lond32_oc",
    ]);
}

#[test]
#[ignore = "needs the ROMs"]
fn berlin24_menu_levels_play_from_their_roms() {
    check_menu_levels(&["berl16_oc", "berl16a_oc", "berl16l_oc"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn cc1_menu_levels_play_from_their_roms() {
    check_menu_levels(&["cc1", "cc1x"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn conic_menu_levels_play_from_their_roms() {
    check_menu_levels(&["cncchess2", "cncchess2x"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn saitek_dpp_menu_levels_play_from_their_roms() {
    check_menu_levels(&["coronax", "tkingx"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn milano_menu_levels_play_from_their_roms() {
    check_menu_levels(&["milano10", "milanoa10", "nshort10", "nshort20"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn amsterdam_menu_levels_play_from_their_roms() {
    check_menu_levels(&["concams", "concams5", "concams8"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn osa_menu_levels_play_from_their_roms() {
    check_menu_levels(&[
        "osa_maestroa",
        "osa_maestro",
        "osa_maestroa2",
        "osa_maestrob1",
        "osa_maestrob2",
        "osa_maestrob3",
        "osa_maestroc1",
        "osa_maestroc2",
        "osa_maestroc3",
        "osa_maestrod2",
        "osa_maestrodp",
        "osa_maestrodpp",
        "osa_analystb",
        "osa_analystc1",
        "osa_analystc2",
        "osa_analystc3",
        "osa_analystd1",
        "osa_analyst",
        "osa_analystdp",
        "osa_analystdpp",
        "osa_bforce",
        "osa_sparc",
        "osa_sparc512a",
    ]);
}

#[test]
#[ignore = "needs the ROMs"]
fn arm_menu_levels_play_from_their_roms() {
    check_menu_levels(&[
        "risc2500",
        "risc2500a",
        "montreux",
        "tascr30",
        "tascr30a",
        "tascr30b",
        "tascr30g",
        "tascr40",
        "tascr40a",
        "tascr40b",
        "tascr40g",
        "mrisc",
        "mrisca",
        "mrisc2",
    ]);
}

#[test]
#[ignore = "needs the ROMs"]
fn u880_menu_levels_play_from_their_roms() {
    check_menu_levels(&["lc80e", "poly880s", "slc1a"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn h8s_menu_levels_play_from_their_roms() {
    check_menu_levels(&["sdiamond", "ssapphire"]);
}

fn check_menu_levels(sets: &[&str]) {
    use femtochess_core::shakmaty::uci::UciMove;
    use femtochess_retro::{machines, rom};

    let start = Chess::default();
    let mut position = start.clone();
    let e4 = "e2e4"
        .parse::<UciMove>()
        .expect("e4")
        .to_move(&position)
        .expect("legal");
    position.play_unchecked(e4);
    let history = [start, position.clone()];
    for &set in sets {
        let archive = femtochess_test_support::rom_archive(rom::archive_set(set));
        let bytes = rom::load_set(&archive, set).expect(set);
        let mut engine = machines::engine(set, &bytes).expect(set);
        let levels = preferences::vintage_levels(set);
        assert!(!levels.is_empty());
        for level in levels {
            engine.set_option("Level", level.option);
            let result = engine.go(&position, &history, &femtochess_engines::Limits::default());
            assert!(
                result.is_some_and(|r| position.is_legal(r.best)),
                "{set} level {}",
                level.option
            );
        }
    }
}

/// Progress counts checked sets, even if the card is missing all of them.
#[test]
fn rom_scan_completes_on_an_empty_card() {
    let mut next = 0;
    let offered =
        crate::rom_cache::vintages(&empty_card("rom-scan"), None, false, |checked, total| {
            assert_eq!(total, rom_programs().len());
            assert_eq!(checked, next);
            next += 1;
        });
    assert_eq!(next, rom_programs().len() + 1);
    assert_eq!(offered.programs, ["turochamp", "microchess"]);
    assert!(offered.modules.is_empty());
}

/// At each request, the wall clock's time and the live machine's (none before it is live).
type Seen = Arc<Mutex<Vec<(f64, Option<f64>)>>>;

/// The Stratos, its machine's time noted at each request with the wall clock's.
struct Watched {
    machine: femtochess_retro::stratos::Stratos,
    started: Instant,
    seen: Seen,
}

impl Engine for Watched {
    fn name(&self) -> &str {
        self.machine.name()
    }

    fn set_option(&mut self, name: &str, value: &str) {
        self.machine.set_option(name, value);
    }

    fn new_game(&mut self) {
        self.machine.new_game();
    }

    fn idle(&mut self) -> Option<Duration> {
        self.machine.idle()
    }

    fn go(
        &mut self,
        position: &femtochess_core::shakmaty::Chess,
        history: &[femtochess_core::shakmaty::Chess],
        limits: &femtochess_engines::Limits,
    ) -> Option<femtochess_engines::SearchResult> {
        let seen = (
            self.started.elapsed().as_secs_f64(),
            self.machine.live_seconds(),
        );
        if let Ok(mut all) = self.seen.lock() {
            all.push(seen);
        }
        self.machine.go(position, history, limits)
    }
}

/// A vintage game in real time as the application plays it: the Stratos from the card at a
/// five-minute game (its `c1`), live as the preferences have it by default, on an engine
/// worker, against the session's clocks; the player moves after eight seconds each time
/// (longer than the hands take on the machine's board). The machine's time keeps pace with
/// the wall clock, so with the game's clocks, which count all of it, and its side's clock
/// counts its thinking.
#[test]
#[ignore = "needs the ROMs"]
fn a_live_machine_keeps_time_with_the_games_clocks() {
    use femtochess_core::shakmaty::Position;
    use femtochess_core::shakmaty::uci::UciMove;

    let archive = femtochess_test_support::rom_archive("stratos");
    let rom = femtochess_retro::rom::load_set(&archive, "stratos").expect("the Stratos's ROMs");
    let level = preferences::vintage_levels("stratos")
        .iter()
        .position(|level| level.option == "c1")
        .expect("c1");
    let prefs = Preferences {
        opponent: Opponent::Vintage,
        vintage: "stratos".into(),
        vintage_level: u8::try_from(level + 1).expect("a level"),
        ..Preferences::default()
    };
    let started = Instant::now();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let mut machine = Watched {
        machine: femtochess_retro::stratos::Stratos::new(
            femtochess_retro::stratos::Model::Stratos,
            &rom,
            "c1",
        ),
        started,
        seen: seen.clone(),
    };
    machine.set_option(
        femtochess_retro::follow::REAL_TIME,
        prefs.vintage_speed.option(),
    );
    let (tx, replies) = mpsc::channel();
    let mut worker = EngineWorker::spawn(Box::new(machine), tx, MIN_THINKING).expect("thread");
    let mut session = Session::new(Settings {
        cadence: prefs.game_cadence(),
        ..Settings::default()
    });
    let game = prefs.game_cadence();
    let now = || started.elapsed();
    let board = |board: &Board| codes_from_board(board, Orientation::WhiteBottom);
    session.on_board(&board(&Board::new()), now());
    let mut took = Vec::new();
    for ply in 0..5 {
        std::thread::sleep(Duration::from_secs(8));
        // The player's move: the first legal one in UCI order, shifted by the ply.
        let position = session.game().current().clone();
        let mut moves: Vec<_> = position.legal_moves().into_iter().collect();
        moves.sort_by_key(|m| UciMove::from_standard(*m).to_string());
        let mut after = position.clone();
        after.play_unchecked(moves[(ply * 5) % moves.len()]);
        let effects = session.on_board(&board(after.board()), now());
        let Some(Effect::Search {
            id,
            position,
            history,
            limits,
        }) = effects
            .into_iter()
            .find(|e| matches!(e, Effect::Search { .. }))
        else {
            panic!("no search")
        };
        let asked = now();
        worker.search(id, position, history, engine_limits(limits));
        let reply = replies
            .recv_timeout(Duration::from_secs(120))
            .expect("the machine's move");
        took.push(now().checked_sub(asked).unwrap().as_secs_f64());
        let best = reply.result.expect("no failure").expect("a move").best;
        session.on_engine_move(id, best, now());
        session.on_board(&board(&session.expected_board()), now());
    }
    let at = now();
    let left = |color| session.clock().remaining(color, at).as_secs_f64();
    let femtochess_core::clock::Cadence::Game(control) = game else {
        panic!("a game in five minutes")
    };
    let base = control.base.as_secs_f64();
    let seen = seen.lock().map(|s| s.clone()).unwrap_or_default();
    // The machine's time against the wall clock's at each move of the player, once live.
    let ahead: Vec<f64> = seen
        .iter()
        .filter_map(|&(wall, machine)| machine.map(|m| m - wall))
        .collect();
    let thought: f64 = took.iter().sum();
    eprintln!("the machine's moves took {took:.2?} s, its time ahead of the wall {ahead:.3?}");
    eprintln!(
        "clocks: White used {:.2} s, Black {:.2} s; {:.2} s since the game began",
        base - left(Color::White),
        base - left(Color::Black),
        at.as_secs_f64()
    );
    assert_eq!(ahead.len(), 4, "{seen:?}");
    let spread = ahead.iter().copied().fold(f64::MIN, f64::max)
        - ahead.iter().copied().fold(f64::MAX, f64::min);
    assert!(spread < 0.2, "{ahead:?}");
    assert!(((base - left(Color::Black)) - thought).abs() < 0.1);
}

#[test]
#[ignore = "needs the ROMs"]
fn final_chesscard_menu_levels_play_from_their_roms() {
    check_menu_levels(&["fcc20", "fcc36", "fcc10", "fcc15"]);
}
