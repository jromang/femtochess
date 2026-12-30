//! The same DOS files, keyboard and snapshot path as the board.
use crate::support::{keyed, play, play::Find, roms};
use femtochess_core::shakmaty::Position;
use femtochess_retro::machines::{self, dos::Model};

#[test]
#[ignore = "needs the DOS archives"]
fn dos_takeback_and_castling() {
    for model in Model::ALL {
        let set = model.set();
        let mut engine = machines::engine(&roms::load(set)).expect("catalogued DOS opponent");
        play::takeback(engine.as_mut());
        engine.new_game();
        play::castle(engine.as_mut(), set);
    }
}

fn long_games(model: Model) {
    const PLIES: usize = 40;
    let set = model.set();
    let mut engine = machines::engine(&roms::load(set)).expect("catalogued DOS opponent");
    for white in [false, true] {
        engine.new_game();
        let (positions, moves) = keyed::game(
            &mut |position, history| engine.find_soon(position, history),
            white,
            PLIES,
            keyed::player_move_to_a_queen,
        );
        assert!(
            moves.len() == PLIES || positions.last().is_some_and(Position::is_game_over),
            "{set} {moves:?}"
        );
    }
}

// Keep the slow games independent so a failure in one driver doesn't hide another.
macro_rules! games {
    ($($test:ident: $model:ident),* $(,)?) => {$(
        #[test]
        #[ignore = "needs the DOS archives"]
        fn $test() {
            long_games(Model::$model);
        }
    )*};
}

games! {
    centaur: Centaur,
    colossus: Colossus,
    comet: Comet,
    diogenes: Diogenes,
    fritz: Fritz,
    fritz3: Fritz3,
    gideon: Gideon,
    mcp5: MChess5,
    tascbase: TascBase,
    genius: Genius,
    genius3: Genius3,
    genius5: Genius5,
    hiarcs: Hiarcs,
    hiarcs3: Hiarcs3,
    hiarcs6: Hiarcs6,
    hiarcs7: Hiarcs7,
    isi: Isi,
    kallisto: Kallisto,
    nero: Nero,
    nimzo: Nimzo,
    psion: Psion,
    rex: Rex,
    socrates: Socrates,
    tiger: Tiger,
    mchess: MChess,
    rebel: Rebel,
    wchess: WChess,
    zarkov: Zarkov,
    zeus: Zeus,
}

#[test]
#[ignore = "needs rex230.zip"]
fn rex_plays_white_at_every_depth() {
    let set = Model::Rex.set();
    let mut engine = machines::engine(&roms::load(set)).expect("catalogued DOS opponent");
    for level in femtochess_core::preferences::vintage_levels(set) {
        engine.set_option("Level", level.option);
        let (_, moves) = play::game(engine.as_mut(), true, 1);
        assert_eq!(moves.len(), 1);
    }
}
