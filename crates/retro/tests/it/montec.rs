//! The Mephisto Monte Carlo and Monte Carlo IV.

use crate::support::keyed::{NEVER, uci};
use crate::support::play::{game, last_move, takeback};
use crate::support::roms;
use femtochess_retro::follow::Clocked;
use femtochess_retro::montec::{Machine, Model, MonteCarlo};
use shakmaty::{Chess, Color, Move, Position};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::MonteCarlo | Model::MonteCarloA => {
            &["c1", "c2", "c3", "c4", "c5", "a2", "a3", "a4", "a6", "b5"]
        }
        _ => &["a1", "a2", "a3", "a4", "a5", "c1", "c3", "c4", "c6", "b2"],
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn the_machines_play_games() {
    for model in Model::ALL {
        let set = roms::load(model.set());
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
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    for model in Model::ALL {
        let set = roms::load(model.set());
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
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let set = roms::load(Model::MonteCarlo.set());
    let mut machine = MonteCarlo::new(Model::MonteCarlo, &set, "c1");
    takeback(&mut machine);
}

/// The machine's own promotion, against a player who gives his pieces away
/// ([`find_a_promotion`]): on a board turned round (Monte Carlo) and not (Monte Carlo IV).
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_promotion_is_played() {
    let games = [
        (
            Model::MonteCarlo,
            "c2c4 b7b5 c4b5 b8a6 b5a6 c8b7 a6b7 a8c8",
            "b7c8q",
        ),
        (
            Model::MonteCarlo4,
            "d2d4 c7c5 d4d5 b8c6 d5c6 g8h6 c1h6 d7d5 c6b7 c8h3",
            "b7a8q",
        ),
    ];
    for (model, game, promotion) in games {
        let set = roms::load(model.set());
        let last = last_move(
            &mut MonteCarlo::new(model, &set, levels(model)[0]),
            true,
            game,
        );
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
fn measure_find_a_promotion() {
    let model = std::env::var("MODEL")
        .ok()
        .and_then(|s| Model::of_set(&s))
        .unwrap_or(Model::MonteCarlo);
    let set = roms::load(model.set());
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
