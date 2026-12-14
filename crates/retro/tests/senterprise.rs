//! Kaare Danielsen's Super Enterprise (CXG models 210 and 210.C) with the user's ROMs:
//! `$FEMTOCHESS_ROMS`, else the simulator's card (`~/.local/share/femtochess/sd/engines/retro`).
//! Without them the tests say so and pass.

use femtochess_retro::rom;
use femtochess_retro::senterprise::{self, Key, Machine, Model, SuperEnterprise};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position, Square};

fn set_of(model: Model) -> Option<Vec<u8>> {
    let dir = std::env::var_os("FEMTOCHESS_ROMS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
            })
        })?;
    let set = model.set();
    rom::load_set(&std::fs::read(dir.join(format!("{set}.zip"))).ok()?, set)
}

const NEVER: fn() -> bool = || false;

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
const LEVELS: [&str; 10] = ["a2", "a4", "a7", "b1", "c1", "c2", "c3", "c5", "c6", "b3"];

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
fn game(
    machine: &mut SuperEnterprise,
    machine_white: bool,
    plies: usize,
) -> (Vec<Chess>, Vec<String>) {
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
        let (_, moves) = game(&mut SuperEnterprise::new(model, &set, LEVELS[0]), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut SuperEnterprise::new(model, &set, LEVELS[0]), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: Level then shows its square on the LEDs.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut fresh = Machine::new(model, &set);
        fresh.run(senterprise::WAKING, &NEVER).expect("runs");
        for level in LEVELS {
            let mut m = fresh.clone();
            m.set_level(level, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            m.press(Key::Level, 0.5, &NEVER).expect("runs");
            m.leds();
            m.run(0.5, &NEVER).expect("runs");
            let shown = m.shown_square().map(|s| s.to_string());
            assert_eq!(shown.as_deref(), Some(level), "{model:?}");
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = SuperEnterprise::new(model, &set, LEVELS[0]);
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

/// The game up to the machine's promotion (its moves as it plays them at its quickest level),
/// the player offering pawns that lead a white pawn to the last rank; the promotion: the 210.C
/// takes a queen and makes a rook.
fn promotion_game(model: Model) -> (&'static str, &'static str) {
    match model {
        Model::SuperEnterprise => (
            "f2f4 e7e5 e2e4 d7d5 g1f3 f7f5 e4d5 c7c6 f4e5 b8d7 d5c6 d7c5 c6b7 c5e4",
            "b7a8q",
        ),
        Model::SuperEnterpriseC => (
            "c2c4 b7b5 c4b5 a7a6 e2e4 c7c6 b5c6 d7d5 d1a4 f7f5 c6c7 c8d7",
            "c7d8r",
        ),
    }
}

/// The machine's own promotion, its piece read on its status LEDs; the game goes on.
#[test]
fn the_machines_promotion_is_read() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = SuperEnterprise::new(model, &set, LEVELS[0]);
        let (game, promotion) = promotion_game(model);
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        for (ply, expected) in game.split_whitespace().enumerate() {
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
        let m = machine
            .find(&position, &history, &NEVER)
            .expect("the machine's promotion");
        assert_eq!(uci(m), promotion, "{model:?}");
        position.play_unchecked(m);
        history.push(position.clone());
        let reply = player_move(&position, 0);
        position.play_unchecked(reply);
        history.push(position.clone());
        let next = machine
            .find(&position, &history, &NEVER)
            .unwrap_or_else(|| panic!("{model:?}: a move after the promotion"));
        assert!(position.is_legal(next));
    }
}

/// The machine's speed: machine seconds per host second while it thinks (a minute a move).
#[test]
fn speed() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Machine::new(model, &set);
        machine.run(senterprise::WAKING, &NEVER).expect("runs");
        machine.set_level("b1", &NEVER).expect("runs");
        machine.run(0.5, &NEVER).expect("runs");
        machine.press_square(Square::H2, 1.0, &NEVER).expect("runs");
        machine.run(0.5, &NEVER).expect("runs");
        machine.press_square(Square::H4, 1.0, &NEVER).expect("runs");
        let (start, seconds) = (std::time::Instant::now(), machine.seconds());
        machine.run(40.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        let thought = machine.seconds() - seconds;
        eprintln!(
            "{model:?}: {thought:.0} machine seconds in {host:.2} s: {:.1}× real time",
            thought / host
        );
    }
}
