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
    promotion_kchess12: KChess12,
    promotion_kchess15: KChess15,
    promotion_kchess20: KChess20,
    promotion_kchess22: KChess22,
    promotion_siberian106: Siberian106,
    promotion_siberian201: Siberian201,
    promotion_siberian215: Siberian215,
    promotion_wappler: Wappler,
    promotion_bluebush: Bluebush,
    promotion_bftc: Trainer,
    promotion_cyrus: Cyrus,
    promotion_kstalker: KnightStalker,
    promotion_mephadv: Advantage,
    promotion_patzer: Patzer,
    promotion_spoc: Spoc,
    promotion_mirage174: Mirage,
    promotion_gandalf21: Gandalf,
    promotion_diep140: Diep,
    promotion_genius4: Genius4,
    promotion_hiarcs2: Hiarcs2,
    promotion_hiarcs4: Hiarcs4,
    promotion_mcp6: MChess6,
    promotion_mcp7: MChess7,
    promotion_decade3: Decade,
    promotion_century12: Century,
    promotion_vchess: Virtua,
    promotion_edchess202: EdChess202,
    promotion_edchess230: EdChess230,
    promotion_edchess3: EdChess3,
    promotion_phil1360: Phil1360,
    promotion_phil1420: Phil1420,
    promotion_phil1502: Phil1502,
    promotion_wcc87: World,
    promotion_chess88: Chess88,
    promotion_chessfiz14: ChessFiz14,
    promotion_chessfiz16: ChessFiz16,
    promotion_mychess: MyChess,
    promotion_nova100: Nova100,
    promotion_nova111: Nova111,
    promotion_nova112: Nova112,
    promotion_now100: Now,
    promotion_power53: Power53,
    promotion_power60: Power60,
    promotion_ychess108: YChess108,
    promotion_ychess109: YChess109,
    promotion_ychess110: YChess110,
    promotion_quest31: Quest,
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
    kchess12: KChess12,
    kchess15: KChess15,
    kchess20: KChess20,
    kchess22: KChess22,
    siberian106: Siberian106,
    siberian201: Siberian201,
    siberian215: Siberian215,
    wappler: Wappler,
    bluebush: Bluebush,
    bftc: Trainer,
    cyrus: Cyrus,
    kstalker: KnightStalker,
    mephadv: Advantage,
    patzer: Patzer,
    spoc: Spoc,
    mirage174: Mirage,
    gandalf21: Gandalf,
    diep140: Diep,
    genius4: Genius4,
    hiarcs2: Hiarcs2,
    hiarcs4: Hiarcs4,
    mcp6: MChess6,
    mcp7: MChess7,
    decade3: Decade,
    century12: Century,
    vchess: Virtua,
    edchess202: EdChess202,
    edchess230: EdChess230,
    edchess3: EdChess3,
    phil1360: Phil1360,
    phil1420: Phil1420,
    phil1502: Phil1502,
    wcc87: World,
    chess88: Chess88,
    chessfiz14: ChessFiz14,
    chessfiz16: ChessFiz16,
    mychess: MyChess,
    nova100: Nova100,
    nova111: Nova111,
    nova112: Nova112,
    now100: Now,
    power53: Power53,
    power60: Power60,
    ychess108: YChess108,
    ychess109: YChess109,
    ychess110: YChess110,
    quest31: Quest,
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
#[ignore = "needs quest31.zip"]
fn quest31_continues_after_the_player_promotes() {
    let rom = roms::load(Model::Quest.set());
    let mut engine = machines::engine(&rom).expect("catalogued DOS opponent");
    // Quest promotes to a queen on Enter. An extra keystroke can
    // interrupt the reply to the promotion.
    let (position, _) = play::replay(
        engine.as_mut(),
        false,
        "c2c4 d7d5 c4d5 d8d5 d2d3 e7e5 h2h4 f8b4 c1d2 b8c6 h4h5 b4d2 \
         e1d2 d5d4 h5h6 d4b2 d2e1 b2a1 h6g7 e5e4 g7h8q a1h8 h1h7 h8h7",
    );
    assert!(!position.is_game_over());
}

#[test]
#[ignore = "needs quest31.zip"]
fn quest31_reads_the_board_through_underpromotion_and_mate() {
    let rom = roms::load(Model::Quest.set());
    // Quest as White promotes to a rook. After 1.e4 d5 its score sheet
    // predicts 2.exd5, but Black must accept 2.Nf3 instead.
    for (white, line) in [
        (
            true,
            "e2e4 b7b5 f1b5 b8c6 d2d4 e7e6 g1f3 g8f6 e4e5 d8e7 e5f6 c6e5 \
             f6e7 h7h5 e7f8r e8f8 d4e5 g7g6 b5d7 f7f5 d7c6 f5f4 d1d8 f8f7 \
             f3g5 f7g7 d8f6 g7h6 g5f7 h6h7 f6h8",
        ),
        (
            false,
            "e2e4 d7d5 g1f3 d5e4 b1a3 e4f3 a3c4 c8g4 d1f3 g4f3 f1d3 f3g2 \
             d3e4 g2e4 c4b6 c7b6 f2f3 e4c2 h2h4 e7e5 e1f1 d8d3 f1f2 f8c5 \
             f2g3 e5e4 a2a3 d3f3 g3h2 c5d6 h2g1 f3g3 g1f1 c2d3",
        ),
        (
            false,
            "b1a3 e7e5 a3b5 c7c6 b2b3 c6b5 f2f4 e5f4 g1h3 f8c5 g2g4 d8h4 h3f2 c5f2",
        ),
    ] {
        let mut engine = machines::engine(&rom).expect("catalogued DOS opponent");
        let (position, _) = play::replay(engine.as_mut(), white, line);
        assert!(position.is_checkmate());
    }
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
