//! The Mephisto Monte Carlo and Monte Carlo IV with the user's ROMs: `$FEMTOCHESS_ROMS`, else
//! the simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests
//! say so and pass.

use femtochess_retro::montec::{Machine, Model, MonteCarlo};
use femtochess_retro::rom;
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
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::MonteCarlo | Model::MonteCarloA => {
            &["c1", "c2", "c3", "c4", "c5", "a2", "a3", "a4", "a6", "b5"]
        }
        _ => &["a1", "a2", "a3", "a4", "a5", "c1", "c3", "c4", "c6", "b2"],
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

const NEVER: fn() -> bool = || false;

fn game(machine: &mut MonteCarlo, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
        let first = levels(model)[0];
        let (_, moves) = game(&mut MonteCarlo::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut MonteCarlo::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// LEV shows the level set: its square lit.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut fresh = Machine::new(model, &set);
        fresh.run(2.0, &NEVER).expect("runs");
        for &text in levels(model) {
            let level = model.level(text).expect("a level");
            let mut m = fresh.clone();
            m.set_level(level, &NEVER).expect("runs");
            m.run(0.5, &NEVER).expect("runs");
            let shown = m.shown_level(&NEVER).expect("runs");
            eprintln!("{model:?} {text} → {shown:?}");
            assert_eq!(shown, Some(level), "{model:?} {text}");
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let Some(set) = set_of(Model::MonteCarlo) else {
        eprintln!("no ROM for the Monte Carlo: skipped");
        return;
    };
    let mut machine = MonteCarlo::new(Model::MonteCarlo, &set, "c1");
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

/// Plays the game `moves` (UCI) with the machine as White: its moves must be the game's, and
/// its last one is returned.
fn replay(machine: &mut MonteCarlo, moves: &str) -> Move {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    for (ply, expected) in moves.split_whitespace().enumerate() {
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
    machine
        .find(&position, &history, &NEVER)
        .expect("the machine's last move")
}

/// The machine's own promotion, against a player who gives his pieces away
/// ([`find_a_promotion`]): on a board turned round (Monte Carlo) and not (Monte Carlo IV).
#[test]
fn the_machines_promotion_is_played() {
    let games = [
        (
            Model::MonteCarlo,
            "e2e4 d7d5 e4d5 b8c6 d5c6 c8h3 g1h3 d8d3 f1d3 a7a6 c6b7 a8c8",
            "b7c8q",
        ),
        (
            Model::MonteCarlo4,
            "d2d4 c7c5 d4d5 b8c6 d5c6 g8h6 c1h6 d7d5 c6b7 c8h3",
            "b7a8q",
        ),
    ];
    for (model, game, promotion) in games {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let last = replay(&mut MonteCarlo::new(model, &set, levels(model)[0]), game);
        assert_eq!(uci(last), promotion, "{model:?}");
    }
}

/// A player who gives his pieces away to the machine's pawns (never a check that would stop
/// them), else onto a square it attacks; never a capture.
fn giving_move(position: &Chess) -> Move {
    let them = position.turn().other();
    let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
    moves.sort_by_key(|m| uci(*m));
    let score = |m: &Move| {
        let attackers = position
            .board()
            .attacks_to(m.to(), them, position.board().occupied());
        let attacked = !attackers.is_empty();
        let king = position.board().king_of(position.turn());
        let check = king.is_some_and(|k| shakmaty::attacks::pawn_attacks(them, m.to()).contains(k));
        let to_pawn = !(attackers & position.board().pawns()).is_empty() && !check;
        let piece = !matches!(m.role(), shakmaty::Role::Pawn | shakmaty::Role::King);
        i32::from(to_pawn) * 20 + i32::from(attacked) * 10 + i32::from(piece) * 5
            - i32::from(m.is_capture()) * 100
    };
    let best = moves.iter().map(score).max().unwrap_or(0);
    moves
        .into_iter()
        .find(|m| score(m) == best)
        .expect("a move")
}

/// Plays the machine as White against a giving player until it promotes; prints the game.
#[test]
#[ignore = "finds the games of the promotion tests"]
fn find_a_promotion() {
    let model = std::env::var("MODEL")
        .ok()
        .and_then(|s| Model::of_set(&s))
        .unwrap_or(Model::MonteCarlo);
    let Some(set) = set_of(model) else {
        return;
    };
    let mut machine = MonteCarlo::new(model, &set, levels(model)[0]);
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    for _ in 0..200 {
        if position.is_game_over() {
            break;
        }
        let m = if position.turn() == Color::White {
            machine.find(&position, &history, &NEVER).expect("a move")
        } else {
            giving_move(&position)
        };
        moves.push(uci(m));
        eprintln!("{}", moves.join(" "));
        position.play_unchecked(m);
        history.push(position.clone());
        if m.is_promotion() {
            break;
        }
    }
}
