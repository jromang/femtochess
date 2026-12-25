//! The Chesster and the Kishon Chesster.

use crate::support::keyed::{NEVER, player_move, uci};
use crate::support::play::{game, plays_on, takeback};
use crate::support::roms;
use femtochess_retro::chesster::{Chesster, Machine, Model};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Position};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
fn levels(_model: Model) -> &'static [&'static str] {
    &["a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8"]
}

#[test]
#[ignore = "needs the ROMs"]
fn the_machines_play_games() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let start = std::time::Instant::now();
        let (_, moves) = game(&mut Chesster::new(model, &set, levels(model)[0]), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Chesster::new(model, &set, levels(model)[0]), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: Level shows its square afterwards.
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let mut fresh = Machine::new(model, &set);
        fresh.new_game(&NEVER).expect("runs");
        for &level in levels(model) {
            let mut m = fresh.clone();
            m.set_level(level, &NEVER).expect("runs");
            let shown = m.shown_level(&NEVER).expect("runs");
            eprintln!("{model:?} level {level} → {shown:?}");
            let square: shakmaty::Square = level.parse().expect("a square");
            assert_eq!(shown, Some(square), "{model:?}");
        }
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let set = roms::load(Model::Chesster.set());
    let mut machine = Chesster::new(Model::Chesster, &set, levels(Model::Chesster)[0]);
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
    for model in [Model::Chesster, Model::Kishon] {
        let set = roms::load(model.set());
        let mut machine = Chesster::new(model, &set, levels(model)[0]);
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
fn the_machines_promotion_is_played_chesster() {
    let set = roms::load(Model::Chesster.set());
    let game = "a2a3 g8f6 e2e3 b8c6 d2d4 d7d5 f2f4 c8f5 b1d2 e7e6 h2h4 f8d6 g2g4 f6g4 d2c4 d5c4 f1d3 c4d3 a3a4 d3c2 e1e2 c2d1q";
    plays_on(&mut Chesster::new(Model::Chesster, &set, "a1"), false, game);
}
