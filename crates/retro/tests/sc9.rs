//! The Sensory 9 and the Playmatic S with the user's ROMs:
//! `$FEMTOCHESS_ROMS`, else the simulator's card (`~/.local/share/femtochess/sd/engines/retro`).
//! Without them the tests say so and pass.

use femtochess_retro::rom;
use femtochess_retro::sc9::{Machine, Model, Sensory9};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position};

fn set_of(model: Model) -> Option<Vec<u8>> {
    let dir = std::env::var_os("FEMTOCHESS_ROMS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
            })
        })?;
    let zip = std::fs::read(dir.join(format!("{}.zip", model.set()))).ok()?;
    rom::load_set(&zip, model.set())
}

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
fn levels(_model: Model) -> &'static [&'static str] {
    &["1", "2", "3", "4", "5", "6", "7", "8"]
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

const NEVER: fn() -> bool = || false;

fn game(machine: &mut Sensory9, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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

#[test]
fn the_machines_play_games() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let (_, moves) = game(&mut Sensory9::new(model, &set, levels(model)[0]), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Sensory9::new(model, &set, levels(model)[0]), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: LV shows it afterwards (as Ronco's interface reads it).
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut fresh = Machine::new(model, &set);
        fresh.new_game(&NEVER).expect("runs");
        for &level in levels(model) {
            let mut m = fresh.clone();
            let level: u8 = level.parse().expect("a number");
            let shown = m.set_level(level, &NEVER).expect("runs");
            eprintln!("{model:?} level {level:2} → {shown:?}");
            assert_eq!(shown, Some(level), "{model:?}");
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let Some(set) = set_of(Model::Sensory9) else {
        eprintln!("no ROM for Sensory9: skipped");
        return;
    };
    let mut machine = Sensory9::new(Model::Sensory9, &set, levels(Model::Sensory9)[0]);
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

/// The player castles on the king's side early (and the machine often does too): the machine
/// follows both, and the game goes on.
#[test]
fn castlings_are_followed() {
    const OURS: [&str; 8] = [
        "g1f3", "g2g3", "f1g2", "e1g1", "d2d3", "b1d2", "c2c3", "d1c2",
    ];
    for model in [Model::Sensory9, Model::PlaymaticS] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Sensory9::new(model, &set, levels(model)[0]);
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        let mut moves = Vec::new();
        for ply in 0..24 {
            if position.is_game_over() {
                break;
            }
            let m = if position.turn() == Color::Black {
                let m = machine
                    .find(&position, &history, &NEVER)
                    .unwrap_or_else(|| panic!("{model:?}: its move after {}", moves.join(" ")));
                assert!(position.is_legal(m), "{}", uci(m));
                m
            } else {
                OURS.get(ply / 2)
                    .and_then(|u| UciMove::from_ascii(u.as_bytes()).ok())
                    .and_then(|u| u.to_move(&position).ok())
                    .unwrap_or_else(|| player_move(&position, ply))
            };
            moves.push(uci(m));
            position.play_unchecked(m);
            history.push(position.clone());
        }
        eprintln!("{model:?}: {}", moves.join(" "));
        assert!(
            moves.iter().any(|m| m == "e1g1"),
            "{model:?}: the player castled"
        );
    }
}

/// Plays the game `moves` (UCI) with the machine as Black: its moves must be the game's; then
/// one move more of each side, the machine's from the position after its last move.
fn replay(machine: &mut Sensory9, moves: &str) -> Move {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let moves: Vec<&str> = moves.split_whitespace().collect();
    for (ply, &expected) in moves.iter().enumerate() {
        let m = if ply % 2 == 1 {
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
    let ours = player_move(&position, moves.len());
    position.play_unchecked(ours);
    history.push(position.clone());
    let m = machine
        .find(&position, &history, &NEVER)
        .expect("the machine's move after its promotion");
    assert!(position.is_legal(m), "{}", uci(m));
    m
}

/// The machine's own promotion is made on its board, and the game goes on: a game found by
/// `examples/promotion_search.rs`.
#[test]
fn the_machines_promotion_is_played_sensory9() {
    let Some(set) = set_of(Model::Sensory9) else {
        eprintln!("no ROM for Sensory9: skipped");
        return;
    };
    let game = "g2g3 g7g6 c2c4 d7d5 d2d3 f8g7 b2b3 g7a1 g1h3 a1g7 h3g5 h7h6 c1d2 h6g5 h1g1 c8h3 \
                d2a5 d5c4 g3g4 h3f1 a5b6 a7b6 d1c2 c4d3 c2c3 g7c3 e1d1 d3e2 d1c2 a8a2 c2c3 e2e1q";
    replay(&mut Sensory9::new(Model::Sensory9, &set, "1"), game);
}
