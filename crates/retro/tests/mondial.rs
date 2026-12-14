//! The Mephisto pressure-board machines (Mondial, Mondial II, Super Mondial, Super Mondial II,
//! Mega IV, Modena) with the user's ROMs: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so and pass.

use femtochess_retro::mondial::{Machine, Model, Mondial};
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
        Model::Mondial | Model::Mondial2 => &["1", "2", "3", "4", "5", "6", "7"],
        Model::Smondial2 => &["a1", "a2", "a3", "a4", "a5", "c1", "c3", "c4", "c6", "b2"],
        Model::Mega4 | Model::Mega4a => {
            &["a1", "a2", "a3", "a4", "a5", "c1", "c2", "c3", "c6", "b2"]
        }
        Model::Modena | Model::ModenaA | Model::ModenaB => &[
            "a2", "a3", "a4", "a5", "a7", "b2", "b3", "b4", "b6", "c1", "c5",
        ],
        _ => &["c1", "c2", "c3", "c4", "c5", "a2", "a3", "a4", "a6", "b5"],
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

fn game(machine: &mut Mondial, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
        let (_, moves) = game(&mut Mondial::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Mondial::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// LEV shows the level set: as many rank LEDs (Mondial, Mondial II), or its square.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut fresh = Machine::new(model, &set);
        fresh.run(6.0, &NEVER).expect("runs");
        for &text in levels(model) {
            let level = model.level(text).expect("a level");
            let mut m = fresh.clone();
            m.set_level(level, &NEVER).expect("runs");
            m.run(0.5, &NEVER).expect("runs");
            let shown = m.shown_level(&NEVER).expect("runs");
            eprintln!("{model:?} {text:3} → {shown:?}");
            assert_eq!(shown, Some(level), "{model:?} {text}");
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Mondial2, Model::Smondial] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Mondial::new(model, &set, levels(model)[0]);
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

/// Plays the game `moves` (UCI) with the machine as White, its moves the game's: its next one
/// is returned, once the game has gone on one more move after it.
fn replay(machine: &mut Mondial, moves: &str) -> Move {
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
    let last = machine
        .find(&position, &history, &NEVER)
        .expect("the machine's last move");
    // The game goes on (#141), unless the move ended it: a move of the player's, and the
    // machine's answer.
    position.play_unchecked(last);
    history.push(position.clone());
    if position.is_game_over() {
        return last;
    }
    let ours = player_move(&position, history.len());
    position.play_unchecked(ours);
    history.push(position.clone());
    let next = machine
        .find(&position, &history, &NEVER)
        .expect("the machine's move after its last one");
    assert!(position.is_legal(next), "{}", uci(next));
    last
}

/// The machine's own promotion, against a player who gives his pieces away
/// ([`find_a_promotion`]): read on the status LEDs (Mondial II) or a display, on a board turned
/// round (Super Mondial) or not.
#[test]
fn the_machines_promotion_is_played() {
    let games = [
        // Found with `examples/promotion_search.rs` (mondial2 white 1, seed 2).
        (
            Model::Mondial2,
            "d2d4 a7a5 e2e4 g7g5 c1g5 b7b5 f1b5 a5a4 g1f3 f8h6 g5h6 g8f6 h6g7 c8a6 b5a6 d7d6 \
             a6b5 b8c6 b5c6 d8d7 c6d7 e8d8 d7c6 f6d7 g7h8 a8a5 e1g1 e7e5 d4e5 f7f5 e4f5 d7f8 \
             e5d6 d8c8 d1e1 f8e6 d6d7 c8b8 e1a5 e6f8",
            "d7d8q",
        ),
        (
            Model::Smondial2,
            "e2e4 d7d5 e4d5 b8c6 d5c6 c8h3 c6b7 a8c8 g1h3 c8a8 f1b5 d8d7",
            "b7a8q",
        ),
        (
            Model::Smondial,
            "d2d4 c7c5 d4d5 b8c6 d5c6 g8h6 c1h6 d7d5 c6b7 c8h3 g1h3 a8c8",
            "b7c8q",
        ),
        (
            Model::Mega4,
            "c2c4 b7b5 c4b5 b8a6 b5a6 c8b7 a6b7 a8c8",
            "b7c8q",
        ),
        // Found with `examples/promotion_search.rs` (modena white a2, seed 10).
        (
            Model::Modena,
            "d2d4 d7d6 c2c4 c8h3 g1h3 e7e5 d4e5 d8g5 c1g5 b8a6 e5d6 a6c5 d6c7 b7b5 d1d8 a8d8",
            "c7d8q",
        ),
    ];
    for (model, game, promotion) in games {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let last = replay(&mut Mondial::new(model, &set, levels(model)[0]), game);
        assert_eq!(uci(last), promotion, "{model:?}");
    }
}

/// A player who gives his pieces away: a move onto a square the machine attacks, never a
/// capture.
fn giving_move(position: &Chess) -> Move {
    let them = position.turn().other();
    let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
    moves.sort_by_key(|m| uci(*m));
    let score = |m: &Move| {
        let attackers = position
            .board()
            .attacks_to(m.to(), them, position.board().occupied());
        let attacked = !attackers.is_empty();
        // Fed to a pawn, which then marches on (without a check that would stop the feeding).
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
        .unwrap_or(Model::Mondial2);
    let Some(set) = set_of(model) else {
        return;
    };
    let mut machine = Mondial::new(model, &set, levels(model)[0]);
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
