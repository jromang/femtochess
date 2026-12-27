//! A complete move of a travelling magnet must put all the pieces back down.

use crate::support::keyed::{NEVER, uci};
use crate::support::play::{castle, takeback};
use crate::support::roms;
use femtochess_retro::follow::{Clocked, Hands};
use femtochess_retro::machines;
use femtochess_retro::machines::motorised::{Machine, Model};
use femtochess_retro::opponent::Program;
use shakmaty::{Chess, Position, uci::UciMove};

fn opening(model: Model, first: Option<&str>) {
    let set = roms::load(model.set());
    let mut machine = Machine::new(model, &set);
    machine.begin((), &NEVER).expect("calibration must finish");
    let mut position = Chess::default();
    if let Some(text) = first {
        let m = UciMove::from_ascii(text.as_bytes())
            .expect("opening move in UCI")
            .to_move(&position)
            .expect("legal opening");
        machine
            .play(&position, m, &NEVER)
            .expect("press the two squares");
        position.play_unchecked(m);
    } else {
        machine.go(&NEVER).expect("ask the machine to play White");
    }
    let start = machine.seconds();
    let shown = machine
        .answer_within(&position, 75.0, &NEVER)
        .unwrap_or_else(|e| {
            panic!(
                "{model:?} {first:?} after {start:.2}: {e:?} {:?}",
                machine.board()
            )
        });
    eprintln!("{model:?} {first:?} {} at {:.2} s", uci(shown.m), shown.at);
    assert!(position.is_legal(shown.m));
    position.play_unchecked(shown.m);
    assert_eq!(machine.board(), position.board());
}

macro_rules! openings {
    ($name:ident, $model:ident) => {
        #[test]
        #[ignore = "needs the ROMs"]
        fn $name() {
            for first in [Some("b1a3"), Some("g2g4"), None] {
                opening(Model::$model, first);
            }
        }
    };
}

openings!(grand_master, Grand);
openings!(phantom, Phantom);
openings!(chesster_phantom, Chesster);
openings!(mirage, Mirage);

#[test]
#[ignore = "needs the ROMs"]
fn play_on_after_castling() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let mut engine = machines::engine(&set).expect("a motorised machine plays chess");
        castle(engine.as_mut(), model.set());
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn take_back_a_pair_of_moves() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let mut engine = machines::engine(&set).expect("a motorised machine plays chess");
        takeback(engine.as_mut());
    }
}
