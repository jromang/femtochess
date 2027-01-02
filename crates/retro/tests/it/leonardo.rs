//! Kaplan and Barnes's Leonardo, Galileo, Renaissance and Turbo S-24K.

use crate::support::keyed::{NEVER, player_move, uci};
use crate::support::play::{Find, engine_at, game, takeback};
use crate::support::roms;
use femtochess_eboard_proto::saitek_osa::{Decoder, Event, Osa};
use femtochess_eboard_proto::{PieceCode, Protocol, Reading};
use femtochess_retro::follow::{Clocked, Hands};
use femtochess_retro::machines::saitek::leonardo::{Halt, Host, Key, Machine, Model};
use femtochess_retro_devices::leds::Duty;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, File, Move, Position, Rank, Square};
use std::time::Duration;

mod destination;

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

/// Each machine plays both sides, at its quickest level (5 s a move).
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_play_both_sides() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let start = std::time::Instant::now();
        let first = levels(model)[0];
        let (_, moves) = game(&mut engine_at(&set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut engine_at(&set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: Level then shows it.
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let mut fresh = Machine::new(Host::Alone(model), &set);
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
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Leonardo, Model::Renaissance, Model::TurboS24k] {
        let set = roms::load(model.set());
        let mut machine = engine_at(&set, levels(model)[0]);
        takeback(&mut machine);
    }
}

/// The machine's own promotion, its piece read on the machine (the Turbo S-24K's piece LED, the
/// Renaissance's LCD; the Leonardo showed none, a queen then): the pawn takes on h8 or a8 and
/// becomes a queen; the game goes on.
#[test]
#[ignore = "needs the ROMs"]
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
        let set = roms::load(model.set());
        let mut machine = engine_at(&set, levels(model)[0]);
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        for (ply, expected) in line.split_whitespace().enumerate() {
            let m = if ply % 2 == 0 {
                let m = machine
                    .find(&position, &history)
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
            .find(&position, &history)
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
#[ignore = "needs the ROMs"]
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
        let set = roms::load(model.set());
        let mut m = Machine::new(Host::Alone(model), &set);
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
#[ignore = "needs the ROMs"]
fn the_quickest_level_takes_its_seconds() {
    for model in [Model::Leonardo, Model::TurboS24k] {
        let set = roms::load(model.set());
        let mut m = Machine::new(Host::Alone(model), &set);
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
#[ignore = "needs the ROMs"]
fn the_osa_link_runs_at_9600_baud() {
    let set = roms::load(Model::Leonardo.set());
    let mut m = Machine::new(Host::Alone(Model::Leonardo), &set);
    m.run(8.0, &NEVER).expect("runs");
    set_baud(&mut m, Key::King);
    assert_eq!(m.osa_baud(), Some(9375));
    let answer = talk(&mut m, "o\r");
    assert!(
        answer.ends_with("- Saitek OSA (9600 baud), Version 1.4 -\r\n>\u{17}"),
        "{answer:?}"
    );
    assert_eq!(m.osa_errors(), 0);
}

/// The machine's speed: machine seconds per host second, thinking at 5 s a move.
#[test]
#[ignore = "needs the ROMs"]
fn speed() {
    for model in [Model::Leonardo, Model::Renaissance, Model::TurboS24k] {
        let set = roms::load(model.set());
        let mut machine = Machine::new(Host::Alone(model), &set);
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
#[ignore = "needs the ROMs"]
fn osa_modules_exchange_data_with_all_three_hosts_and_replay_a_snapshot() {
    let galileo = roms::load(Model::Galileo.set());
    let leonardo = roms::load(Model::Leonardo.set());
    let renaissance = roms::load(Model::Renaissance.set());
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
        let expansion = roms::load(set);
        let primary = if set == "osa_analystb" {
            Model::Renaissance
        } else {
            Model::Galileo
        };
        for (host, data) in [
            (Model::Galileo, &galileo),
            (Model::Leonardo, &leonardo),
            (Model::Renaissance, &renaissance),
        ] {
            let mut m = Machine::with_module(data, &expansion).expect("supported pair");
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
                    .unwrap_or_else(|e| panic!("{host:?} {set} as White: {e}"));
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
                .unwrap_or_else(|e| panic!("{host:?} {set} after e4: {e}"));
            assert!(p.is_legal(reply.m));
            assert!(
                m.module_requests() > saved.module_requests(),
                "{host:?} {set}"
            );
            assert_eq!(saved.answer_within(&p, 35., &NEVER), Ok(reply));
            assert_eq!(m.module_requests(), saved.module_requests());
        }
    }
}

// A move's ETB can arrive before the following prompt.
fn poll_osa(m: &mut Machine, osa: &mut Osa) -> Option<[PieceCode; 64]> {
    poll_with(m, osa, |_| {})
}

fn poll_with(
    m: &mut Machine,
    osa: &mut Osa,
    mut sent: impl FnMut(&[u8]),
) -> Option<[PieceCode; 64]> {
    let now = Duration::from_secs_f64(m.seconds());
    assert_eq!(osa.failure(now), None, "{osa:?}");
    let mut position = None;
    for chunk in m.osa_received().chunks(3) {
        for reading in osa.receive(chunk, now) {
            if let Reading::Pieces(p) = reading {
                assert!(osa.recognised());
                assert!(position.replace(p).is_none(), "duplicate diagram");
            }
        }
    }
    for cmd in osa.outgoing(now) {
        sent(&cmd);
        m.osa_send(&cmd);
    }
    position
}

fn exchange(m: &mut Machine, osa: &mut Osa) -> [PieceCode; 64] {
    let start = m.seconds();
    loop {
        if let Some(position) = poll_osa(m, osa) {
            return position;
        }
        assert!(m.seconds() - start < 15.0, "no diagram: {osa:?}");
        m.run(0.05, &NEVER).expect("serial exchange");
    }
}

// Each square has four corner lamps. The Renaissance alternates the
// two squares, so sample several flashes before touching either piece.
fn guided(m: &mut Machine, osa: &mut Osa, from: Square, to: Square) -> [PieceCode; 64] {
    m.leds();
    let mut last = None;
    let mut switches = 0;
    let mut confirmed = None;
    let mut flipping = false;
    // At 1200 baud even the prompts for the flipped opening take several seconds.
    for _ in 0..200 {
        if let Some(position) = poll_with(m, osa, |cmd| flipping |= cmd == b"PLAY\r") {
            assert!(confirmed.replace(position).is_none(), "duplicate move");
        }
        m.run(0.05, &NEVER).expect("guidance");
        let lamps = m.leds();
        // PLAY can light the Saitek's own opening before ANALYSIS.
        if flipping && confirmed.is_none() {
            continue;
        }
        if let Some(lit) = move_lamp(&lamps, from, to)
            && last.replace(lit).is_some_and(|previous| previous != lit)
        {
            switches += 1;
        }
    }
    assert!(switches >= 4, "{from}-{to} switched only {switches} times");
    confirmed.expect("the engine move should be in the logical diagram")
}

fn move_lamp(lamps: &Duty<256>, from: Square, to: Square) -> Option<Square> {
    for x in 0..=8 {
        for y in 0..=8 {
            if lamps.lit(x, y, 0.03) {
                assert!(
                    [from, to].iter().any(|square| {
                        let file = usize::from(square.file());
                        let rank = usize::from(square.rank());
                        (file..=file + 1).contains(&x) && (rank..=rank + 1).contains(&y)
                    }),
                    "unexpected lamp ({x}, {y}) during {from}-{to}"
                );
            }
        }
    }
    // A sample spanning a transition can contain both squares.
    match [from, to].map(|square| square_lit(lamps, square)) {
        [true, false] => Some(from),
        [false, true] => Some(to),
        _ => None,
    }
}

fn square_lit(lamps: &Duty<256>, square: Square) -> bool {
    let x = usize::from(square.file());
    let y = usize::from(square.rank());
    (x..=x + 1).all(|i| (y..=y + 1).all(|j| lamps.lit(i, j, 0.03)))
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
                .map_or('.', shakmaty::Piece::char)
        })
        .collect();
    assert_eq!(board, expected, "after {moves:?}");
}

fn play(m: &mut Machine, from: Square, to: Square) {
    m.set_square(from, false, 1., &NEVER).expect("lift");
    m.set_square(to, true, 1., &NEVER).expect("place");
    m.run(1., &NEVER).expect("settle");
}

fn renaissance_with_analyst_d(model: Model) -> Machine {
    let host = roms::load(model.set());
    let expansion = roms::load("osa_analyst");
    let mut m = Machine::with_module(&host, &expansion).expect("supported pair");
    m.run(8., &NEVER).expect("boot");
    m.go();
    m.press(Key::NewGame, 1., &NEVER).expect("new game");
    m.run(1.5, &NEVER).expect("settle");
    m.osa_received();
    m
}

fn set_baud(m: &mut Machine, key: Key) {
    for key in [Key::SetUp, Key::Function, key] {
        m.press(key, 1.0, &NEVER).expect("baud rate");
    }
    m.run(1.0, &NEVER).expect("baud change");
    m.osa_received();
}

#[test]
#[ignore = "needs the ROMs"]
fn osa_renaissance_with_analyst_d() {
    let booted = renaissance_with_analyst_d(Model::Renaissance);
    for (baud, key) in [
        (1200, None),
        (2400, Some(Key::Rook)),
        (4800, Some(Key::Queen)),
        (9600, Some(Key::King)),
    ] {
        let mut m = booted.clone();
        if let Some(key) = key {
            set_baud(&mut m, key);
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
        if baud == 9600 {
            castling_delays(&m);
        }
        take_back_pair(m.clone());
        special_moves(&m);
        flipped_game(m.clone(), baud);

        // Fool's mate, moving the pieces on the board between replies.
        play(&mut m, Square::F2, Square::F3);
        let white = exchange(&mut m, &mut osa);
        assert_position(&white, &["f2f3"]);
        osa.engine_move("e7e5", &white, false);
        let black = guided(&mut m, &mut osa, Square::E7, Square::E5);
        if baud == 9600 {
            // A slow player crosses the idle POSITION poll.
            m.run(12., &NEVER).expect("wait for the player");
            for _ in 0..80 {
                assert_eq!(poll_osa(&mut m, &mut osa), None);
                m.run(0.05, &NEVER).expect("idle poll");
            }
        }
        play(&mut m, Square::E7, Square::E5);
        assert_eq!(poll_osa(&mut m, &mut osa), None);
        assert_position(&black, &["f2f3", "e7e5"]);
        play(&mut m, Square::G2, Square::G4);
        let next = exchange(&mut m, &mut osa);
        assert_position(&next, &["f2f3", "e7e5", "g2g4"]);
        osa.engine_move("d8h4", &next, false);
        let mate = guided(&mut m, &mut osa, Square::D8, Square::H4);
        play(&mut m, Square::D8, Square::H4);
        assert_eq!(poll_osa(&mut m, &mut osa), None);
        assert_position(&mate, &["f2f3", "e7e5", "g2g4", "d8h4"]);
        assert_eq!(m.osa_errors(), baseline);
    }
}

// PLAY lets Analyst D choose its own move. In this opening the ROM
// castles, so its lamps give a reference independent of OSA's MOVE.
#[test]
#[ignore = "needs Renaissance and Analyst D ROMs"]
fn native_renaissance_castle() {
    let mut m = renaissance_with_analyst_d(Model::Renaissance);
    set_baud(&mut m, Key::King);
    talk(&mut m, "o\r");
    talk(&mut m, "SETLEVEL E1\r");
    talk(&mut m, "ANALYSIS\r");
    let mut game = Chess::default();
    for uci in "e2e4 e7e5 g1f3 b8c6 f1b5 a7a6 b5a4 g8f6".split_whitespace() {
        let mv = uci
            .parse::<UciMove>()
            .expect("UCI")
            .to_move(&game)
            .expect("legal opening");
        m.play(&game, mv, &NEVER).expect("move");
        game.play_unchecked(mv);
        m.run(0.7, &NEVER).expect("settle");
        m.osa_received();
    }
    m.leds();
    m.osa_send(b"PLAY\r");
    let mut flashes = Vec::new();
    for _ in (0..6000).step_by(8) {
        m.run(0.008, &NEVER).expect("sample lamps");
        if let Some(square) = move_lamp(&m.leds(), Square::E1, Square::G1)
            && flashes.last() != Some(&square)
        {
            flashes.push(square);
        }
    }
    assert!(
        flashes.starts_with(&[Square::E1, Square::G1, Square::E1, Square::G1]),
        "{flashes:?}"
    );
    m.set_square(Square::E1, false, 0., &NEVER)
        .expect("lift king");
    for _ in 0..100 {
        m.run(0.008, &NEVER).expect("king in hand");
        assert_eq!(m.leds().wide_row(8, 0.03), 0);
    }
    m.set_square(Square::G1, true, 0.8, &NEVER)
        .expect("place king");
    assert!(square_lit(&m.leds(), Square::H1));
    m.set_square(Square::H1, false, 0.8, &NEVER)
        .expect("lift rook");
    assert!(square_lit(&m.leds(), Square::F1));
    m.set_square(Square::F1, true, 0.8, &NEVER)
        .expect("place rook");
    play(&mut m, Square::F8, Square::E7);
    let mut decoder = Decoder::default();
    let moves: Vec<_> = m
        .osa_received()
        .into_iter()
        .filter_map(|b| match decoder.push(b) {
            Some(Event::Move(mv)) => Some(mv),
            _ => None,
        })
        .collect();
    assert_eq!(moves, ["O-O", "f8e7"]);
}

fn take_back_pair(mut board: Machine) {
    let mut osa = Osa::default();
    osa.start(Duration::ZERO);
    assert_position(&exchange(&mut board, &mut osa), &[]);
    play(&mut board, Square::E2, Square::E4);
    let white = exchange(&mut board, &mut osa);
    assert_position(&white, &["e2e4"]);
    osa.engine_move("e7e5", &white, false);
    assert_position(
        &guided(&mut board, &mut osa, Square::E7, Square::E5),
        &["e2e4", "e7e5"],
    );
    play(&mut board, Square::E7, Square::E5);
    play(&mut board, Square::E5, Square::E7);
    assert_eq!(exchange(&mut board, &mut osa), white);
    play(&mut board, Square::E4, Square::E2);
    assert_position(&exchange(&mut board, &mut osa), &[]);
    play(&mut board, Square::D2, Square::D4);
    assert_position(&exchange(&mut board, &mut osa), &["d2d4"]);
}

fn special_moves(board: &Machine) {
    // Both orientations from the Renaissance report. Play on past each
    // castle or en passant to check that the sensors accept the reply.
    let black = |moves: &[&str]| osa_game(board.clone(), Color::Black, moves);
    let white = |moves: &[&str]| osa_game(board.clone(), Color::White, moves);
    black(&[
        "d2d4", "d7d5", "c2c4", "g8f6", "b1c3", "e7e6", "c1g5", "f8b4", "e2e3", "e8g8", "a2a3",
    ]);
    white(&[
        "e2e4", "e7e5", "f1c4", "g8f6", "c2c3", "b8c6", "d1c2", "f8c5", "g1f3", "d7d6", "e1g1",
        "a7a6",
    ]);
    white(&[
        "d2d4", "d7d5", "b1c3", "b8c6", "c1f4", "c8f5", "d1d2", "d8d7", "e1c1", "a7a6",
    ]);
    black(&[
        "e2e4", "d7d5", "e4d5", "d8d5", "b1c3", "d5d8", "g1f3", "b8c6", "f1b5", "c8g4", "e1g1",
        "d8d7", "d2d3", "e8c8", "a2a3",
    ]);
    black(&["g1f3", "d7d5", "a2a3", "d5d4", "e2e4", "d4e3", "d2e3"]);
    black(&["e2e4", "a7a6", "e4e5", "d7d5", "e5d6", "c7d6"]);
}

fn castling_delays(board: &Machine) {
    let mut m = board.clone();
    let mut moves = vec![
        "d2d4", "c7c5", "d4d5", "d7d6", "c2c4", "g7g6", "b1c3", "f8g7", "e2e4", "e7e6", "g1f3",
        "g8e7", "f1e2",
    ];
    let mut osa = Osa::default();
    let before = play_osa_game(&mut m, &mut osa, Color::Black, &moves);
    osa.engine_move("e8g8", &before, false);
    let castle = copy_castle(&mut m, &mut osa, Square::E8, Square::G8, Square::H8, 1000);
    moves.push("e8g8");
    assert_position(&castle, &moves);
    play(&mut m, Square::A2, Square::A3);
    moves.push("a2a3");
    assert_position(&exchange(&mut m, &mut osa), &moves);

    // With Black nearby, the outer edge of the white rook's h1 is physical file a.
    for lift in [400, 1000, 2000, 10_000] {
        let mut m = board.clone();
        let mut moves = vec![
            "e2e4", "c7c5", "g1f3", "d7d6", "b1c3", "e7e6", "f1e2", "g8f6",
        ];
        let before = play_osa_game(&mut m, &mut osa, Color::White, &moves);
        if lift == 10_000 {
            osa.start(Duration::from_secs_f64(m.seconds()));
            assert_eq!(exchange(&mut m, &mut osa), before);
        }
        osa.engine_move("e1g1", &before, false);
        let castle = copy_castle(&mut m, &mut osa, Square::D8, Square::B8, Square::A8, lift);
        moves.push("e1g1");
        assert_position(&castle, &moves);
        play(&mut m, Square::C1, Square::D2);
        moves.push("f8e7");
        assert_position(&exchange(&mut m, &mut osa), &moves);
    }
}

// The reported game stops at 13.Qd4. Leave the king untouched through
// an idle POSITION poll before copying the reply and playing on.
#[test]
#[ignore = "needs the three Renaissance ROMs and Analyst D"]
fn renaissance_castle_after_qd4() {
    for model in [Model::Renaissance, Model::RenaissanceB, Model::RenaissanceC] {
        castle_after_qd4(renaissance_with_analyst_d(model));
    }
}

fn castle_after_qd4(mut m: Machine) {
    set_baud(&mut m, Key::King);
    let mut moves = vec![
        "e2e4", "c7c5", "g1f3", "b8c6", "d2d4", "c5d4", "f3d4", "g8f6", "f2f3", "g7g6", "c2c4",
        "f8g7", "c1e3", "c6d4", "e3d4", "d8c7", "b1c3", "b7b6", "c3d5", "c7d8", "d5f6", "g7f6",
        "d4f6", "e7f6", "d1d4",
    ];
    let mut osa = Osa::default();
    let before = play_osa_game(&mut m, &mut osa, Color::Black, &moves);
    osa.engine_move("e8g8", &before, false);
    let castle = copy_castle(&mut m, &mut osa, Square::E8, Square::G8, Square::H8, 20_000);
    moves.push("e8g8");
    assert_position(&castle, &moves);
    play(&mut m, Square::A2, Square::A3);
    moves.push("a2a3");
    assert_position(&exchange(&mut m, &mut osa), &moves);
}

// The outer two lamps belong only to the rook. The other two can
// also be lit by the king's destination during kingside castling.
fn copy_castle(
    board: &mut Machine,
    osa: &mut Osa,
    king: Square,
    to: Square,
    rook: Square,
    lift: usize,
) -> [PieceCode; 64] {
    let edge = if rook.file() == File::A { 0 } else { 8 };
    let rook_to = Square::new(u32::from(king).midpoint(u32::from(to)));
    board.leds();
    let mut confirmed = None;
    let mut saw_rook = false;
    let mut saw_destination = false;
    let mut last = None;
    let mut switches = 0;
    for ms in (0..lift + 2400).step_by(8) {
        let change = match ms.checked_sub(lift) {
            Some(0) => Some((king, false)),
            Some(400) => Some((to, true)),
            Some(800) => Some((rook, false)),
            Some(1200) => Some((rook_to, true)),
            _ => None,
        };
        if let Some((square, occupied)) = change {
            board
                .set_square(square, occupied, 0., &NEVER)
                .expect("copy castle");
        }
        if let Some(position) = poll_osa(board, osa) {
            assert!(ms >= lift + 1200, "confirmed before placing the rook");
            assert!(confirmed.replace(position).is_none());
        }
        board.run(0.008, &NEVER).expect("sample guidance");
        let lamps = board.leds();
        if ms < lift + 400 {
            let lit = move_lamp(&lamps, king, to);
            if ms < lift
                && let Some(lit) = lit
                && last.replace(lit).is_some_and(|prev| prev != lit)
                && ms + 3000 >= lift
            {
                switches += 1;
            }
        } else if (lift + 800..lift + 1200).contains(&ms) {
            saw_destination |= square_lit(&lamps, rook_to);
        }
        if lamps.wide_row(edge, 0.03) != 0 {
            assert!(ms >= lift + 400, "{rook} at {ms} ms, lift at {lift}");
            saw_rook |= ms < lift + 800 && square_lit(&lamps, rook);
        }
    }
    assert!(
        last.is_some(),
        "no announcement of {king}-{to} before {lift} ms"
    );
    assert!(
        lift < 3200 || switches >= 4,
        "{king}-{to} switched {switches} times"
    );
    assert!(saw_rook, "missing guidance for {rook}");
    assert!(saw_destination, "missing guidance for {rook_to}");
    confirmed.expect("the castle should be confirmed")
}

fn osa_game(mut board: Machine, engine: Color, moves: &[&str]) {
    play_osa_game(&mut board, &mut Osa::default(), engine, moves);
}

fn play_osa_game(
    board: &mut Machine,
    osa: &mut Osa,
    engine: Color,
    moves: &[&str],
) -> [PieceCode; 64] {
    let physical = |sq: Square| {
        if engine == Color::White {
            sq.rotate_180()
        } else {
            sq
        }
    };
    osa.start(Duration::ZERO);
    let mut codes = exchange(board, osa);
    let mut game = Chess::default();
    for (ply, notation) in moves.iter().enumerate() {
        let uci = notation
            .parse::<UciMove>()
            .expect("the game uses UCI notation");
        let mv = uci.to_move(&game).expect("the game should be legal");
        let UciMove::Normal { from, to, .. } = uci else {
            panic!("the game only uses coordinate moves");
        };
        if game.turn() == engine {
            osa.engine_move(notation, &codes, ply == 0);
            if let Move::Castle { rook, .. } = mv {
                codes = copy_castle(
                    board,
                    osa,
                    physical(from),
                    physical(to),
                    physical(rook),
                    3200,
                );
            } else {
                codes = guided(board, osa, physical(from), physical(to));
            }
        }
        if game.turn() != engine || !mv.is_castle() {
            if engine == Color::White {
                assert!(!mv.is_capture());
                play(board, physical(from), physical(to));
                if let Move::Castle { rook, .. } = mv {
                    let side = mv.castling_side().expect("a castle has a side");
                    let dest = Square::from_coords(side.rook_to_file(), rook.rank());
                    play(board, physical(rook), physical(dest));
                }
            } else {
                board.play(&game, mv, &NEVER).expect("move pieces");
                board.run(1., &NEVER).expect("settle");
            }
        }
        if game.turn() == engine {
            assert_eq!(poll_osa(board, osa), None);
            if mv.is_castle() || mv.is_en_passant() {
                board.leds();
                board.run(1., &NEVER).expect("one complete flash cycle");
                let lamps = board.leds();
                assert!(
                    (0..=8).all(|row| lamps.wide_row(row, 0.01) == 0),
                    "{notation}"
                );
            }
        } else {
            codes = exchange(board, osa);
        }
        game.play_unchecked(mv);
        assert_position(&codes, &moves[..=ply]);
    }
    codes
}

fn flipped_game(mut opening: Machine, baud: u32) {
    let baseline = opening.osa_errors();
    let mut other = Osa::default();
    other.start(Duration::ZERO);
    let start = exchange(&mut opening, &mut other);
    other.engine_move("e2e4", &start, true);
    let white = guided(&mut opening, &mut other, Square::D7, Square::D5);
    play(&mut opening, Square::D7, Square::D5);
    assert_position(&white, &["e2e4"]);
    if baud == 9600 {
        // FT232R trace: a takeback of the flipped engine opening leaves
        // the standard diagram but the sensors still see Black nearby.
        let mut board = opening.clone();
        play(&mut board, Square::D5, Square::D7);
        let mut reconnect = Osa::default();
        reconnect.start(Duration::ZERO);
        assert_position(&exchange(&mut board, &mut reconnect), &[]);
        play(&mut board, Square::E2, Square::E4);
        assert_position(&exchange(&mut board, &mut reconnect), &["e2e4"]);
    }
    // Black on the near side: physical d7-d5 copies e2-e4, d2-d4 replies e7-e5.
    // Reconnecting mid-game must preserve both the move and the flip.
    other.start(Duration::ZERO);
    assert_position(&exchange(&mut opening, &mut other), &["e2e4"]);
    play(&mut opening, Square::D2, Square::D4);
    let reply = exchange(&mut opening, &mut other);
    assert_position(&reply, &["e2e4", "e7e5"]);
    other.engine_move("g1f3", &reply, false);
    let white = guided(&mut opening, &mut other, Square::B8, Square::C6);
    play(&mut opening, Square::B8, Square::C6);
    assert_position(&white, &["e2e4", "e7e5", "g1f3"]);
    play(&mut opening, Square::G1, Square::F3);
    let reply = exchange(&mut opening, &mut other);
    assert_position(&reply, &["e2e4", "e7e5", "g1f3", "b8c6"]);

    // The Renaissance trace: 3.d4 exd4 4.Nxd4 with Black on the
    // near side. Read the capture directly from the serial move line.
    other.engine_move("d2d4", &reply, false);
    let white = guided(&mut opening, &mut other, Square::E7, Square::E5);
    play(&mut opening, Square::E7, Square::E5);
    assert_position(&white, &["e2e4", "e7e5", "g1f3", "b8c6", "d2d4"]);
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
    let white = guided(&mut opening, &mut other, Square::C6, Square::E5);
    opening
        .set_square(Square::E5, false, 1., &NEVER)
        .expect("take d4");
    play(&mut opening, Square::C6, Square::E5);
    assert_position(
        &white,
        &["e2e4", "e7e5", "g1f3", "b8c6", "d2d4", "e5d4", "f3d4"],
    );
    assert_eq!(opening.osa_errors(), baseline);
}
