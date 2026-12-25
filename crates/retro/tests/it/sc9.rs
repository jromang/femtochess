//! The Sensory 9 and the Playmatic S.

use crate::support::keyed::{NEVER, player_move, uci};
use crate::support::play::{game, plays_on, takeback};
use crate::support::roms;
use femtochess_retro::sc9::{Machine, Model, Sensory9};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Position};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
fn levels(_model: Model) -> &'static [&'static str] {
    &["1", "2", "3", "4", "5", "6", "7", "8"]
}

#[test]
#[ignore = "needs the ROMs"]
fn the_machines_play_games() {
    for model in Model::ALL {
        let set = roms::load(model.set());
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
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    for model in Model::ALL {
        let set = roms::load(model.set());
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
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let set = roms::load(Model::Sensory9.set());
    let mut machine = Sensory9::new(Model::Sensory9, &set, levels(Model::Sensory9)[0]);
    takeback(&mut machine);
}

/// The player castles on the king's side early (and the machine often does too): the machine
/// follows both, and the game goes on.
#[test]
#[ignore = "needs the ROMs"]
fn castlings_are_followed() {
    const OURS: [&str; 8] = [
        "g1f3", "g2g3", "f1g2", "e1g1", "d2d3", "b1d2", "c2c3", "d1c2",
    ];
    for model in [Model::Sensory9, Model::PlaymaticS] {
        let set = roms::load(model.set());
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

/// The machine's own promotion is made on its board, and the game goes on: a game found by
/// `examples/promotion_search.rs`.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_promotion_is_played_sensory9() {
    let set = roms::load(Model::Sensory9.set());
    let game = "g2g3 g7g6 c2c4 d7d5 d2d3 f8g7 b2b3 g7a1 g1h3 a1g7 h3g5 h7h6 c1d2 h6g5 h1g1 c8h3 \
                d2a5 d5c4 g3g4 h3f1 a5b6 a7b6 d1c2 c4d3 c2c3 g7c3 e1d1 d3e2 d1c2 a8a2 c2c3 e2e1q";
    plays_on(&mut Sensory9::new(Model::Sensory9, &set, "1"), false, game);
}
