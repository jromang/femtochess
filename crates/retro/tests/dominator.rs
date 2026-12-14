//! CXG's Sphinx Galaxy, Dominator and Commander with the user's ROMs: `$FEMTOCHESS_ROMS`, else
//! the simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests
//! say so and pass.

use femtochess_retro::dominator::{Key, Machine, Model, Sphinx};
use femtochess_retro::rom;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, File, Move, Position, Rank, Square};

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

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0): the square pressed
/// after Level, quickest first.
fn levels(model: Model) -> [&'static str; 10] {
    if model == Model::GalaxyV103 {
        ["a2", "a3", "a4", "a6", "a8", "c1", "c2", "c3", "c4", "b1"]
    } else {
        ["a2", "a3", "a5", "a6", "a8", "d1", "d2", "d3", "d4", "c1"]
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
fn game(machine: &mut Sphinx, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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

/// Every model plays both sides, at its quickest level (5 s a move, 10 s on the Galaxy 1.03).
#[test]
fn every_model_plays() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let quickest = levels(model)[0];
        let (_, moves) = game(&mut Sphinx::new(model, &set, quickest), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Sphinx::new(model, &set, quickest), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// The square lit after Level: the level's.
fn shown_level(m: &mut Machine) -> Vec<Square> {
    m.leds();
    m.run(1.0, &NEVER).expect("runs");
    let leds = m.leds();
    let galaxy = m.model().galaxy();
    let mut lit = Vec::new();
    for r in 0..8usize {
        for f in 0..8usize {
            let on = if galaxy {
                leds.duty(f, 4) > 0.03 && leds.duty(r, 5) > 0.03
            } else {
                leds.duty(r, f) > 0.03
            };
            if on {
                lit.push(Square::from_coords(
                    File::new(f as u32),
                    Rank::new(r as u32),
                ));
            }
        }
    }
    lit
}

/// Every level of the table is taken: Level then lights its square.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let fresh = Machine::new(model, &set);
        for level in levels(model) {
            let mut m = fresh.clone();
            m.run(1.0, &NEVER).expect("runs");
            m.set_level(level, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            m.press(Key::Level, 0.5, &NEVER).expect("runs");
            let shown = shown_level(&mut m);
            let square = Square::from_ascii(level.as_bytes()).expect("a square");
            assert_eq!(shown, [square], "{model:?} level {level}");
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Dominator, Model::Galaxy, Model::Commander] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Sphinx::new(model, &set, "a2");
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

/// Plays the game `moves` (UCI) with the machine as White: its moves must be the game's, and
/// its last one is returned; then it answers one more move, as the game goes on.
fn replay(machine: &mut Sphinx, moves: &str) -> Move {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let moves: Vec<&str> = moves.split_whitespace().collect();
    for (ply, &expected) in moves.iter().enumerate() {
        let m = if ply % 2 == 0 {
            let m = machine
                .find(&position, &history, &NEVER)
                .unwrap_or_else(|| panic!("the machine's move at ply {ply}"));
            assert_eq!(uci(m), expected, "ply {ply}");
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
    let last = machine
        .find(&position, &history, &NEVER)
        .expect("the machine's last move");
    position.play_unchecked(last);
    history.push(position.clone());
    if !position.is_game_over() {
        let reply = player_move(&position, 0);
        position.play_unchecked(reply);
        history.push(position.clone());
        let next = machine
            .find(&position, &history, &NEVER)
            .expect("a move after the promotion");
        assert!(position.is_legal(next));
    }
    last
}

/// The machine's own promotion, its piece read on its status LEDs, the square pressed once
/// more (Ronco's interfaces); the game goes on.
#[test]
fn the_machines_promotion_is_read() {
    let games = [
        // Found with `examples/promotion_search.rs` (sdtor white a1, seed 8).
        (
            Model::Dominator,
            "d2d4 b8a6 e2e4 f7f5 f1a6 g8f6 a6c4 a7a6 e4e5 f6g8 c4g8 a8a7 g8c4 d7d5 e5d6 c7c6 \
             d6e7 c8e6",
            "e7d8q",
        ),
        // Found with `examples/promotion_search.rs` (sgalaxy white a1, seed 4).
        (
            Model::Galaxy,
            "g1f3 c7c5 g2g3 c5c4 f1g2 d8b6 b1c3 b6a5 e2e4 a5a4 c3a4 d7d5 e4d5 g8f6 f3e5 c8d7 \
             a4c3 e7e6 d5e6 f8c5 g2b7 d7b5 b7a8 b8d7 e6d7 e8f8",
            "d7d8q",
        ),
        (
            Model::Commander,
            "c2c4 f7f6 d2d4 d7d6 e2e4 c8d7 g1f3 f6f5 f1d3 d7c6 d4d5 c6b5 c4b5 c7c6 b5c6 d8c8 \
             c6b7 a7a5",
            "b7c8q",
        ),
    ];
    for (model, game, promotion) in games {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let last = replay(&mut Sphinx::new(model, &set, "a1"), game);
        assert_eq!(uci(last), promotion, "{model:?}");
    }
}

/// The machine's speed: machine seconds per host second, thinking at 5 s a move.
#[test]
fn speed() {
    for model in [Model::Dominator, Model::Galaxy, Model::Commander] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Machine::new(model, &set);
        let start = std::time::Instant::now();
        machine.run(1.0, &NEVER).expect("runs");
        machine.press(Key::Move, 0.5, &NEVER).expect("runs");
        machine.run(60.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        eprintln!(
            "{model:?}: {:.0} machine seconds in {host:.2} s: {:.1}× real time",
            machine.seconds(),
            machine.seconds() / host
        );
    }
}
