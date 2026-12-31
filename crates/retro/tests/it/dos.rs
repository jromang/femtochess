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

#[test]
#[ignore = "needs battle4000.zip and kgambit.zip"]
fn streaming_dos_archives_preserves_the_verified_file_order() {
    for model in [Model::Battle4000, Model::Gambit] {
        let set = model.set();
        let archive = femtochess_test_support::rom_archive(set);
        let streamed = femtochess_retro::rom::read_set(&mut std::io::Cursor::new(&archive), set)
            .expect("catalogued files in the card archive");
        assert_eq!(streamed.set(), set);
        femtochess_retro::rom::check_set(&mut std::io::Cursor::new(&archive), set)
            .expect("the running program is also available for selection");
        assert!(streamed.bytes() == roms::load(set).bytes());
        let shared = streamed.shared_bytes();
        assert_eq!(shared.as_ptr(), streamed.bytes().as_ptr());
    }
}

#[test]
#[ignore = "needs the Chess System Tal archive"]
fn tal_fits_the_catalogued_size_while_the_archive_is_in_memory() {
    let bytes = roms::load(Model::Tal.set()).into_bytes();
    assert_eq!(bytes.capacity(), bytes.len());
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

macro_rules! promotion_games {
    ($($test:ident: $model:ident),* $(,)?) => {$(
        #[test]
        #[ignore = "needs the DOS archives"]
        fn $test() {
            let set = Model::$model.set();
            let mut engine = machines::engine(&roms::load(set)).expect("catalogued DOS opponent");
            let (promoted, moves) = keyed::promotion(&mut |p, h| engine.find_soon(p, h), 160);
            assert!(promoted.is_some(), "{set} {moves:?}");
        }
    )*};
}

promotion_games! {
    promotion_fritz3: Fritz3,
    promotion_genius2: Genius2,
    promotion_mcp4: MChess4,
    promotion_genius3: Genius3,
    promotion_genius5: Genius5,
    promotion_gideon: Gideon,
    promotion_hiarcs3: Hiarcs3,
    promotion_hiarcs6: Hiarcs6,
    promotion_mcp5: MChess5,
    promotion_mcp8: MChess8,
    promotion_cstal: Tal,
    promotion_tascbase: TascBase,
    promotion_rebel7: Rebel7,
    promotion_rebel8: Rebel8,
    promotion_rebel9: Rebel9,
    promotion_rebel10: Rebel10,
    promotion_battle: Battle,
    promotion_battle4000: Battle4000,
    promotion_kgambit: Gambit,
    promotion_cm3000: Chessmaster3000,
    promotion_cm2000: Chessmaster2000,
    promotion_cc2175: Champion,
    promotion_gmchess: Grandmaster,
    promotion_cp2150: ChessPlayer,
    promotion_ccs: Complete,
    promotion_cm2100: Chessmaster,
    promotion_sargon3: Sargon3,
    promotion_sargon4: Sargon4,
    promotion_sargon5: Sargon5,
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
    mcp8: MChess8,
    cstal: Tal,
    tascbase: TascBase,
    genius: Genius,
    genius2: Genius2,
    mcp4: MChess4,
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
    battle: Battle,
    battle4000: Battle4000,
    kgambit: Gambit,
    cm3000: Chessmaster3000,
    cm2000: Chessmaster2000,
    cc2175: Champion,
    gmchess: Grandmaster,
    cp2150: ChessPlayer,
    ccs: Complete,
    cm2100: Chessmaster,
    sargon3: Sargon3,
    sargon4: Sargon4,
    sargon5: Sargon5,
    rebel7: Rebel7,
    rebel8: Rebel8,
    rebel9: Rebel9,
    rebel10: Rebel10,
    rebel: Rebel,
    wchess: WChess,
    zarkov: Zarkov,
    zeus: Zeus,
}

#[test]
#[ignore = "needs mcp8.zip"]
fn mcp8_reports_mate_without_waiting_for_another_turn() {
    let rom = roms::load(Model::MChess8.set());
    let mut engine = machines::engine(&rom).expect("catalogued DOS opponent");
    let (position, _) = play::replay(engine.as_mut(), false, "f2f3 d7d5 g2g4 e7e5 a2a3 d8h4");
    assert!(position.is_checkmate());
}

#[test]
#[ignore = "needs mcp8.zip"]
fn mcp8_fixed_depth_replies_match_the_dos_reference() {
    let rom = roms::load(Model::MChess8.set());
    for depth in ["2", "4"] {
        for (opening, reply) in [("e2e4", "d7d5"), ("b1a3", "e7e5")] {
            let mut engine = play::engine_at(&rom, depth);
            let found = play::last_move(engine.as_mut(), false, opening);
            assert_eq!(keyed::uci(found), reply, "{depth} plies after {opening}");
        }
    }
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
