//! Kaplan and Barnes's Leonardo, Galileo, Renaissance and Turbo S-24K with the user's ROMs:
//! `$FEMTOCHESS_ROMS`, else the simulator's card (`~/.local/share/femtochess/sd/engines/retro`).
//! Without them the tests say so and pass.

use femtochess_retro::follow::Hands;
use femtochess_retro::leonardo::{Halt, Key, Leonardo, Machine, Model, Module};
use femtochess_retro::rom;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, File, Move, Position, Rank, Square};

fn set_of(model: Model) -> Option<Vec<u8>> {
    load_set(model.set())
}

fn load_set(set: &str) -> Option<Vec<u8>> {
    let dir = std::env::var_os("FEMTOCHESS_ROMS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
            })
        })?;
    rom::load_set(
        &std::fs::read(dir.join(format!("{}.zip", rom::archive_set(set)))).ok()?,
        set,
    )
}

const NEVER: fn() -> bool = || false;

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first (the
/// Renaissance's analysis level, `b7`, left out).
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::Renaissance | Model::RenaissanceC => &[
            "a3", "a4", "a5", "a6", "a7", "c1", "c2", "c3", "c5", "c6", "c7",
        ],
        Model::RenaissanceB => &["a3", "a4", "a5", "a6", "a7", "c1", "c3", "c5", "b2"],
        _ => &["a3", "b6", "a5", "a6", "a8", "c1", "c2", "c3", "c5", "b2"],
    }
}

fn uci(m: Move) -> String {
    UciMove::from_standard(m).to_string()
}

/// The player's move: the first legal one in UCI order, shifted by the ply.
fn player_move(position: &Chess, ply: usize) -> Move {
    let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
    moves.sort_by_key(|m| uci(*m));
    moves[(ply * 5) % moves.len()]
}

/// A game: the machine plays `machine_white`'s side, the player the other; the moves in UCI.
fn game(machine: &mut Leonardo, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    for ply in 0..plies {
        if position.is_game_over() {
            break;
        }
        let m = if (position.turn() == Color::White) == machine_white {
            let m = machine
                .find(&position, &history, &NEVER)
                .unwrap_or_else(|| panic!("the machine's move after {}", moves.join(" ")));
            assert!(position.is_legal(m), "{}", uci(m));
            m
        } else {
            player_move(&position, ply)
        };
        moves.push(uci(m));
        position.play_unchecked(m);
        history.push(position.clone());
    }
    (history, moves)
}

/// Each machine plays both sides, at its quickest level (5 s a move).
#[test]
fn the_machines_play_both_sides() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let first = levels(model)[0];
        let (_, moves) = game(&mut Leonardo::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Leonardo::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: Level then shows it.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut fresh = Machine::new(model, &set);
        fresh.run(8.0, &NEVER).expect("runs");
        fresh.press(Key::NewGame, 1.0, &NEVER).expect("runs");
        fresh.run(1.5, &NEVER).expect("runs");
        for level in levels(model) {
            let mut m = fresh.clone();
            m.set_level(level, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            m.press(Key::Level, 1.0, &NEVER).expect("runs");
            m.leds();
            m.run(0.5, &NEVER).expect("runs");
            assert_eq!(m.shown_level().as_deref(), Some(*level), "{model:?}");
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Leonardo, Model::Renaissance, Model::TurboS24k] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Leonardo::new(model, &set, levels(model)[0]);
        let (history, _) = game(&mut machine, false, 10);
        let mut back: Vec<Chess> = history[..history.len() - 4].to_vec();
        let mut position = back.last().expect("a position").clone();
        let other = position
            .legal_moves()
            .into_iter()
            .next_back()
            .expect("a move");
        position.play_unchecked(other);
        back.push(position.clone());
        let m = machine
            .find(&position, &back, &NEVER)
            .expect("a move after the takeback");
        assert!(position.is_legal(m));
    }
}

/// The machine's own promotion, its piece read on the machine (the Turbo S-24K's piece LED, the
/// Renaissance's LCD; the Leonardo showed none, a queen then): the pawn takes on h8 or a8 and
/// becomes a queen; the game goes on.
#[test]
fn the_machines_promotion_is_read() {
    let lines: [(Model, &str); 3] = [
        (
            Model::Leonardo,
            "d2d4 e7e5 d4e5 f7f6 g1f3 g8h6 e5f6 b8c6 f6g7 a7a6 g7h8q",
        ),
        (
            Model::Renaissance,
            "d2d4 e7e5 d4e5 f7f6 g1f3 g8h6 e5f6 b8c6 f6g7 a7a6 g7h8q",
        ),
        (
            Model::TurboS24k,
            "e2e4 d7d5 e4d5 c7c6 d5c6 g7g6 c6b7 h7h6 b7a8q",
        ),
    ];
    for (model, line) in lines {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Leonardo::new(model, &set, levels(model)[0]);
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        for (ply, expected) in line.split_whitespace().enumerate() {
            let m = if ply % 2 == 0 {
                let m = machine
                    .find(&position, &history, &NEVER)
                    .unwrap_or_else(|| panic!("{model:?}: the machine's move at ply {ply}"));
                assert_eq!(uci(m), expected, "{model:?}: ply {ply}");
                m
            } else {
                UciMove::from_ascii(expected.as_bytes())
                    .expect("UCI")
                    .to_move(&position)
                    .expect("legal")
            };
            position.play_unchecked(m);
            history.push(position.clone());
        }
        let reply = player_move(&position, 0);
        position.play_unchecked(reply);
        history.push(position.clone());
        let next = machine
            .find(&position, &history, &NEVER)
            .expect("a move after the promotion");
        assert!(position.is_legal(next), "{model:?}");
    }
}

/// Sends `command` over the OSA link and lets the machine answer until it says it is ready
/// (0x17), at most a minute.
fn talk(m: &mut Machine, command: &str) -> String {
    m.osa_send(command.as_bytes());
    let mut got = Vec::new();
    for _ in 0..240 {
        m.run(0.25, &NEVER).expect("runs");
        got.extend(m.osa_received());
        if got.last() == Some(&0x17) {
            break;
        }
    }
    String::from_utf8_lossy(&got).into_owned()
}

/// The square a Leonardo's LEDs show: its file's LED and its rank's.
fn shown_square(m: &mut Machine) -> Option<Square> {
    m.leds();
    m.run(1.0, &NEVER).expect("runs");
    let leds = m.leds();
    let file = (0..8).find(|&f| leds.duty(f, 0) > 0.03)?;
    let rank = (0..8).find(|&r| leds.duty(r, 2) > 0.03)?;
    Some(Square::from_coords(
        File::new(file as u32),
        Rank::new(rank as u32),
    ))
}

/// The OSA link: `o` opens it and the machine greets; `?` lists the keywords; a move made on
/// the board comes as a line, and the machine's answer once it is made on the board.
#[test]
fn the_osa_link_greets_and_tells_the_moves() {
    let cases = [
        (Model::Leonardo, "- Saitek OSA (1200 baud), Version 1.4 -"),
        (Model::Galileo, "- Saitek OSA (1200 baud), Version 1.4 -"),
        (
            Model::Renaissance,
            "- Saitek OSA (1200 baud), Version 1.5 -",
        ),
        (
            Model::LeonardoV10,
            "- Leonardo Chess System - Version 1.0 -",
        ),
    ];
    for (model, greeting) in cases {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut m = Machine::new(model, &set);
        m.run(8.0, &NEVER).expect("runs");
        m.press(Key::NewGame, 1.0, &NEVER).expect("runs");
        m.run(1.5, &NEVER).expect("runs");
        assert_eq!(
            m.osa_baud(),
            Some(1201),
            "{model:?}: 1200 baud, near enough"
        );
        m.osa_received();
        let answer = talk(&mut m, "o\r");
        assert!(
            answer.ends_with(&format!("{greeting}\r\n>\u{17}")),
            "{model:?}: {answer:?}"
        );
        if model != Model::LeonardoV10 {
            let keywords = talk(&mut m, "?\r");
            for keyword in ["Open", "Close", "Position", "Setlevel", "Move", "Takeback"] {
                assert!(keywords.contains(keyword), "{model:?}: {keywords:?}");
            }
            // The Renaissance takes the level without a word; asked, both tell it.
            talk(&mut m, "setlevel a3\r");
            let level = talk(&mut m, "setlevel\r");
            assert_eq!(level, "\r\nSetlevel = a3\r\n>\u{17}", "{model:?}");
        }
        // The player's move.
        m.set_square(Square::E2, false, 1.0, &NEVER).expect("runs");
        m.set_square(Square::E4, true, 1.0, &NEVER).expect("runs");
        m.run(1.0, &NEVER).expect("runs");
        let line = String::from_utf8_lossy(&m.osa_received()).into_owned();
        if model == Model::LeonardoV10 {
            // The first version tells it once it has answered.
            continue;
        }
        assert!(line.starts_with("  1. e2-e4"), "{model:?}: {line:?}");
        if model != Model::Leonardo {
            continue;
        }
        // The machine's answer, made on the board as its LEDs show it.
        m.run(10.0, &NEVER).expect("runs");
        let from = shown_square(&mut m).expect("the piece the machine moves");
        m.set_square(from, false, 1.0, &NEVER).expect("runs");
        let to = shown_square(&mut m).expect("where it goes");
        m.set_square(to, true, 1.0, &NEVER).expect("runs");
        m.run(1.0, &NEVER).expect("runs");
        let line = String::from_utf8_lossy(&m.osa_received()).into_owned();
        assert!(line.contains(&format!(" {from}-{to} ")), "{line:?}");
    }
}

/// The level is a time: at `a3` (5 s a move) the machine shows its answer to 1. h4 after about
/// 5 s of its time.
#[test]
fn the_quickest_level_takes_its_seconds() {
    for model in [Model::Leonardo, Model::TurboS24k] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut m = Machine::new(model, &set);
        m.run(8.0, &NEVER).expect("runs");
        m.press(Key::NewGame, 1.0, &NEVER).expect("runs");
        m.run(1.5, &NEVER).expect("runs");
        m.set_level("a3", &NEVER).expect("runs");
        m.run(1.0, &NEVER).expect("runs");
        if model.magnets() {
            m.set_square(Square::H2, false, 1.0, &NEVER).expect("runs");
            m.set_square(Square::H4, true, 0.0, &NEVER).expect("runs");
        } else {
            m.press_square(Square::H2, 1.0, &NEVER).expect("runs");
            m.press_square(Square::H4, 0.0, &NEVER).expect("runs");
        }
        let start = m.seconds();
        m.leds();
        let mut took = None;
        for _ in 0..200 {
            m.run(0.1, &NEVER).expect("runs");
            let leds = m.leds();
            let file = (0..8).any(|f| leds.duty(f, 0) > 0.03);
            let black = (4..8).any(|r| leds.duty(r, 2) > 0.03);
            if file && black {
                took = Some(m.seconds() - start);
                break;
            }
        }
        let took = took.expect("an answer");
        eprintln!("{model:?}: answered after {took:.1} s");
        assert!((2.0..9.0).contains(&took), "{model:?}: {took:.1} s");
    }
}

/// Set Up, Function, King switches the link to 9600 baud (9375 as timer 2 makes it).
#[test]
fn the_osa_link_runs_at_9600_baud() {
    let Some(set) = set_of(Model::Leonardo) else {
        eprintln!("no ROM for the Leonardo: skipped");
        return;
    };
    let mut m = Machine::new(Model::Leonardo, &set);
    m.run(8.0, &NEVER).expect("runs");
    for key in [Key::SetUp, Key::Function, Key::King] {
        m.press(key, 1.0, &NEVER).expect("runs");
    }
    m.run(1.0, &NEVER).expect("runs");
    assert_eq!(m.osa_baud(), Some(9375));
    m.osa_received();
    let answer = talk(&mut m, "o\r");
    assert!(
        answer.ends_with("- Saitek OSA (9600 baud), Version 1.4 -\r\n>\u{17}"),
        "{answer:?}"
    );
    assert_eq!(m.osa_errors(), 0);
}

/// The machine's speed: machine seconds per host second, thinking at 5 s a move.
#[test]
fn speed() {
    for model in [Model::Leonardo, Model::Renaissance, Model::TurboS24k] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Machine::new(model, &set);
        let start = std::time::Instant::now();
        machine.run(8.0, &NEVER).expect("runs");
        machine.press(Key::NewGame, 1.0, &NEVER).expect("runs");
        machine.run(1.0, &NEVER).expect("runs");
        machine.set_level("a3", &NEVER).expect("runs");
        machine.press(Key::Play, 1.0, &NEVER).expect("runs");
        machine.run(60.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        let e_clock = model.crystal() as f64 / 4.0;
        eprintln!(
            "{model:?}: {:.0} machine seconds in {host:.2} s: {:.1}× real time, {:.0} M E cycles/s",
            machine.seconds(),
            machine.seconds() / host,
            machine.seconds() * e_clock / host / 1e6
        );
    }
}

#[test]
fn osa_rejects_missing_chips_and_incompatible_hosts() {
    let chip = vec![0; 0x8000];
    for host in [Model::TurboS24k, Model::LeonardoV10] {
        assert!(Machine::with_module(host, &chip, Module::BruteForce, &chip).is_none());
    }
    assert!(Machine::with_module(Model::Galileo, &[], Module::MaestroA, &chip).is_none());
    assert!(Machine::with_module(Model::Galileo, &chip, Module::Maestro, &chip).is_none());
}

#[test]
fn osa_modules_exchange_data_with_all_three_hosts_and_replay_a_snapshot() {
    let galileo = set_of(Model::Galileo);
    let leonardo = set_of(Model::Leonardo);
    let renaissance = set_of(Model::Renaissance);
    for set in [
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
    ] {
        let Some(rom) = load_set(set) else { continue };
        let (installed, chips) = rom.split_at(0x8000);
        let primary = if set == "osa_analystb" {
            Model::Renaissance
        } else {
            Model::Galileo
        };
        let module = Module::of_set(set).expect("catalogue module");
        for (host, data) in [
            (Model::Galileo, galileo.as_deref()),
            (Model::Leonardo, leonardo.as_deref()),
            (Model::Renaissance, renaissance.as_deref()),
        ] {
            let host_rom = if host == primary {
                installed
            } else if let Some(data) = data {
                data
            } else {
                continue;
            };
            let mut m =
                Machine::with_module(host, host_rom, module, chips).expect("supported pair");
            assert_eq!(m.run(1.0, &|| true), Err(Halt::Stopped));
            m.run(8.0, &NEVER).expect("boot");
            m.go();
            m.press(Key::NewGame, 1.0, &NEVER).expect("new game");
            m.run(1.5, &NEVER).expect("settle");
            m.set_level("e1", &NEVER)
                .unwrap_or_else(|e| panic!("{host:?} {set} level {e:?}"));
            assert!(m.module_requests() > 0);
            let mut p = Chess::default();
            if host == primary {
                let mut white = m.clone();
                Hands::go(&mut white, &NEVER).expect("play White");
                let first = white
                    .answer_within(&p, 35., &NEVER)
                    .unwrap_or_else(|| panic!("{host:?} {set} as White"));
                assert!(p.is_legal(first.m), "{set} as White");
            }
            let mv = "e2e4"
                .parse::<UciMove>()
                .expect("UCI")
                .to_move(&p)
                .expect("legal");
            m.play(&p, mv, &NEVER).expect("play");
            p.play_unchecked(mv);
            let mut saved = m.clone();
            let reply = m
                .answer_within(&p, 35., &NEVER)
                .unwrap_or_else(|| panic!("{host:?} {set} after e4"));
            assert!(p.is_legal(reply.m));
            assert!(
                m.module_requests() > saved.module_requests(),
                "{host:?} {set}"
            );
            assert_eq!(saved.answer_within(&p, 35., &NEVER), Some(reply));
            assert_eq!(m.module_requests(), saved.module_requests());
        }
    }
}

#[test]
fn osa_renaissance_with_analyst_d() {
    use femtochess_eboard_proto::{PieceCode, Protocol, Reading, saitek_osa::Osa};
    use std::time::Duration;

    // Drive the real command queue on the emulated clock. In particular,
    // a move's ETB can arrive before the following prompt.
    fn exchange(m: &mut Machine, osa: &mut Osa) -> [PieceCode; 64] {
        let start = m.seconds();
        loop {
            let now = Duration::from_secs_f64(m.seconds());
            assert!(m.seconds() - start < 15.0, "no diagram: {osa:?}");
            assert_eq!(osa.failure(now), None, "{osa:?}");
            for chunk in m.osa_received().chunks(3) {
                for reading in osa.receive(chunk, now) {
                    if let Reading::Pieces(p) = reading {
                        assert!(osa.recognised());
                        return p;
                    }
                }
            }
            for cmd in osa.outgoing(now) {
                m.osa_send(&cmd);
            }
            m.run(0.05, &NEVER).expect("serial exchange");
        }
    }

    fn assert_position(codes: &[PieceCode; 64], moves: &[&str]) {
        let mut game = Chess::default();
        for notation in moves {
            let mv = UciMove::from_ascii(notation.as_bytes())
                .expect("UCI")
                .to_move(&game)
                .expect("legal move");
            game.play_unchecked(mv);
        }
        let board: String = codes
            .iter()
            .map(|piece| piece.fen_char().unwrap_or('.'))
            .collect();
        let expected: String = (0..64)
            .map(|field| {
                game.board()
                    .piece_at(Square::new(field ^ 56))
                    .map_or('.', |piece| piece.char())
            })
            .collect();
        assert_eq!(board, expected, "after {moves:?}");
    }

    let (Some(host), Some(rom)) = (set_of(Model::Renaissance), load_set("osa_analyst")) else {
        eprintln!("no Renaissance or Analyst D ROM: skipped");
        return;
    };
    let module = Module::of_set("osa_analyst").expect("Analyst D module");
    let mut m = Machine::with_module(Model::Renaissance, &host, module, &rom[0x8000..])
        .expect("supported pair");
    m.run(8., &NEVER).expect("boot");
    m.go();
    m.press(Key::NewGame, 1., &NEVER).expect("new game");
    m.run(1.5, &NEVER).expect("settle");
    m.osa_received();

    let booted = m;
    for (baud, key) in [
        (1200, None),
        (2400, Some(Key::Rook)),
        (4800, Some(Key::Queen)),
        (9600, Some(Key::King)),
    ] {
        let mut m = booted.clone();
        if let Some(key) = key {
            for key in [Key::SetUp, Key::Function, key] {
                m.press(key, 1.0, &NEVER).expect("baud rate");
            }
            m.run(1.0, &NEVER).expect("baud change");
            m.osa_received();
        }
        let baseline = m.osa_errors();
        assert!(talk(&mut m, "o\r").contains(&format!("Saitek OSA ({baud} baud)")));
        let mut osa = Osa::default();
        osa.start(Duration::ZERO);
        if baud == 9600 {
            // A dirty command line produces the real FTDI trace's "???" and prompt.
            m.osa_send(b"x");
        }
        let start = exchange(&mut m, &mut osa);
        assert_position(&start, &[]);
        // If the engine opens, ANALYSIS must also accept the first move.
        let mut opening = m.clone();
        let mut other = Osa::default();
        other.start(Duration::ZERO);
        exchange(&mut opening, &mut other);
        other.engine_move("e2e4", &start, true);
        assert_position(&exchange(&mut opening, &mut other), &["e2e4"]);

        let play = |m: &mut Machine, from, to| {
            m.set_square(from, false, 1., &NEVER).expect("lift");
            m.set_square(to, true, 1., &NEVER).expect("place");
            m.run(1., &NEVER).expect("settle");
        };
        if baud == 9600 {
            // FT232R trace: a takeback of the flipped engine opening leaves
            // the standard diagram but the sensors still see Black nearby.
            let mut board = opening.clone();
            play(&mut board, Square::D7, Square::D5);
            play(&mut board, Square::D5, Square::D7);
            let mut reconnect = Osa::default();
            reconnect.start(Duration::ZERO);
            assert_position(&exchange(&mut board, &mut reconnect), &[]);
            play(&mut board, Square::E2, Square::E4);
            assert_position(&exchange(&mut board, &mut reconnect), &["e2e4"]);
        }
        // Black on the near side: physical d7-d5 copies e2-e4, d2-d4 replies e7-e5.
        play(&mut opening, Square::D7, Square::D5);
        // Reconnecting mid-game must preserve both the move and the flip.
        other.start(Duration::ZERO);
        assert_position(&exchange(&mut opening, &mut other), &["e2e4"]);
        play(&mut opening, Square::D2, Square::D4);
        let reply = exchange(&mut opening, &mut other);
        assert_position(&reply, &["e2e4", "e7e5"]);
        other.engine_move("g1f3", &reply, false);
        assert_position(
            &exchange(&mut opening, &mut other),
            &["e2e4", "e7e5", "g1f3"],
        );
        play(&mut opening, Square::B8, Square::C6);
        play(&mut opening, Square::G1, Square::F3);
        let reply = exchange(&mut opening, &mut other);
        assert_position(&reply, &["e2e4", "e7e5", "g1f3", "b8c6"]);

        // The Renaissance trace: 3.d4 exd4 4.Nxd4 with Black on the
        // near side. Read the capture directly from the serial move line.
        other.engine_move("d2d4", &reply, false);
        assert_position(
            &exchange(&mut opening, &mut other),
            &["e2e4", "e7e5", "g1f3", "b8c6", "d2d4"],
        );
        play(&mut opening, Square::E7, Square::E5);
        opening
            .set_square(Square::D4, false, 1., &NEVER)
            .expect("lift e5");
        opening
            .set_square(Square::E5, false, 1., &NEVER)
            .expect("take d4");
        opening
            .set_square(Square::E5, true, 1., &NEVER)
            .expect("place on d4");
        opening.run(1., &NEVER).expect("settle");
        let now = Duration::from_secs_f64(opening.seconds());
        let reply = exchange(&mut opening, &mut other);
        assert_eq!(
            now,
            Duration::from_secs_f64(opening.seconds()),
            "capture waited for a diagram at {baud}"
        );
        assert_position(&reply, &["e2e4", "e7e5", "g1f3", "b8c6", "d2d4", "e5d4"]);
        other.engine_move("f3d4", &reply, false);
        assert_position(
            &exchange(&mut opening, &mut other),
            &["e2e4", "e7e5", "g1f3", "b8c6", "d2d4", "e5d4", "f3d4"],
        );
        assert_eq!(opening.osa_errors(), baseline);

        // Fool's mate, moving the pieces on the board between replies.
        play(&mut m, Square::F2, Square::F3);
        let white = exchange(&mut m, &mut osa);
        assert_position(&white, &["f2f3"]);
        osa.engine_move("e7e5", &white, false);
        let black = exchange(&mut m, &mut osa);
        assert_position(&black, &["f2f3", "e7e5"]);
        play(&mut m, Square::E7, Square::E5);
        play(&mut m, Square::G2, Square::G4);
        let next = exchange(&mut m, &mut osa);
        assert_position(&next, &["f2f3", "e7e5", "g2g4"]);
        osa.engine_move("d8h4", &next, false);
        let mate = exchange(&mut m, &mut osa);
        assert_position(&mate, &["f2f3", "e7e5", "g2g4", "d8h4"]);
        assert_eq!(m.osa_errors(), baseline);
    }
}
