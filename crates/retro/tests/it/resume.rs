//! A game cut by a power cut, taken up again on a machine just switched on, a machine of each maker:
//! live, as they are by default, so that its moves depended on when the player made theirs.

use std::sync::Arc;

use femtochess_core::preferences::{default_vintage_level, vintage_levels};
use femtochess_engines::{Engine, Limits};
use femtochess_retro::follow::REAL_TIME;
use femtochess_retro::machines::{
    applied_concepts, cxg, fidelity, gdr, mephisto, novag, other, saitek,
};
use femtochess_retro::models::Catalogued;
use femtochess_retro::opponent::{Opponent, Program};
use femtochess_retro::rom::VerifiedSet;
use shakmaty::{Chess, Color, Position};

use crate::support::keyed::uci;
use crate::support::roms;
use crate::support::wall::Fake;

/// The player's moves before the cut, and the time they took over them (seconds).
const MOVES: usize = 10;
const THINKING: [f64; 5] = [8.0, 14.0, 21.0, 26.0, 32.0];

/// The machine Black at the level first offered to the player, the player the same program without a
/// permanent brain: the game is cut after the player's last move.
fn taken_up<M: Program>(set: &str, new: fn(M::Model, &VerifiedSet) -> M) {
    let roms = roms::load(set);
    let wall = Arc::new(Fake::default());
    let first = usize::from(default_vintage_level(set)) - 1;
    let level = vintage_levels(set)[first].option;
    let make = |speed: &str| {
        let model = M::Model::of_set(set).expect("a model");
        let mut machine = Opponent::new("the machine", new(model, &roms));
        machine.set_time(wall.clone());
        machine.set_option("Level", level);
        machine.set_option(REAL_TIME, speed);
        machine
    };
    let limits = Limits::default();
    let (mut machine, mut player) = (make("live"), make("off"));
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    for ply in 0..2 * MOVES - 1 {
        let found = if ply % 2 == 0 {
            wall.advance(THINKING[ply / 2 % THINKING.len()]);
            while machine.idle().is_some_and(|wait| wait.is_zero()) {}
            player.go(&position, &history, &limits)
        } else {
            machine.go(&position, &history, &limits)
        };
        let m = found
            .unwrap_or_else(|| panic!("{set}: no move after {}", moves.join(" ")))
            .best;
        moves.push(uci(m));
        position.play_unchecked(m);
        history.push(position.clone());
    }
    drop(machine);

    let mut again = make("live");
    let taken = again.take_up(&history, Color::Black, &limits);
    assert!(taken.is_ok(), "{set}: {taken:?} in {}", moves.join(" "));
    assert!(again.live_seconds().is_some(), "{set}: switched on");
    let found = again.go(&position, &history, &limits);
    let m = found.unwrap_or_else(|| panic!("{set}: {:?}", again.failure()));
    assert!(position.is_legal(m.best));
}

macro_rules! machines {
    ($($name:ident: $Machine:ty = $set:literal),+ $(,)?) => {
        $(
            #[test]
            #[ignore = "needs the ROMs"]
            fn $name() {
                taken_up::<$Machine>($set, <$Machine>::new);
            }
        )+
    };
}

machines! {
    applied_concepts_takes_up_its_game: applied_concepts::boris::Machine = "boris",
    cxg_takes_up_its_game: cxg::dominator::Machine = "sgalaxy",
    fidelity_takes_up_its_game: fidelity::excellence::Machine = "fexcel",
    gdr_takes_up_its_game: gdr::chessmst::Machine = "chessmst",
    mephisto_takes_up_its_game: mephisto::mm2::Machine = "mm5",
    mephisto_polgar_takes_up_its_game: mephisto::polgar::Machine = "polgar",
    novag_takes_up_its_game: novag::constellation::Machine = "const",
    others_take_up_their_game: other::conchess::Machine = "conc",
    saitek_takes_up_its_game: saitek::stratos::Machine = "stratos",
}
