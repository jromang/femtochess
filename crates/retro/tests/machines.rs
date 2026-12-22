//! Every machine the crate plays, from the user's ROMs on the simulator's card
//! (`$FEMTOCHESS_ROMS`, else `~/.local/share/femtochess/sd/engines/retro`): built from its set as
//! the boards build it ([`machines::engine`]), it answers 1. e4 with a legal move. Sets not on
//! the card are skipped.

use femtochess_engines::Limits;
use femtochess_retro::{follow::Hands, machines, rom, scisys, sensory48, turbo16k};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Position};

fn roms() -> Option<std::path::PathBuf> {
    std::env::var_os("FEMTOCHESS_ROMS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
            })
        })
}

#[test]
fn every_machine_answers_from_its_set() {
    let Some(dir) = roms() else {
        eprintln!("no ROM folder: skipped");
        return;
    };
    let mut sets: Vec<&str> = rom::KNOWN.iter().map(|k| k.set).collect();
    sets.dedup();
    sets.extend(rom::SHARED_ARCHIVES.map(|row| row.0));
    let (mut played, mut skipped) = (0, 0);
    for set in sets {
        if !machines::plays(set) {
            continue;
        }
        let archive = rom::archive_set(set);
        let path = dir.join(format!("{archive}.zip"));
        if !path.exists() {
            skipped += 1;
            continue;
        }
        let zip = std::fs::read(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        let rom = rom::load_set(&zip, set).unwrap_or_else(|| panic!("{set}: incomplete archive"));
        let mut engine = machines::engine(set, &rom).expect("the machine");
        let start = Chess::default();
        let e4 = UciMove::from_ascii(b"e2e4")
            .expect("UCI")
            .to_move(&start)
            .expect("legal");
        let mut position = start.clone();
        position.play_unchecked(e4);
        let history = [start, position.clone()];
        let found = engine
            .go(&position, &history, &Limits::default())
            .unwrap_or_else(|| panic!("{set}: no move"));
        assert!(position.is_legal(found.best), "{set}: {:?}", found.best);
        eprintln!("{set}: 1. e4 {}", UciMove::from_standard(found.best));
        played += 1;
    }
    eprintln!("{played} machines answered, {skipped} sets not on the card");
}

#[test]
fn shared_archives_preserve_machine_identity() {
    for (set, archive, name) in rom::SHARED_ARCHIVES {
        assert_eq!(rom::canonical_set(set), set);
        assert_eq!(rom::archive_set(set), archive);
        let chips: Vec<_> = rom::set_files(set).collect();
        let expected = match archive {
            "gen32" | "gen32a" | "gen32l" => 1,
            _ if archive.starts_with("osa_") => 3,
            _ => 2,
        };
        assert_eq!(chips.len(), expected, "{set}");
        assert!(chips.iter().all(|chip| chip.set == archive));
        let image = vec![0; chips.iter().map(|chip| chip.size).sum()];
        let engine = machines::engine(set, &image).expect(set);
        assert_eq!(engine.name(), name);
        assert_ne!(name, chips[0].name);
    }
}

/// The installer builds each cartridge set from its files, including the base
/// program where needed. A clone shares the parent's ROM even without its own dump.
#[test]
fn program_modules_and_clones_use_their_boards_roms() {
    for (alias, parent) in [
        ("kblitzx", "kblitz"),
        ("kblitzxa", "kblitza"),
        ("cougar", "centurion"),
        ("regency", "kchal"),
        ("granada", "sroyal"),
        ("supra", "sroyal"),
        ("schachak", "chessac"),
        ("sapphire2", "diamond2"),
    ] {
        let hashes = |set: &str| rom::set_files(set).map(|r| r.sha256).collect::<Vec<_>>();
        assert!(!hashes(alias).is_empty());
        assert_eq!(hashes(alias), hashes(parent));
    }
    for (clone, parent) in [("compan3", "turbo16k"), ("tmate", "conquist")] {
        let hashes = |set: &str| rom::set_files(set).map(|r| r.sha256).collect::<Vec<_>>();
        assert_eq!(hashes(clone), hashes(parent));
        assert_eq!(
            turbo16k::Model::of_set(clone)
                .expect("8 MHz clone")
                .crystal(),
            8_000_000
        );
    }
    for (set, chips, size) in [
        ("osa_maestroa", 1, 32768),
        ("osa_maestro", 2, 32768),
        ("osa_maestroa2", 1, 32768),
        ("osa_maestrob1", 2, 32768),
        ("osa_maestrob2", 2, 32768),
        ("osa_maestrob3", 2, 32768),
        ("osa_maestroc1", 2, 32768),
        ("osa_maestroc2", 2, 32768),
        ("osa_maestroc3", 2, 32768),
        ("osa_maestrod2", 2, 32768),
        ("osa_maestrodp", 2, 32768),
        ("osa_maestrodpp", 2, 32768),
        ("osa_analystb", 2, 32768),
        ("osa_analystc1", 2, 32768),
        ("osa_analystc2", 2, 32768),
        ("osa_analystc3", 2, 32768),
        ("osa_analystd1", 2, 32768),
        ("osa_analyst", 2, 32768),
        ("osa_analystdp", 2, 32768),
        ("osa_analystdpp", 2, 32768),
        ("osa_bforce", 1, 32768),
        ("osa_sparc", 4, 65536),
        ("osa_sparc512a", 4, 65536),
    ] {
        let mut files = rom::set_files(set);
        let host = if set == "osa_analystb" {
            "renaissa"
        } else {
            "galileo"
        };
        let expected = rom::set_files(host).next().expect("host ROM");
        assert_eq!(
            files.next().expect("host ROM").sha256,
            expected.sha256,
            "{set}"
        );
        assert_eq!(files.map(|f| f.size).collect::<Vec<_>>(), vec![size; chips]);
    }
    for (set, size) in [("strong", 2048), ("csss", 4096), ("hmss", 4096)] {
        let files: Vec<_> = rom::set_files(set).collect();
        assert_eq!(files.len(), 2);
        assert_eq!(
            files[0].sha256,
            rom::set_files("schess")
                .next()
                .expect("Sensor Chess ROM")
                .sha256
        );
        assert_eq!(files[1].size, size);
        let mut bytes = vec![1; 4096];
        bytes.extend(vec![2; size]);
        let image = scisys::Model::of_set(set)
            .expect("Sensor Chess cartridge")
            .image(&bytes);
        assert_eq!(&image[0xf000..], &bytes[..4096]);
        assert_eq!(&image[0x8000..0x8000 + size], &bytes[4096..]);
        assert!(image[0x8000 + size..0x9000].iter().all(|&b| b == 0xff));
    }
    let msc = rom::set_files("miniscco").next().expect("Mini Sensory ROM");
    assert_eq!(msc.size, 2048);
    for set in ["cac_z8", "cbo_z8"] {
        let chips: Vec<_> = rom::set_files(set).collect();
        assert_eq!(chips.len(), 2);
        assert_eq!(chips[0].sha256, msc.sha256);
        assert_eq!(chips[1].size, 8192);
        if set == "cac_z8" {
            assert_eq!(
                chips[1].sha256,
                rom::set_files("cac")
                    .next()
                    .expect("Advanced Chess ROM")
                    .sha256
            );
        }
    }
    let mut module = [0; 8192];
    module[4096..].fill(1);
    assert_eq!(&*sensory48::Model::Advanced.image(&module), &module[4096..]);
}

fn load(set: &str) -> Option<Vec<u8>> {
    let path = roms()?.join(format!("{}.zip", rom::archive_set(set)));
    if !path.exists() {
        eprintln!("no ROM for {set}: skipped");
        return None;
    }
    Some(rom::load_set(&std::fs::read(path).expect("read set"), set).expect("complete set"))
}

/// Play White's moves through the same history and Level option as a game.
/// If Black's moves are specified too, check what the follower read from the display.
fn line(set: &str, white: &str, black: &[&str]) {
    let Some(data) = load(set) else {
        return;
    };
    let mut engine = machines::engine(set, &data).expect("machine");
    engine.set_option(
        "Level",
        match set {
            "compan3" => "2",
            "feagv6" | "feagv6_oc" | "feagv7a_oc" | "feagv7c_oc" | "feagv9" | "feagv9_oc" => "a1",
            "sdiamond" | "ssapphire" => "b2",
            s if femtochess_retro::leonardo::Module::of_set(s).is_some() => "e1",
            "sjunior" | "sroyal" | "granada" | "supra" => "c1",
            "tmate" => "4",
            "ch3008" => "a2",
            "prisma" => "a3",
            "kblitz" | "kblitza" => "a4",
            "chessac" => "63",
            "slegend" | "kchal" => "6",
            _ => "1",
        },
    );
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let limits = Limits {
        movetime: Some(std::time::Duration::from_secs(5)),
        ..Limits::default()
    };
    for (i, token) in white.split_whitespace().enumerate() {
        let mv = UciMove::from_ascii(token.as_bytes())
            .expect("UCI")
            .to_move(&position)
            .unwrap_or_else(|_| panic!("{set}: illegal {token}"));
        position.play_unchecked(mv);
        history.push(position.clone());
        let reply = engine
            .go(&position, &history, &limits)
            .unwrap_or_else(|| panic!("{set}: no reply to {token}"))
            .best;
        assert!(position.is_legal(reply), "{set}: {reply:?}");
        if !black.is_empty() {
            assert_eq!(
                UciMove::from_standard(reply).to_string(),
                black[i],
                "{set} after {token}"
            );
        }
        position.play_unchecked(reply);
        history.push(position.clone());
    }
}

/// The Analyst B on Galileo can answer e4 but stalls when asked to open.
/// Exercise the installed host through the game interface, including a reply.
#[test]
fn osa_analyst_b_opens_as_white_on_renaissance() {
    let set = "osa_analystb";
    let Some(data) = load(set) else { return };
    let mut engine = machines::engine(set, &data).expect("Analyst B");
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let limits = Limits::default();
    let first = engine
        .go(&position, &history, &limits)
        .expect("first move")
        .best;
    assert!(position.is_legal(first));
    position.play_unchecked(first);
    history.push(position.clone());
    let reply = UciMove::from_ascii(b"e7e5")
        .expect("UCI")
        .to_move(&position)
        .expect("legal");
    position.play_unchecked(reply);
    history.push(position.clone());
    let next = engine
        .go(&position, &history, &limits)
        .expect("second move")
        .best;
    assert!(position.is_legal(next));
}

#[test]
fn osa_follows_castling_en_passant_and_each_promotion_piece() {
    for set in [
        "osa_maestroa",
        "osa_maestro",
        "osa_analystb",
        "osa_analystc1",
        "osa_analystc2",
        "osa_analystc3",
        "osa_analystd1",
        "osa_analyst",
        "osa_analystdp",
        "osa_analystdpp",
        "osa_bforce",
    ] {
        line(set, "e2e4 g1f3 f1c4 e1g1 a2a3", &[]);
    }
    let ep = "d2d4 d4d5 d5e6 a2a3";
    line("osa_maestroa", ep, &["g8f6", "e7e5", "d7e6", "d8d1"]);
    for set in ["osa_analyst", "osa_maestro"] {
        line(set, ep, &["g8f6", "e7e5", "f7e6", "d7d5"]);
    }
    for piece in ['q', 'r', 'b', 'n'] {
        let moves = format!("e2e3 g2g4 a2a4 a4a5 a5a6 a6b7 b7a8{piece} b2b3");
        let (first, second) = if piece == 'n' {
            ("d1c2", "d8a8")
        } else {
            ("d8a8", "d1c2")
        };
        line(
            "osa_bforce",
            &moves,
            &[
                "e7e5", "d7d5", "g8f6", "c8g4", "g4d1", "b8c6", first, second,
            ],
        );
    }
}

#[test]
fn sparclite_castling_en_passant_and_promotion_choices() {
    for set in ["osa_sparc", "osa_sparc512a"] {
        line(
            set,
            "e2e4 g1f3 f1c4 e1g1 a2a3",
            &["c7c5", "d7d6", "g8f6", "f6e4", "d6d5"],
        );
        line(
            set,
            "e2e4 e4e5 f2f4 e5d6 b1c3",
            &["c7c5", "b8c6", "d7d5", "d8d6", "d6f4"],
        );
        for piece in ['q', 'r', 'b', 'n'] {
            let moves = format!("e2e3 g2g4 a2a4 a4a5 a5a6 a6b7 b7a8{piece} b2b3");
            let (first, second) = if piece == 'n' {
                ("d1c2", "d8a8")
            } else {
                ("d8a8", "d1c2")
            };
            line(
                set,
                &moves,
                &[
                    "e7e5", "d7d5", "b8c6", "g8h6", "c8g4", "g4d1", first, second,
                ],
            );
        }
    }
}

#[test]
fn hmcs400_follows_castling_en_passant_and_promotion() {
    for set in ["sjunior", "sroyal", "granada", "supra"] {
        line(set, "e2e4 g1f3 f1c4 e1g1 a2a3", &[]);
    }
    // Pin the double pawn push and the reply after the capture.
    line(
        "sjunior",
        "e2e3 f2f4 f4f5 f5e6 a2a3",
        &["d7d5", "b8d7", "e7e5", "f7e6", "e6e5"],
    );
    line(
        "sroyal",
        "d2d4 d4d5 d5e6 a2a3",
        &["g8f6", "e7e5", "d7e6", "f6e4"],
    );
    for set in ["granada", "supra"] {
        line(
            set,
            "g2g4 f2f4 f4f5 f5e6 a2a3",
            &["b8c6", "c6d4", "e7e5", "d7e6", "g8f6"],
        );
    }
    // A queen promotion entered on the keypad, then one read from the LEDs.
    line("sjunior", "e2e3 g2g4 a2a4 a4a5 a5a6 a6b7 b7a8q b2b3", &[]);
    line(
        "supra",
        "g1f3 e2e4 a2a4 a4a5 a5a6 a6b7",
        &["d7d5", "d5e4", "e4f3", "f3g2", "g2h1q", "c8b7"],
    );
}

#[test]
fn hmcs45_to_47_follow_the_board_after_special_moves() {
    for set in ["cpchess2", "electrio", "mk12", "pchess", "pmicrodx"] {
        line(set, "e2e4 g1f3 f1c4 e1g1 a2a3", &[]);
    }
    line(
        "mk12",
        "d2d4 d4d5 d5e6 a2a3",
        &["g8f6", "e7e5", "f7e6", "d7d5"],
    );
    line("cpchess2", "e2e4 d2d4 d4d5 d5e6 a2a3", &[]);
    line("pmicrodx", "g1f3 c2c4 c4c5 c5d6 a2a3", &[]);
    line("electrio", "e2e3 g2g4 a2a4 a4a5 a5a6 a6b7 b7a8q b2b3", &[]);
    line("mk12", "b2b3 d2d4 a2a4 a4a5 a5a6 a6b7 b7c8q d4c5", &[]);
    line("pchess", "g1f3 e2e4 a2a4 a4a5 a5a6 a6b7 b7c8q b2b3", &[]);
    // Black also promotes one move earlier.
    line(
        "pmicrodx",
        "a2a3 g1f3 h2h4 h4h5 h5h6 h6g7 g7f8q b2b3",
        &[
            "e7e5", "b8c6", "e5e4", "e4f3", "f3g2", "g2h1q", "e8f8", "d7d5",
        ],
    );
}

#[test]
fn computachess_ii_selects_the_piece_before_landing() {
    for (piece, target, reply, last) in [
        ("q", "g8", "c5f8", "d1b2"),
        ("r", "g8", "c5f8", "d1b2"),
        ("b", "g7", "c5g1", "d1b2"),
        ("n", "f7", "c5g1", "e8f7"),
    ] {
        line(
            "cpchess2",
            &format!("a2a3 e2e4 h2h4 h4h5 h5h6 h6g7 g7h8{piece} h8{target}"),
            &["e7e5", "g8f6", "f6e4", "f8c5", "e4f2", "f2d1", reply, last],
        );
    }
}

#[test]
fn cxg_and_h8_sensor_boards_follow_special_moves() {
    for set in [
        "scpchess",
        "scpchessa",
        "kblitz",
        "kblitza",
        "prisma",
        "chessac",
        "slegend",
        "kchal",
    ] {
        line(set, "g1f3 g2g3 f1g2 e1g1 a2a3", &[]);
    }
    line("scpchessa", "d2d4 b1c3 c1f4 d1d2 e1c1 a2a3", &[]);
    // The Prisma must also see the pawn come off d5 after e.p.
    line(
        "prisma",
        "e2e4 e4e5 e5d6 a2a3",
        &["e7e6", "d7d5", "f8d6", "g8f6"],
    );
    // The Chess 3008 captures the castling rook and promotes on f1.
    line(
        "ch3008",
        "e2e4 g1f3 f1c4 e1g1 a2a3",
        &["d7d5", "d5e4", "e4f3", "f3g2", "g2f1q"],
    );
}

#[test]
fn both_castlings_and_the_turn_after_them() {
    for set in [
        "strong", "csss", "hmss", "cac", "fscc6", "compan3", "tmate", "miniscco", "cac_z8",
        "cbo_z8",
    ] {
        // Hyper Modern castles too, immediately after White's short castling.
        line(
            set,
            "g1f3 g2g3 f1g2 e1g1 a2a3",
            if set == "hmss" {
                &["g8f6", "g7g6", "f8g7", "e8g8", "d7d6"]
            } else {
                &[]
            },
        );
        line(set, "d2d4 b1c3 c1f4 d1d2 e1c1 a2a3", &[]);
    }
}

#[test]
fn the_fidelity_modules_follow_en_passant_and_promote_with_capture() {
    line(
        "fscc6",
        "c2c4 d2d4 d4d5 d5e6 e1d1",
        &["d7d5", "d5c4", "e7e5", "d8d1", "c8e6"],
    );
    line(
        "cac",
        "e2e4 e4e5 e5d6 a2a3",
        &["c7c5", "d7d5", "e7d6", "b8c6"],
    );
    // The following queen move catches a misread promotion, notably on the CAC.
    line(
        "fscc6",
        "a2a3 e2e4 f2f4 g2g3 b2b3 c2c3 d2d3",
        &["e7e5", "d7d5", "e5f4", "f4g3", "g3h2", "h2g1q", "g1h1"],
    );
    line(
        "cac",
        "a2a3 e2e4 f2f4 g2g3 a1a2 c2c3 d2d3 b2b3",
        &[
            "e7e5", "b8c6", "e5f4", "g8f6", "f4g3", "g3h2", "h2g1q", "g1h1",
        ],
    );
}

const NEVER: fn() -> bool = || false;

/// Enter both sides in the machine's two-player mode. No changes to its memory.
fn enter(machine: &mut impl Hands, moves: &str) -> Chess {
    let mut position = Chess::default();
    for token in moves.split_whitespace() {
        let mv = UciMove::from_ascii(token.as_bytes())
            .expect("UCI")
            .to_move(&position)
            .expect(token);
        machine.play(&position, mv, &NEVER).expect(token);
        position.play_unchecked(mv);
        machine.run(0.7, &NEVER).expect("runs");
    }
    position
}

fn reply(machine: &mut impl Hands, position: &Chess) -> String {
    let shown = machine
        .answer_within(position, 30.0, &NEVER)
        .expect("a reply");
    assert!(position.is_legal(shown.m));
    UciMove::from_standard(shown.m).to_string()
}

const EP: &str = "e2e4 a7a6 e4e5 d7d5 e5d6";
const RACE: &str = "a2a4 h7h5 a4a5 h5h4 a5a6 h4h3 a6b7 h3g2";

#[test]
fn the_clones_play_on_after_en_passant_and_each_promotion() {
    use turbo16k::{Key, Machine, Model};
    for model in [Model::Companion3, Model::TeamMate] {
        let Some(data) = load(model.set()) else {
            continue;
        };
        let mut start = Machine::new(model, &data);
        start.run(model.waking(), &NEVER).expect("runs");
        start.go();
        start.run(1.0, &NEVER).expect("runs");
        start
            .press(Key::MultiMove, 1.0, &NEVER)
            .expect("multi move");
        let play = |moves: &str| {
            let mut board = start.clone();
            let position = enter(&mut board, moves);
            board.press(Key::MultiMove, 1.0, &NEVER).expect("auto");
            board.press(Key::Play, 1.0, &NEVER).expect("play");
            reply(&mut board, &position)
        };
        assert_eq!(play(EP), "e7d6");
        // Move the new piece. A knight checks on c7, forcing the king to
        // move instead of the black pawn promoting with capture.
        for (promotion, to, expected) in [
            ("q", "a7", "g2h1q"),
            ("r", "a7", "g2h1q"),
            ("b", "b7", "g2f1q"),
            ("n", "c7", "e8e7"),
        ] {
            let moves = format!("{RACE} b7a8{promotion} e7e6 a8{to}");
            assert_eq!(play(&moves), expected, "{model:?}: {moves}");
        }
    }
}

#[test]
fn sensor_chess_cartridges_follow_en_passant_and_promotions() {
    use scisys::{Key, Machine, Model};
    for model in [Model::Strong, Model::Classical, Model::HyperModern] {
        let Some(data) = load(model.set()) else {
            continue;
        };
        let mut start = Machine::new(model, &data);
        start.run(model.waking(), &NEVER).expect("runs");
        start
            .press(Key::PlayerPlayer, 1.0, &NEVER)
            .expect("two players");
        for (moves, expected) in [
            (EP.to_string(), "e7d6"),
            (format!("{RACE} b7a8q e7e6 a8a7"), "g2h1q"),
        ] {
            let mut board = start.clone();
            let position = enter(&mut board, &moves);
            board
                .press(Key::PlayerComputer, 1.0, &NEVER)
                .expect("one player");
            board.press(Key::Move, 1.0, &NEVER).expect("move");
            assert_eq!(reply(&mut board, &position), expected, "{model:?}");
        }
    }
}

/// A queen-only adapter must stop before it enters the wrong piece, even
/// when that queen and the requested rook or bishop could make the same move.
#[test]
fn unsupported_underpromotions_do_not_change_the_board() {
    let position = RACE
        .split_whitespace()
        .fold(Chess::default(), |mut p, token| {
            let mv = UciMove::from_ascii(token.as_bytes())
                .expect("UCI")
                .to_move(&p)
                .expect(token);
            p.play_unchecked(mv);
            p
        });
    fn check(board: &mut impl Hands, position: &Chess) {
        let before = board.seconds();
        for token in ["b7a8r", "b7a8b", "b7a8n"] {
            let mv = UciMove::from_ascii(token.as_bytes())
                .expect("UCI")
                .to_move(position)
                .expect(token);
            assert!(board.play(position, mv, &NEVER).is_err());
            assert_eq!(board.seconds(), before);
        }
    }
    for model in [
        scisys::Model::Strong,
        scisys::Model::Classical,
        scisys::Model::HyperModern,
    ] {
        check(&mut scisys::Machine::new(model, &[]), &position);
    }
    for model in [
        sensory48::Model::Advanced,
        sensory48::Model::AdvancedZ8,
        sensory48::Model::Sc6,
    ] {
        check(&mut sensory48::Machine::new(model, &[]), &position);
    }
}

#[test]
fn star_diamond_answers_uncommon_openings() {
    line("sdiamond", "b1a3 d2d4", &["d7d5", "e7e6"]);
    line("sdiamond", "g2g4", &["d7d5"]);
}

#[test]
fn star_diamond_follows_castling() {
    line(
        "sdiamond",
        "e2e4 g1f3 f1c4 e1g1 a2a3",
        &["c7c6", "d7d5", "d5c4", "c8g4", "b8d7"],
    );
}

#[test]
fn elite_2325_clock_changes_the_reply_after_na3_e6_d4() {
    // Both V6 profiles use the same ROMs and 512 KiB of hash RAM.
    line("feagv6", "b1a3 d2d4", &["e7e6", "d7d5"]);
    for set in ["feagv6_oc", "feagv7a_oc", "feagv7c_oc"] {
        line(set, "b1a3 d2d4", &["e7e6", "f8a3"]);
    }
}

#[test]
fn elite_v9_clock_changes_the_reply_to_e4() {
    // Both profiles load the same pair of chips from feagv7.zip.
    line("feagv9", "e2e4", &["e7e5"]);
    line("feagv9_oc", "e2e4", &["e7e6"]);
}

#[test]
fn star_sapphire_plays_from_the_touchscreen() {
    line("ssapphire", "e2e4 g1f3", &["e7e5", "b8c6"]);
    line("ssapphire", "b1a3 d2d4", &["d7d5", "e7e6"]);
    line("ssapphire", "g2g4", &["d7d5"]);
}

#[test]
fn star_sapphire_follows_the_corep4x_game() {
    // Keep the CPU and panel running between replies, including the captures
    // on f3, a5, c1, d5 and c6. The opening tests start a fresh machine.
    line(
        "ssapphire",
        "b1a3 g1f3 b2b3 c2c3 d2d3 e2e3 g2g3 h2h3 b3b4 e1e2 f2f3 b4a5 c3c4 c4d5 d5c6",
        &[
            "d7d5", "g8f6", "e7e6", "f8d6", "b8d7", "c7c6", "d7e5", "d8e7", "e5f3", "f3e5", "a7a5",
            "d6a3", "a3c1", "f6h5", "h5g3",
        ],
    );
}

#[test]
fn final_chesscard_replies_and_resumes_after_takeback() {
    for set in ["fcc20", "fcc36", "fcc10", "fcc15"] {
        let Some(data) = load(set) else { continue };
        let mut engine = machines::engine(set, &data).expect(set);
        let start = Chess::default();
        let stopped = Limits::default();
        stopped.stop.stop();
        assert!(engine.go(&start, &[], &stopped).is_none());
        let limits = Limits::default();
        let first = engine.go(&start, &[], &limits).expect(set).best;
        assert!(start.is_legal(first));
        engine.new_game();
        let mut history = vec![start.clone()];
        let mut position = start.clone();
        let replies = if set == "fcc15" {
            ["d7d5", "d5e4"]
        } else {
            ["e7e5", "b8c6"]
        };
        for (played, expected) in ["e2e4", "g1f3"].into_iter().zip(replies) {
            let m = played
                .parse::<UciMove>()
                .expect("UCI")
                .to_move(&position)
                .expect("legal move");
            position.play_unchecked(m);
            history.push(position.clone());
            let reply = engine.go(&position, &history, &limits).expect(set).best;
            assert_eq!(UciMove::from_standard(reply).to_string(), expected, "{set}");
            position.play_unchecked(reply);
            history.push(position.clone());
        }
        history.truncate(3);
        position = history[2].clone();
        let m = "d2d4"
            .parse::<UciMove>()
            .expect("UCI")
            .to_move(&position)
            .expect("legal move");
        position.play_unchecked(m);
        let reply = engine.go(&position, &history, &limits).expect(set).best;
        assert!(position.is_legal(reply));
    }
}
