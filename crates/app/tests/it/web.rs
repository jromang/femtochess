//! FemtoChess Web on the live game: what the paired browser and a spectator see, and what they may
//! do.

use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::eboard::{BoardEvent, BoardRequest, Lost};
use femtochess_core::shakmaty::Board;
use femtochess_lichess::TOKEN_KEY;
use femtochess_platform::Secrets;
use femtochess_ui_model::{Command, Language, View, WebAccess, WifiView};
use femtochess_web::Job;
use femtochess_web::api::{
    Anchor, Answer, Command as Asked, Confirmation, Question, Reply, State, WebError,
};
use serde_json::Value;

use crate::support::{Card, Device, Lichess, Setup, Silent, network_of};

#[test]
fn the_browser_reads_back_changes_to_play_audio_and_idle_settings() {
    use femtochess_web::api::{Sound, Talk, Tutor};
    let card = Card::new("web-preferences");
    let mut setup = Setup::without_board(&card);
    setup.capabilities.audio_out = true;
    setup.speaker = Some(Box::new(|| {
        Ok(Box::new(crate::sound::TestSpeaker::default()))
    }));
    let mut device = setup.start();
    let initial = device.settings();
    assert!(initial.audio);
    for command in [
        Asked::TakeSpeech,
        Asked::ReturnSpeech,
        Asked::SetSound { sound: Sound::All },
        Asked::SetTalk { talk: Talk::Both },
        Asked::SetTutor {
            tutor: Tutor::Mistakes,
        },
        Asked::ToggleHumanTime,
        Asked::NextVintageSpeed,
        Asked::NextClockAtRest,
        Asked::NextScreenOff,
    ] {
        assert!(matches!(device.order(command), Ok(Reply::Done)));
    }
    let changed = device.settings();
    assert_eq!(changed.sound, Sound::All);
    assert_eq!(changed.talk, Talk::Both);
    assert_eq!(changed.tutor, Tutor::Mistakes);
    assert_ne!(changed.human_time, initial.human_time);
    assert_ne!(changed.speed, initial.speed);
    assert_ne!(changed.clock_at_rest, initial.clock_at_rest);
    assert_ne!(changed.screen_off, initial.screen_off);
}

#[test]
fn unavailable_devices_cannot_be_controlled_from_a_browser() {
    use femtochess_web::api::PanelInput;
    let card = Card::new("web-no-computer");
    let mut device = Setup::without_board(&card).start();
    for command in [
        Asked::UseComputer { id: None },
        Asked::UseComputer {
            id: Some("pc".into()),
        },
        Asked::ForgetComputer { id: "pc".into() },
    ] {
        assert!(matches!(device.order(command), Err(WebError::NotOffered)));
    }
    assert!(matches!(
        device.order(Asked::OpenPanel),
        Err(WebError::NotNow)
    ));
    assert!(matches!(
        device.order(Asked::Panel {
            ticket: 1,
            input: PanelInput::Close
        }),
        Err(WebError::StaleGame)
    ));
}

#[test]
#[ignore = "needs 200 MiB free on the simulated SD card"]
fn large_card_import_is_streamed_and_an_invalid_download_is_removed() {
    use femtochess_web::api::RomImport;
    use femtochess_web::library::imports::{self, Event};
    use std::sync::atomic::AtomicBool;
    let card = Card::new("web-large-import");
    let files = femtochess_storage::FolderFiles::new(card.to_path_buf());
    const SIZE: u32 = 200 << 20;
    let input = std::io::repeat(0).take(u64::from(SIZE));
    let mut bytes = 0;
    let result = imports::import(input, &files, &AtomicBool::new(false), |event| {
        if let Event::Progress(RomImport::Downloading(n)) = event {
            assert!(n >= bytes && n - bytes <= 65536);
            bytes = n;
        }
    });
    assert_eq!(bytes, SIZE);
    assert!(matches!(result, Err(WebError::InvalidRom)));
    let folder = files.folder("engines/retro").expect("temporary folder");
    assert!(folder.names().expect("archive names").next().is_none());
}

#[test]
fn a_broken_download_reports_failure_and_releases_the_card() {
    use crate::support::{FakeUpdate, Releases, connected, updating};
    use femtochess_web::api::RomImport;
    let card = Card::new("web-import-bad");
    let releases = Releases::publish();
    let mut setup = updating(&card, &releases, &FakeUpdate::of("0.1.0"));
    setup.config.updates.automatic = false;
    let mut device = connected(setup, &releases);
    for url in [Releases::NOTES_URL, Releases::IMAGE_URL] {
        device
            .order(Asked::ImportRoms { url: url.into() })
            .expect("start transfer");
        device.until_told(
            |device| matches!(device.view(), View::Updates(view) if view.actions.len() == 1),
        );
        assert_eq!(
            device.ask(Question::RomImport),
            Ok(Answer::RomImport(RomImport::Failed(WebError::InvalidRom)))
        );
        device.touch(Command::CloseSettings);
        assert_eq!(device.web(Job::MayMoveRoms), Ok(Reply::Done));
    }
}

#[test]
fn starting_analysis_needs_an_engine_and_preserves_the_line() {
    let fen = "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2";
    let analyse = || Asked::Analyse {
        fen: fen.into(),
        moves: "e5d6".into(),
        confirmed: Confirmation { paused: false },
    };
    let card = Card::new("web-analysis");
    let mut missing = Setup::without_board(&card).start();
    assert_eq!(missing.order(analyse()), Err(WebError::NoEngine));
    drop(missing);
    card.add_engines();
    let mut device = Setup::without_board(&card).start();
    assert_eq!(device.order(analyse()), Ok(Reply::Done));
    assert_eq!(device.plies(), 1);
    assert_eq!(
        device.order(Asked::FlashLights),
        Err(WebError::BoardDisconnected)
    );
}

#[test]
fn paired_diagnostics_restore_only_warnings_and_keep_memory_samples_live() {
    use femtochess_app::diagnostics;
    use femtochess_web::api::{Diagnostic, LogEntry, Severity, Subsystem};
    let card = Card::new("diagnostic-history");
    let warning = LogEntry {
        seconds: 13,
        event: Diagnostic::Site {
            subsystem: Subsystem::Storage,
            severity: Severity::Warning,
            line: 42,
        },
    };
    card.write(
        "logs/diagnostics.json",
        serde_json::to_vec(&[warning]).expect("warning history"),
    );
    diagnostics::start();
    let mut device = Setup::without_board(&card).start();
    diagnostics::memory(100, 30, 500);
    // The first tick waits for the card reader, the next collects its reply.
    device.ticks(2);
    let Ok(Answer::Diagnostics(log)) = device.ask(Question::Diagnostics { before: None }) else {
        panic!("expected a diagnostics page");
    };
    assert_eq!(log.warnings, [warning]);
    assert!(log.entries.iter().any(|entry| matches!(
        entry.event,
        Diagnostic::Memory {
            internal: 100,
            dma: 30,
            psram: 500
        }
    )));
    device.pass(std::time::Duration::from_secs(31));
    device.tick();
    let saved: Vec<LogEntry> =
        serde_json::from_str(&card.text("logs/diagnostics.json")).expect("saved warnings");
    assert_eq!(saved, [warning]);
}

#[test]
fn a_card_import_validates_the_address_and_can_be_cancelled_from_the_screen() {
    use crate::support::{FakeUpdate, Releases, connected, updating};
    use femtochess_web::api::RomImport;
    let card = Card::new("web-import");
    let releases = Releases::publish();
    let mut setup = updating(&card, &releases, &FakeUpdate::of("0.1.0"));
    setup.config.updates.automatic = false;
    let mut device = connected(setup, &releases);
    let start = |url: &str| Asked::ImportRoms { url: url.into() };
    for bad in [
        "http://some.test/file",
        "https://user:pass@some.test/",
        "https://127.0.0.1/a",
        "https://some.test:8443/a",
        "https://some.test:99999/a",
        "https://some.test:abc/a",
    ] {
        assert!(matches!(
            device.order(start(bad)),
            Err(WebError::InvalidRomLink)
        ));
    }
    let stall = releases.stall(Releases::NOTES_URL);
    device.order(start(Releases::NOTES_URL)).expect("accepted");
    stall.until_read();
    assert!(matches!(device.view(), View::Updates(_)));
    assert!(matches!(
        device.order(start(Releases::NOTES_URL)),
        Err(WebError::BoardBusy)
    ));
    device.touch(Command::CancelUpdate);
    stall.cut();
    device.until_told(|d| matches!(d.view(),View::Updates(view) if view.actions.len()==1));
    assert_eq!(
        device.ask(Question::RomImport),
        Ok(Answer::RomImport(RomImport::Cancelled))
    );
    device.touch(Command::CloseSettings);
    assert!(!matches!(device.view(), View::Updates(_)));
}

#[test]
#[ignore = "needs the rebel5 ROM archive"]
fn a_direct_import_verifies_the_set_keeps_duplicates_and_rejects_a_broken_copy() {
    use crate::support::{FakeUpdate, Releases, connected, updating};
    use femtochess_retro::rom;
    use femtochess_web::api::RomImport;
    let card = Card::new("web-archive");
    let releases = Releases::publish();
    let mut setup = updating(&card, &releases, &FakeUpdate::of("0.1.0"));
    setup.config.updates.automatic = false;
    let mut device = connected(setup, &releases);
    let file = femtochess_test_support::rom_archive("rebel5");
    let entry = rom::KnownRom {
        file: "nested.zip",
        ..*rom::set_files("rebel5").next().expect("rebel5 has a chip")
    };
    let mut nested = rom::set_zip(&[(&entry, &file)]);
    let mut import = |bytes: &[u8]| {
        drop(releases.serve(Releases::NOTES_URL, bytes));
        device
            .order(Asked::ImportRoms {
                url: Releases::NOTES_URL.into(),
            })
            .expect("accepted");
        device.until_told(|d| matches!(d.view(),View::Updates(view) if view.actions.len()==1));
        device.ask(Question::RomImport).expect("report")
    };
    assert!(
        matches!(import(&nested),Answer::RomImport(RomImport::Finished{installed,..}) if installed.contains(&"rebel5".into()))
    );
    assert!(
        matches!(import(&nested),Answer::RomImport(RomImport::Finished{existing,..}) if existing.contains(&"rebel5".into()))
    );
    nested[64] ^= 1;
    assert!(matches!(
        import(&nested),
        Answer::RomImport(RomImport::Failed(WebError::InvalidRom))
    ));
    let files = femtochess_storage::FolderFiles::new(card.to_path_buf());
    let folder = files.folder("engines/retro").expect("set folder");
    let mut installed = Vec::new();
    folder
        .open("rebel5.zip")
        .expect("original remains")
        .read_to_end(&mut installed)
        .expect("readable archive");
    assert!(rom::load_set(&installed, "rebel5").is_ok());
    assert!(folder.names().expect("archive names").all(|n| {
        !std::path::Path::new(&n.expect("name"))
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("part"))
    }));
}

#[test]
fn vintage_availability_refreshes_after_a_verified_import() {
    use femtochess_web::api::{Availability, Program};
    let card = Card::new("web-vintage-scan");
    card.write("engines/retro/rebel5.zip", b"interrupted");
    let mut device = Setup::on(&card).start();
    fn program(device: &mut Device, set: &str) -> Program {
        let offset = femtochess_core::vintage::PROGRAMS
            .iter()
            .position(|machine| machine.set == set)
            .expect("a catalogue entry");
        let Ok(Answer::Programs(batch)) = device.ask(Question::Programs { offset }) else {
            panic!("a page from the catalogue");
        };
        batch.into_iter().next().expect("the requested machine")
    }
    let builtin = program(&mut device, "microchess");
    assert_eq!(builtin.availability, Availability::BuiltIn);
    assert_eq!(builtin.processor, Some("6502"));
    assert_eq!(program(&mut device, "chessm31").first_level, 3);
    assert_eq!(
        program(&mut device, "mm4").availability,
        Availability::Missing
    );
    let broken = program(&mut device, "rebel5");
    assert_eq!(broken.availability, Availability::Incomplete);
    assert_eq!(broken.processor, Some("65C02"));
    assert!(matches!(
        device.web(Job::RomInstalled(broken.archive.into())),
        Ok(Reply::Done)
    ));
    assert_eq!(
        program(&mut device, "rebel5").availability,
        Availability::Complete
    );
}

#[test]
fn web_diagrams_need_a_legal_confirmed_position_and_the_same_game() {
    let card = Card::new("web-diagram");
    let mut device = Setup::on(&card).start();
    let codes = codes_from_board(&Board::new(), Orientation::WhiteBottom);
    device.send(BoardEvent::Occupancy(codes.map(|p| !p.is_empty())));
    device.send(BoardEvent::Pieces(codes));
    device.tick();
    let state = device.state();
    assert_eq!(state.actual, None);
    let taken = format!("{}{}{}", "1".repeat(16), "0".repeat(32), "1".repeat(16));
    assert_eq!(state.occupied, Some(taken));
    assert_eq!(device.state_for(true).occupied, None);
    let id = device.session().game_id();
    let legal = "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2";
    let play = |fen: &str, moves: &str, paused| Asked::Play {
        fen: fen.into(),
        moves: moves.into(),
        confirmed: Confirmation { paused },
    };
    for bad in [
        "4k3/8/8/8/8/8/8/8 w - - 0 1",
        "4k3/4K3/8/8/8/8/8/8 w - - 0 1",
        "4k3/8/8/8/8/8/4P3/4K3 w K - 0 1",
        "4k3/8/8/8/8/8/4P3/4K3 w - e6 0 1",
        "4k3/8/8/8/8/8/4R3/4K3 w - - 0 1",
    ] {
        let question = Question::IsLegal { fen: bad.into() };
        assert_eq!(device.ask(question), Ok(Answer::IsLegal(false)), "{bad}");
        assert_eq!(
            device.order(play(bad, "", false)),
            Err(WebError::InvalidPosition),
            "{bad}"
        );
    }
    for (fen, moves, code) in [
        (legal, "e5d6 e1e2", WebError::InvalidMoves),
        (legal, "e5", WebError::InvalidMoves),
        ("7k/6Q1/6K1/8/8/8/8/8 b - - 0 1", "", WebError::GameOver),
    ] {
        assert_eq!(device.order(play(fen, moves, false)), Err(code), "{moves}");
    }
    assert_eq!(device.session().game_id(), id);
    let follows = |device: &Device| {
        device
            .requests
            .try_iter()
            .filter_map(|request| match request {
                BoardRequest::Follow(position) => Some(*position),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(follows(&device).is_empty());
    let question = Question::IsLegal { fen: legal.into() };
    assert_eq!(device.ask(question), Ok(Answer::IsLegal(true)));
    device.touch(Command::OpenSetup);
    assert_eq!(
        device.order(play(legal, "", false)),
        Err(WebError::StaleGame),
        "changed pause state"
    );
    let seen = device.anchor();
    assert_eq!(device.order(play(legal, "", true)), Ok(Reply::Done));
    assert!(!device.session().suspended());
    assert_eq!(
        device.order_for(&seen, play(legal, "", false)),
        Err(WebError::StaleGame),
        "stale game"
    );
    assert_eq!(device.state().fen, legal);
    let current = device.session().game().current().clone();
    assert_eq!(follows(&device), [current]);
    device.send(BoardEvent::Disconnected(Lost::Unplugged));
    device.tick();
    let lost = device.state();
    assert_eq!((lost.occupied, lost.actual), (None, None));
    assert_eq!(lost.connected, Some(false));
    assert_eq!(device.order(Asked::Pause), Err(WebError::BoardDisconnected));
}

#[test]
fn web_practice_never_plays_a_trial_move_or_stops_a_live_game() {
    let card = Card::new("web-practice");
    card.add_engines();
    let mut device = Setup::on(&card).together(true).play();
    let practice = |paused| Asked::Practice {
        confirmed: Confirmation { paused },
    };
    let original = device.game_pgn();
    let state = device.state();
    assert_eq!(state.practice_ready, Some(true));
    assert_eq!(device.order(practice(true)), Err(WebError::StaleGame));
    assert_eq!(device.order(practice(false)), Ok(Reply::Done));
    assert!(device.session().suspended());
    assert_eq!(device.order(practice(false)), Err(WebError::StaleGame));
    assert_eq!(device.order(Asked::Undo), Err(WebError::GamePaused));
    device.play("d2d4");
    device.tick();
    let reading = device.state();
    assert_ne!(reading.actual, state.actual);
    assert_eq!(reading.fen, state.fen);
    assert_eq!(reading.practice_ready, Some(true));
    assert_eq!(original, device.game_pgn());
    device.touch(Command::CloseSetup);
    assert_eq!(original, device.game_pgn());
    device.show(&Board::new());
    device.tick();
    device.play("e2e4");
    device.tick();
    assert_eq!(device.state().practice_ready, Some(false));
    assert_eq!(device.order(practice(false)), Err(WebError::GameInProgress));
    assert!(!device.session().suspended());
}

#[test]
fn only_the_owner_sees_calibration_and_the_sensors_recover_after_a_disconnect() {
    use femtochess_eboard_proto::certabo;
    use femtochess_web::api::Calibration;
    let card = Card::new("web-calibrate");
    let mut device = Setup::on(&card).start();
    device.send(BoardEvent::Connected {
        trademark: certabo::LEARNING.into(),
    });
    device.tick();
    assert_eq!(device.state().calibration, Some(Calibration::Certabo));
    assert_eq!(device.state_for(true).calibration, None);
    device.send(BoardEvent::Disconnected(Lost::Unplugged));
    device.tick();
    assert_eq!(device.state().calibration, None);
    assert_eq!(device.state().connected, Some(false));
    device.send(BoardEvent::Connected {
        trademark: certabo::NAME.into(),
    });
    device.show(&Board::new());
    device.tick();
    let live = device.state();
    assert_eq!(live.connected, Some(true));
    assert_eq!(live.actual, Some(Board::new().to_string()));
    assert_eq!(live.calibration, None);
}

#[test]
fn web_reads_piece_sensors_in_the_sessions_orientation() {
    let card = Card::new("web-flipped");
    let mut device = Setup::on(&card).start();
    device.show_from(&Board::new(), Orientation::BlackBottom);
    device.tick();
    assert_eq!(device.session().orientation(), Orientation::BlackBottom);
    device.touch(Command::OpenSetup);
    let placement = "4k3/8/8/8/4P3/8/8/4K3";
    let diagram: Board = placement.parse().expect("a diagram");
    device.show_from(&diagram, Orientation::BlackBottom);
    device.tick();
    let live = device.state();
    assert_eq!(live.actual.as_deref(), Some(placement));
    assert_eq!(live.occupied, None);
}

/// What a program that follows a game with a spectator's link relies on.
#[test]
fn web_spectators_read_these_fields_and_no_other() {
    let card = Card::new("web-spectator");
    let mut device = Setup::on(&card).play();
    let state = serde_json::to_value(device.state_for(true)).expect("JSON");
    let fields = state.as_object().expect("an object");
    let mut names: Vec<_> = fields.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "clock", "fen", "guest", "human", "id", "last", "online", "opening", "opponent",
            "paused", "phase", "ply", "result", "running", "theme", "timed"
        ]
    );
    assert_eq!(state["guest"], true);
    assert_eq!(state["phase"], "turn");
    assert_eq!(state["human"], 0);
    assert_eq!(state["running"], serde_json::Value::Null);
    assert_eq!(state["result"], "*");
}

#[test]
fn web_book_choices_persist_and_a_stale_page_cannot_change_another_book() {
    use femtochess_core::books::{BookPlay, Selection};
    use femtochess_web::api::BookOptions;
    let card = Card::new("web-book-play");
    card.write("books/engine/books.ini", "[a.bin]\n[b.bin]\n");
    let mut device = Setup::without_board(&card).start();
    let play = BookOptions::from(BookPlay {
        selection: Selection::Highest,
        minimum: 20.try_into().expect("a percentage"),
        moves: std::num::NonZeroU8::new(6),
    });
    let select = |name: &str| Asked::SetBook { book: name.into() };
    let configure = |play| Asked::SetBookPlay {
        book: "a.bin".into(),
        play,
    };
    assert_eq!(device.order(select("a.bin")), Ok(Reply::Done));
    assert_eq!(device.order(configure(play)), Ok(Reply::Done));
    assert_eq!(device.order(select("b.bin")), Ok(Reply::Done));
    assert_eq!(
        device.order(configure(BookOptions::default())),
        Err(WebError::NotOffered)
    );
    assert_eq!(device.settings().book_plays.get("a.bin"), Some(&play));
    assert!(!device.settings().book_plays.contains_key("b.bin"));
    let (mut prefs, problems) =
        femtochess_core::preferences::Preferences::from_toml(&card.text("config/settings.toml"));
    assert!(problems.is_empty(), "{problems:?}");
    prefs.book = Some("a.bin".into());
    assert_eq!(prefs.play_from_book(), BookPlay::from(play));
}

#[test]
fn web_settings_are_chosen_by_name() {
    let card = Card::new("web-names");
    card.write(
        "books/engine/books.ini",
        "[a.bin]\nlarge = First\n[b.bin]\nlarge = Second\n",
    );
    let mut device = Setup::without_board(&card).start();
    let set = |book: &str| Asked::SetBook { book: book.into() };
    let books = device.settings().books;
    let names: Vec<_> = books.iter().map(|b| (&*b.id, &*b.name)).collect();
    assert_eq!(names, [("a.bin", "First"), ("b.bin", "Second")]);
    let screen = device.view();
    assert_eq!(device.order(set("b.bin")), Ok(Reply::Done));
    assert_eq!(device.settings().book.as_deref(), Some("b.bin"));
    assert_eq!(device.view(), screen, "the device's screen stays");
    assert!(card.text("config/settings.toml").contains("b.bin"), "kept");

    let zone = |zone: &str| Asked::SetTimeZone { zone: zone.into() };
    assert_eq!(device.order(zone("Europe/Paris")), Ok(Reply::Done));
    assert_eq!(device.settings().zone, "Europe/Paris");
    let program = |program: &str| Asked::ToggleFavourite {
        program: program.into(),
    };
    assert_eq!(device.order(program("mm4")), Ok(Reply::Done));
    assert_eq!(device.settings().favourites, ["mm4"]);
    let voice = Asked::SetVoice {
        voice: Some("none.voice".into()),
    };
    let language = Asked::SetLanguage {
        language: "xx".into(),
    };
    for unknown in [set("c.bin"), zone("Moon"), program("mm99"), voice, language] {
        let refused = device.order(unknown.clone());
        assert_eq!(refused, Err(WebError::NotOffered), "{unknown:?}");
    }
    assert_eq!(device.order(Asked::OpenWifi), Err(WebError::NotAvailable));
}

#[test]
fn wifi_names_exclude_passwords_and_forgetting_requires_a_touch() {
    use crate::support::{HANG, Radio};
    use femtochess_app::NewsFrom;
    let card = Card::new("web-networks");
    let mut setup = Setup::without_board(&card);
    setup.capabilities.wifi = true;
    let (radio, join, secrets) = Radio::new();
    setup.secrets = secrets;
    setup.network = Some(network_of(radio, Silent));
    let mut device = setup.start();
    join.send(()).expect("the radio waits");
    device.until_connected();
    let settings = device.settings();
    let encoded = serde_json::to_string(&settings).expect("serialisable settings");
    assert!(!encoded.contains("password"));
    let names = settings.networks.expect("Wi-Fi is available");
    assert_eq!(names, ["Home"]);
    assert_eq!(
        device.order(Asked::ForgetNetwork {
            ssid: "unknown".into()
        }),
        Err(WebError::NotOffered)
    );
    assert_eq!(
        device.order(Asked::ForgetNetwork {
            ssid: names[0].clone()
        }),
        Ok(Reply::Done)
    );
    let View::Wifi(page) = device.view() else {
        panic!("expected confirmation")
    };
    assert_eq!(device.settings().networks, Some(names));
    device.touch(page.actions[1].command);
    assert!(device.wait_for(NewsFrom::Wifi, HANG));
    assert_eq!(device.settings().networks, Some(vec![]));
}

#[test]
fn disconnecting_needs_recent_local_consent_for_the_same_account() {
    use femtochess_ui_model::Account;
    let card = Card::new("web-account");
    let mut setup = Setup::without_board(&card);
    setup.capabilities.wifi = true;
    setup
        .secrets
        .set(TOKEN_KEY, "never-return-this")
        .expect("kept");
    setup.network = Some(network_of(Silent, Lichess::default()));
    let mut device = setup.start();
    device.until_lichess(|d| matches!(d.ui().lichess(), Account::SignedIn { .. }));
    let settings = device.settings();
    let encoded = serde_json::to_string(&settings).expect("serialisable settings");
    assert!(!encoded.contains("never-return-this"));
    let account = settings.account.expect("signed in");
    let request = Asked::SignOut { account };
    assert_eq!(
        device.order(Asked::SignOut {
            account: "other".into()
        }),
        Err(WebError::NotOffered)
    );
    let accept = |d: &Device| {
        let View::Wifi(page) = d.view() else {
            panic!("expected confirmation")
        };
        page.actions[1].command
    };
    assert_eq!(device.order(request.clone()), Ok(Reply::Done));
    let stale = accept(&device);
    assert_eq!(device.order(request.clone()), Err(WebError::BoardBusy));
    device.touch(Command::CloseSettings);
    assert!(matches!(device.ui().lichess(), Account::SignedIn { .. }));
    assert_eq!(device.order(request.clone()), Ok(Reply::Done));
    device.pass(std::time::Duration::from_secs(61));
    device.touch(stale);
    assert!(matches!(device.ui().lichess(), Account::SignedIn { .. }));
    assert_eq!(device.order(request), Ok(Reply::Done));
    device.touch(accept(&device));
    device.until_lichess(|d| matches!(d.ui().lichess(), Account::SignedOut));
}

#[test]
fn a_shared_lesson_expires_and_never_plays_a_move() {
    let card = Card::new("web-lesson");
    let mut device = Setup::without_board(&card).start();
    let original = device.anchor();
    let lesson = femtochess_web::api::Lesson {
        fen: original.fen.clone(),
        marks: vec!["e4".into(), "e2e4".into()],
    };
    let share = Asked::ShareDiagram(lesson.clone());
    assert_eq!(device.order(share.clone()), Ok(Reply::Done));
    assert_eq!(device.state_for(true).lesson.as_ref(), Some(&lesson));
    assert!(matches!(
        device.web(Job::LocalState),
        Ok(Reply::State(state)) if state.lesson.is_none()
    ));
    for bad in ["e2e2", "i7", "f9", "a1b", "é4", "e2e4!"] {
        let mut invalid = lesson.clone();
        invalid.marks.push(bad.into());
        assert_eq!(
            device.order(Asked::ShareDiagram(invalid)),
            Err(WebError::InvalidMark)
        );
    }
    let mut invalid = lesson.clone();
    invalid.fen.clear();
    assert_eq!(
        device.order(Asked::ShareDiagram(invalid)),
        Err(WebError::InvalidPosition)
    );
    assert_eq!(device.state_for(true).lesson, Some(lesson));
    assert_eq!(device.order(Asked::StopDiagram), Ok(Reply::Done));
    assert!(device.state_for(true).lesson.is_none());
    assert_eq!(device.order(share), Ok(Reply::Done));
    device.pass(std::time::Duration::from_secs(121));
    assert!(device.state_for(true).lesson.is_none());
    assert_eq!(device.anchor(), original);
}

#[test]
fn web_observers_stale_commands_and_online_games_are_read_only() {
    let card = Card::new("web-safety");
    let mut setup = Setup::without_board(&card);
    setup.capabilities.wifi = true;
    setup.secrets.set(TOKEN_KEY, "token").expect("kept");
    let lichess = Lichess::default();
    setup.network = Some(network_of(Silent, lichess.clone()));
    let mut device = setup.start();
    assert_eq!(
        device.web(Job::LocalState),
        Ok(Reply::State(Box::new(device.state_for(true))))
    );
    let french = Asked::SetLanguage {
        language: "fr".into(),
    };
    let seen = device.anchor();
    let stale = Anchor {
        ply: 30,
        ..seen.clone()
    };
    assert_eq!(
        device.order_for(&stale, french.clone()),
        Err(WebError::StaleGame)
    );
    assert_eq!(device.ui().language(), Language::En);
    assert_eq!(device.order_for(&seen, french.clone()), Ok(Reply::Done));
    assert_eq!(device.ui().language(), Language::Fr);

    let share = Asked::ShareDiagram(femtochess_web::api::Lesson {
        fen: device.anchor().fen,
        marks: vec!["b4".into()],
    });
    assert_eq!(device.order(share.clone()), Ok(Reply::Done));
    device.play_online();
    assert!(device.state_for(true).lesson.is_none());
    assert_eq!(device.order(share), Err(WebError::OnlineGame));
    let online = device.state();
    assert!(online.online);
    assert_eq!(online.lines, None);
    assert_eq!(device.ask(Question::Progress), Err(WebError::OnlineGame));
    assert_eq!(device.web(Job::Pgn), Err(WebError::OnlineGame));
    assert_eq!(device.web(Job::LocalState), Err(WebError::OnlineGame));
    assert_eq!(
        device.web(Job::LocalFiles {
            player: "1.0".into()
        }),
        Err(WebError::OnlineGame)
    );
    let State { fen, paused, .. } = online;
    let confirmed = Confirmation { paused };
    for command in [
        french,
        Asked::Explore {
            trial: None,
            fen: fen.clone(),
            moves: String::new(),
            computers: Vec::new(),
            compare: None,
            confirmed,
        },
        Asked::Review { trial: None, fen },
        Asked::Practice { confirmed },
    ] {
        let refused = device.order(command.clone());
        assert_eq!(refused, Err(WebError::OnlineGame), "{command:?}");
    }
}

/// The pairing screen.
fn page(device: &Device) -> WifiView {
    let View::Wifi(view) = device.view() else {
        panic!("expected pairing screen")
    };
    view
}

#[test]
fn direct_access_needs_local_confirmation_and_persists_separately_from_web_activation() {
    let card = Card::new("web-access");
    let store = crate::support::SharedStore::default();
    let start = || {
        let mut setup = Setup::without_board(&card).store(&store);
        setup.capabilities.wifi = true;
        setup.config.web_port = Some(0);
        let mut device = setup.start();
        device.touch(Command::OpenSettings);
        device.touch(Command::OpenWeb);
        device
    };
    let direct = Command::SetWebAccess(WebAccess::Direct);
    let protect = Command::SetWebAccess(WebAccess::Pin);
    let mut device = start();
    assert_eq!(page(&device).actions[1].command, Command::AskDirectAccess);
    device.touch(Command::ToggleWeb);
    device.touch(Command::AskDirectAccess);
    let warning = page(&device);
    assert!(warning.problem);
    assert_eq!(warning.actions[0].command, direct);
    assert_eq!(warning.actions[1].command, Command::CloseSettings);
    device.touch(Command::CloseSettings);
    // A delayed confirmation is harmless after cancellation.
    device.touch(direct);
    assert!(device.web_server().and_then(|s| s.pairing_code()).is_some());
    device.touch(Command::AskDirectAccess);
    device.touch(direct);
    assert!(device.web_server().is_none());
    assert_eq!(page(&device).actions[1].command, protect);
    drop(device);

    let mut device = start();
    assert!(device.web_server().is_none());
    device.touch(Command::ToggleWeb);
    device.tick();
    let server = device.web_server().expect("Web enabled");
    assert!(server.direct() && server.pairing_code().is_none());
    let active = page(&device);
    assert_eq!(active.text, server.address);
    assert!(active.detail.is_empty() && active.qr.is_some());
    assert_eq!(active.qr, femtochess_ui_model::Qr::new(&server.address));
    device.touch(protect);
    assert!(device.web_server().is_none());
    drop(device);

    let mut device = start();
    device.touch(Command::ToggleWeb);
    let server = device.web_server().expect("Web re-enabled");
    assert!(!server.direct() && server.pairing_code().is_some());
}

/// A browser pairs with the code: the token it is given.
fn pair(address: SocketAddr, code: &str) -> Value {
    let mut stream = TcpStream::connect(address).expect("the page's server");
    write!(
        stream,
        "POST /api/v1/pair HTTP/1.1\r\nHost: {address}\r\nX-Femto: pair\r\n\
         Content-Length: {}\r\n\r\n{code}",
        code.len()
    )
    .expect("sent");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("answered");
    let (head, body) = answer.split_once("\r\n\r\n").expect("a head and a body");
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    serde_json::from_str(body).expect("JSON")
}

#[test]
fn web_settings_open_pair_and_revoke() {
    let card = Card::new("web-settings");
    // Something else listens on the page's port.
    let taken = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = taken.local_addr().expect("its address").port();
    let on_port = |port| {
        let mut setup = Setup::without_board(&card);
        setup.capabilities.wifi = true;
        setup.config.web_port = Some(port);
        let mut device = setup.start();
        device.touch(Command::OpenSettings);
        device.touch(Command::OpenWeb);
        device
    };
    let mut device = on_port(port);
    assert!(page(&device).palettes[0].selected);
    device.touch(Command::PickWebTheme(1));
    assert!(page(&device).palettes[1].selected);
    assert!(device.web_server().is_none());
    assert_eq!(page(&device).actions[0].command, Command::ToggleWeb);
    assert!(page(&device).qr.is_none());
    device.touch(Command::ToggleWeb);
    let failure = page(&device);
    assert!(failure.problem && failure.qr.is_none());
    assert!(
        failure.text.starts_with(&format!("TCP {port} ")),
        "{}",
        failure.text
    );
    assert_eq!(failure.detail, "127.0.0.1");
    assert_eq!(failure.actions[0].command, Command::ToggleWeb);
    assert!(device.web_server().is_none());

    let mut device = on_port(0);
    assert!(page(&device).palettes[1].selected);
    device.touch(Command::ToggleWeb);
    let server = device.web_server().expect("started");
    let url = server.address.clone();
    let code = server.pairing_code().expect("a code").to_string();
    let open = page(&device);
    assert!(open.qr.is_some() && !open.problem);
    assert_eq!(open.text, url);
    assert!(open.detail.ends_with(&code));
    device.touch(Command::PickWebTheme(2));
    assert_eq!(page(&device).qr, open.qr);
    assert_eq!(device.state().theme, "walnut");
    assert_eq!(device.state_for(true).theme, "walnut");
    let address = url
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .parse()
        .expect("an address");
    assert!(pair(address, &code)["token"].is_string());
    device.tick();
    let paired = page(&device);
    assert!(paired.qr.is_none());
    assert!(paired.detail.is_empty());
    assert_eq!(paired.text, url);
    device.touch(Command::PickWebTheme(0));
    assert_eq!(device.state().theme, "green");
    assert!(
        device
            .web_server()
            .is_some_and(femtochess_web::Server::paired)
    );
    device.touch(Command::ToggleWeb);
    assert!(device.web_server().is_none());
    assert_ne!(page(&device).text, url);
}
