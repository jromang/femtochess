//! The vintage machines from their ROMs: every level of the menus, and a live one in real time.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use femtochess_app::engine_limits;
use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::clock::Cadence;
use femtochess_core::preferences::{self, Opponent, Preferences, VintageSpeed};
use femtochess_core::session::{Effect, Phase, Session, Settings};
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Board, Chess, Color, Position};
use femtochess_engines::worker::EngineWorker;
use femtochess_engines::{Engine, Limits, SearchResult};
use femtochess_platform::{ThreadClass, Threads as _};
use femtochess_retro::follow;
use femtochess_retro::machines;
use femtochess_retro::machines::saitek::stratos;
use femtochess_retro::opponent;
use femtochess_retro::rom;
use femtochess_test_support::StdThreads;
use femtochess_ui_model::{Command, View, VintageItem, VintageTab};

use crate::support::{Card, Device, HANG, Setup, SharedStore, locked};

#[test]
fn a_game_started_by_the_board_uses_the_vintage_level_after_boot() {
    let card = Card::new("vintage-level-after-boot");
    let prefs = Preferences {
        opponent: Opponent::Vintage,
        vintage: "microchess".into(),
        vintage_level: 1,
        cadence: Cadence::tournament(2, 20, 1, 2).with_black_minutes(1),
        ..Preferences::default()
    };
    card.prefer(&prefs);
    let device = Setup::on(&card).play();
    assert_eq!(device.session().settings().cadence, prefs.game_cadence());
    assert_eq!(device.ui().preferences().cadence, prefs.cadence);
}

#[test]
#[ignore = "needs the Primo ROM"]
fn manual_panel_shares_a_key_and_restores_the_guided_position() {
    use femtochess_ui_model::PanelAction;
    use femtochess_web::api::{Answer, Command as Asked, PanelInput, Question, WebError};
    let card = Card::new("manual-panel");
    card.manual_machine("nprimo");
    let mut device = Setup::on(&card).play();
    device.new_game_against(Opponent::Vintage);
    device.until(Device::players_turn);
    assert_eq!(device.state().panel, Some(true));
    assert_eq!(device.state_for(true).panel, None);
    device.touch(Command::OpenMore);
    assert!(
        matches!(device.view(),View::Game(v) if v.menu.iter().any(|r|r.command==Command::OpenPanel)),
        "{:?}",
        device.view()
    );
    device.touch(Command::OpenPanel);
    assert!(device.session().suspended());
    device.until_told(|d| matches!(d.view(),View::Panel(v) if v.display.is_some()));
    let read = |d: &mut Device| {
        let Ok(Answer::Panel(Some(state))) = d.ask(Question::Panel) else {
            panic!("missing manual controls")
        };
        state
    };
    let ticket = read(&mut device).ticket;
    let press = Asked::Panel {
        ticket,
        input: PanelInput::Down(0),
    };
    device.touch(Command::Panel(PanelAction::Down(2)));
    assert!(matches!(
        device.order(press.clone()),
        Err(WebError::BoardBusy)
    ));
    assert_eq!(read(&mut device).held, Some(2));
    device.pass(Duration::ZERO);
    device.touch(Command::Panel(PanelAction::Up));
    assert!(matches!(device.order(press), Err(WebError::StaleGame)));
    device.until_told(|d| matches!(d.view(),View::Panel(v) if v.held.is_none()));
    let ticket = read(&mut device).ticket;
    device
        .order(Asked::Panel {
            ticket,
            input: PanelInput::Down(0),
        })
        .expect("paired press");
    device.touch(Command::Panel(PanelAction::Up));
    assert_eq!(read(&mut device).held, Some(0));
    device.pass(Duration::from_secs(5));
    assert_eq!(read(&mut device).held, None);
    device.play("e2e4");
    device.pass(Duration::from_millis(500));
    device.touch(Command::Panel(PanelAction::Close));
    assert!(!device.session().suspended());
    assert_eq!(device.plies(), 0);
    device.show(&Board::new());
    device.until(Device::players_turn);
    assert_eq!(device.plies(), 0);
}

#[test]
#[ignore = "needs the Primo ROM"]
fn manual_panel_waits_for_a_card_import_even_if_progress_is_hidden() {
    use crate::support::{FakeUpdate, Releases, connected, updating};
    use femtochess_web::api::{Command as Asked, WebError};

    let card = Card::new("panel-import");
    card.manual_machine("nprimo");
    let releases = Releases::publish();
    let mut setup = updating(&card, &releases, &FakeUpdate::of("0.1.0"));
    setup.config.updates.automatic = false;
    let mut device = connected(setup, &releases);
    device.show(&Board::new());
    device.until(Device::players_turn);
    assert_eq!(device.state().panel, Some(true));
    let stall = releases.stall(Releases::NOTES_URL);
    device
        .order(Asked::ImportRoms {
            url: Releases::NOTES_URL.into(),
        })
        .expect("an import before the first move");
    stall.until_read();
    device.touch(Command::CloseSettings);
    assert_eq!(device.state().panel, Some(false));
    assert!(matches!(
        device.order(Asked::OpenPanel),
        Err(WebError::NotNow)
    ));
    device.order(Asked::CancelRomImport).expect("cancel import");
    stall.cut();
    let deadline = Instant::now() + HANG;
    while device.state().panel != Some(true) {
        assert!(Instant::now() < deadline, "import still active");
        device.pass(Duration::ZERO);
        std::thread::yield_now();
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
        let mut engine = machines::engine(&bytes).expect(set);
        let levels = preferences::vintage_levels(set);
        assert!(!levels.is_empty());
        for level in levels {
            engine.set_option("Level", level.option);
            let result = engine.go(&position, &history, &Limits::default());
            assert!(
                result.is_some_and(|r| position.is_legal(r.best)),
                "{set} level {}",
                level.option
            );
        }
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn final_chesscard_menu_levels_play_from_their_roms() {
    check_menu_levels(&["fcc20", "fcc36", "fcc10", "fcc15"]);
}

/// A machine whose ROM is on the card, taken from the picker's list, plays the new game.
#[test]
#[ignore = "needs the ROMs"]
fn a_machine_of_the_card_is_picked_and_plays() {
    let card = Card::new("picked");
    let set = femtochess_test_support::rom_archive(rom::archive_set("mm5"));
    card.write("engines/retro/mm5.zip", set);
    let mut setup = Setup::on(&card);
    // As fast as possible.
    setup.config.scripted = true;
    let mut device = setup.play();
    for command in [
        Command::OpenNewGame,
        Command::Opponent(Opponent::Vintage),
        Command::OpenVintagePicker,
        Command::VintageTab(VintageTab::Strength),
    ] {
        device.touch(command);
    }
    let View::Vintage(picker) = device.view() else {
        panic!("the picker: {:?}", device.view())
    };
    let row = picker.items.iter().find_map(|item| match item {
        VintageItem::Row(row) if !row.missing && row.name.contains("MM V") => Some(row),
        _ => None,
    });
    let row = row.unwrap_or_else(|| panic!("the MM V: {:?}", picker.items));
    device.touch(row.command);
    device.touch(Command::Start);
    assert!(device.opponent().contains("MM V"), "{}", device.opponent());
    device.play("e2e4");
    let deadline = Instant::now() + HANG;
    while !device.engine_moved() {
        assert!(Instant::now() < deadline, "no move of the machine");
        device.tick();
        std::thread::yield_now();
    }
    assert_eq!(device.plies(), 1);
}

/// At each request, the wall clock's time and the live machine's (none before it is live).
type Seen = Arc<Mutex<Vec<(f64, Option<f64>)>>>;

/// The Stratos, its machine's time noted at each request with the wall clock's.
struct Watched {
    machine: opponent::Opponent<stratos::Machine>,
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

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        let seen = (
            self.started.elapsed().as_secs_f64(),
            self.machine.live_seconds(),
        );
        locked(&self.seen).push(seen);
        self.machine.go(position, history, limits)
    }
}

/// A vintage game in real time as the application plays it: the Stratos from the card at a
/// five-minute game (its `c1`), live as the preferences have it by default, on an engine
/// worker, against the session's clocks; the player moves after eight seconds each time
/// (longer than the hands take on the machine's board). The machine's time keeps pace with
/// the wall clock, so with the game's clocks, which count all of it, and its side's clock
/// counts its thinking.
///
/// This test alone sleeps on the real clock: a live machine follows it by itself, in its own
/// thread, and its pace against it is what is checked.
#[test]
#[ignore = "needs the ROMs"]
fn a_live_machine_keeps_time_with_the_games_clocks() {
    let archive = femtochess_test_support::rom_archive("stratos");
    let rom = rom::load_set(&archive, "stratos").expect("the Stratos's ROMs");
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
    let stratos = stratos::Machine::new(stratos::Model::Stratos, &rom);
    let mut machine = Watched {
        machine: opponent::Opponent::new("Stratos", stratos),
        started,
        seen: seen.clone(),
    };
    machine.set_option("Level", "c1");
    machine.set_option(follow::REAL_TIME, prefs.vintage_speed.option());
    let (tx, replies) = mpsc::channel();
    let mut worker = EngineWorker::spawn_on(Box::new(machine), tx, |run| {
        StdThreads.spawn(ThreadClass::Engine, run)
    })
    .expect("thread");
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
        took.push(now().saturating_sub(asked).as_secs_f64());
        let best = reply.result.expect("no failure").expect("a move").best();
        session.on_engine_move(id, best, now());
        session.on_board(&board(&session.expected_board()), now());
    }
    let at = now();
    let left = |color| session.clock().remaining(color, at).as_secs_f64();
    let Cadence::Game(control) = game else {
        panic!("a game in five minutes")
    };
    let base = control.base.as_secs_f64();
    let seen = locked(&seen).clone();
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

/// A power cut in the middle of a game against a machine: switched on again, the game goes on, the
/// machine's clock at rest while it goes back over its moves.
#[test]
#[ignore = "needs the ROMs"]
fn a_game_cut_by_a_power_cut_goes_on() {
    let card = Card::new("vintage-cut");
    let set = femtochess_test_support::rom_archive(rom::archive_set("mm5"));
    card.write("engines/retro/mm5.zip", set);
    card.prefer(&Preferences {
        opponent: Opponent::Vintage,
        vintage: "mm5".into(),
        vintage_level: preferences::default_vintage_level("mm5"),
        vintage_speed: VintageSpeed::Fast,
        ..Preferences::default()
    });
    let store = SharedStore::default();
    let start = || Setup::on(&card).store(&store);
    let wait = |device: &mut Device, done: fn(&Device) -> bool| {
        // Long enough for the board to be believed; then the machine's clock waits for the PC.
        for _ in 0..10 {
            device.pass(Duration::from_millis(200));
        }
        device.until_told(done);
    };
    let mut first = start().play();
    for uci in ["e2e4", "d2d4", "g1f3"] {
        first.play(uci);
        wait(&mut first, Device::engine_moved);
        first.play_engines_move();
        wait(&mut first, Device::players_turn);
    }
    assert_eq!(first.plies(), 6);
    let position = first.session().game().current().clone();
    drop(first);

    let mut again = start().start();
    again.touch(Command::ResumeInterrupted);
    again.show(position.board());
    wait(&mut again, Device::players_turn);
    assert_eq!(again.plies(), 6);
    let mut after = position.clone();
    after.play_unchecked(position.legal_moves()[0]);
    again.show(after.board());
    again.until_told(|device| device.session().phase() == Phase::EngineThinking);
    assert!(again.session().taking_up());
    assert_eq!(again.session().clock().running(), None);
    again.until_told(|device| !device.session().taking_up());
    wait(&mut again, Device::engine_moved);
}
