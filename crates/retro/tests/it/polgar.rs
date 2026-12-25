//! The Mephisto machines with the two-line LCD (Schröder's Polgar, Academy, Milano, Nigel Short).

use crate::support::keyed::{NEVER, uci};
use crate::support::play::{game, last_move, takeback};
use crate::support::roms;
use femtochess_retro::follow::Clocked;
use femtochess_retro::polgar::{Key, Level, Machine, Model, Polgar};
use shakmaty::{Chess, Color, Move, Position};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
const LEVELS: [&str; 10] = [
    "NORMAL 0:05",
    "NORMAL 0:10",
    "NORMAL 0:30",
    "NORMAL 1:00",
    "NORMAL 5:00",
    "BLITZ 0:05 0:05",
    "BLITZ 0:10 0:10",
    "BLITZ 0:15 0:15",
    "BLITZ 0:30 0:30",
    "TOUR 40 IN 1:30",
];

#[test]
#[ignore = "needs the ROMs"]
fn the_machines_play_games() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let start = std::time::Instant::now();
        let (_, moves) = game(&mut Polgar::new(model, &set, LEVELS[0]), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Polgar::new(model, &set, LEVELS[0]), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// The digits of a text.
fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let fresh = Machine::new(model, &set);
        for text in LEVELS {
            let level = Level::parse(text).expect("a level");
            let mut m = fresh.clone();
            m.run(2.0, &NEVER).expect("runs");
            m.set_level(&level, &NEVER).expect("runs");
            // LEV shows the level set.
            m.press(Key::Queen, 0.5, &NEVER).expect("runs");
            m.run(0.5, &NEVER).expect("runs");
            let shown = m.lcd_text(1);
            eprintln!("{model:?} {text:16} → {shown}");
            assert_eq!(digits(&shown), digits(text), "{model:?} {text}: {shown}");
        }
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Polgar, Model::Milano, Model::NigelShort20] {
        let set = roms::load(model.set());
        let mut machine = Polgar::new(model, &set, LEVELS[0]);
        takeback(&mut machine);
    }
}

/// The machine's own promotion, against a player who gives his pieces away
/// ([`find_a_promotion`]): on the magnet board (Polgar) and on the pressure board (Milano).
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_promotion_is_played() {
    let games = [
        (
            Model::Polgar,
            "d2d4 g8h6 e2e4 b8a6 c1h6 a6c5 d4c5 a7a6 h6e3 b7b5 a2a4 d7d5 a4b5 c8f5 e4f5 d8d6 \
             c5d6 a8a7 d6d7 e8d8 e3a7 a6a5 d1d5 a5a4 a7b8 a4a3 b8c7 d8c7",
            "d7d8q",
        ),
        (
            Model::Milano,
            "e2e4 b8a6 d2d4 a6c5 d4c5 g8h6 c1h6 a7a6 h6f4 b7b5 c5b6 a8a7 b6a7 d7d5",
            "a7a8q",
        ),
    ];
    for (model, game, promotion) in games {
        let set = roms::load(model.set());
        let last = last_move(&mut Polgar::new(model, &set, LEVELS[0]), true, game);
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
        let attacked = !position
            .board()
            .attacks_to(m.to(), them, position.board().occupied())
            .is_empty();
        let piece = !matches!(m.role(), shakmaty::Role::Pawn | shakmaty::Role::King);
        i32::from(attacked) * 10 + i32::from(piece) * 5 - i32::from(m.is_capture()) * 100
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
        .unwrap_or(Model::Polgar);
    let set = roms::load(model.set());
    let mut machine = Polgar::new(model, &set, LEVELS[0]);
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
