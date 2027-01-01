//! Real machines, a few moves each: first on the processor's interpreter alone, then on the emitted
//! code, whose every entry is replayed and compared. The replies must be the same.

use crate::rom::VerifiedSet;
use crate::{machines, rom};
use femtochess_engines::Limits;
use femtochess_retro_cpu::jit68k::Target;
use femtochess_retro_cpu::rv32::host;
use shakmaty::{Chess, Position, uci::UciMove};

/// Black's replies to 1.Na3 and 2.d4, and to 2.Nf3 once 2.d4 is taken back.
fn replies(set: &VerifiedSet) -> [String; 3] {
    let mut engine = machines::engine(set).expect("a machine");
    let mut history = vec![Chess::default()];
    ["b1a3", "d2d4", "g1f3"].map(|played| {
        if played == "g1f3" {
            history.truncate(3);
        }
        let mut position = history.last().expect("a position").clone();
        let played: UciMove = played.parse().expect("a move");
        position.play_unchecked(played.to_move(&position).expect("a legal move"));
        history.push(position.clone());
        let reply = engine.go(&position, &history, &Limits::default());
        let reply = reply.expect("a reply").best;
        assert!(position.is_legal(reply));
        position.play_unchecked(reply);
        history.push(position);
        UciMove::from_standard(reply).to_string()
    })
}

#[test]
#[ignore = "needs RexChess 2.30"]
fn i386_rex_four_plies() {
    let set = "rex230";
    let archive = femtochess_test_support::rom_archive(rom::archive_set(set));
    let rom = rom::load_set(&archive, set).expect("a complete archive");
    let play = || {
        ["e2e4", "b1a3"].map(|played| {
            let mut engine = machines::engine(&rom).expect("the RexChess driver");
            engine.set_option("Level", "4");
            let mut position = Chess::default();
            let input: UciMove = played.parse().expect("a move");
            position.play_unchecked(input.to_move(&position).expect("a legal first move"));
            let history = [Chess::default(), position.clone()];
            let reply = engine
                .go(&position, &history, &Limits::default())
                .expect("a reply");
            assert!(position.is_legal(reply.best));
            UciMove::from_standard(reply.best).to_string()
        })
    };
    let interpreted = play();
    host::install();
    let before = host::entries();
    assert_eq!(play(), interpreted);
    assert!(host::entries().first > before.first);
}

/// Which translations the game must have run.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tiers {
    /// The program's search is not worth a second translation, says its compiler.
    First,
    Both,
}

fn plays_the_same_game(set: &str, tiers: Tiers) {
    let archive = femtochess_test_support::rom_archive(rom::archive_set(set));
    let rom = rom::load_set(&archive, set).expect("a complete archive");
    // Before `install`, the machines find no code to run. (In a process of its own, as nextest
    // gives each test; elsewhere both games may be on the emitted code.)
    let interpreted = replies(&rom);
    host::install();
    let before = host::entries();
    assert_eq!(replies(&rom), interpreted, "{set}");
    let entries = host::entries();
    eprintln!("{set}: {interpreted:?}, {entries:?}");
    assert!(
        entries.first > before.first,
        "{set}: nothing was translated"
    );
    let second = entries.second > before.second;
    assert_eq!(second, tiers == Tiers::Both, "{set}: the second tier");
}

#[test]
#[ignore = "needs the ChessMachine monitor and ARM programs"]
fn chessmachine_profiles() {
    use crate::machines::tasc::chessmachine::Model;
    use crate::models::Catalogued;

    // Install the translator only after all reference games have run.
    let games: Vec<_> = Model::SETS
        .iter()
        .map(|&set| {
            let archive = femtochess_test_support::rom_archive(rom::archive_set(set));
            let program = rom::load_set(&archive, set).expect("a complete ChessMachine archive");
            let reference = replies(&program);
            (program, reference)
        })
        .collect();
    host::install();
    for (program, reference) in games {
        let set = program.set();
        let before = host::entries();
        assert_eq!(replies(&program), reference, "{set}");
        assert!(host::entries().first > before.first, "{set}");
    }
}

macro_rules! games {
    ($($family:ident: $set:literal, $tiers:ident;)*) => {
        $(
            #[test]
            #[ignore = "needs the ROMs"]
            fn $family() {
                plays_the_same_game($set, Tiers::$tiers);
            }
        )*
    };
}

games! {
    i386_real: "genius1", First;
    i386_genius3: "genius3", First;
    i386_genius5: "genius5", First;
    i386_flat: "comet", First;
    i386_fritz: "fritz2", First;
    i386_fritz3: "fritz3", First;
    i386_gideon: "gideon", First;
    i386_genius2: "genius2", First;
    i386_mcp4: "mcp4", First;
    i386_mcp5: "mcp5", First;
    i386_mcp8: "mcp8", First;
    i386_cstal: "cstal", First;
    i386_tascbase: "tascbase", First;
    i386_wchess: "wchess105", First;
    i386_hiarcs3: "hiarcs3", First;
    i386_hiarcs6: "hiarcs6", First;
    i386_hiarcs: "hiarcs71", First;
    i386_nimzo: "nimzo35", First;
    i386_isichess: "isichess25", First;
    i386_socrates: "socrates95", First;
    i386_kallisto: "kallisto2", First;
    i386_mchess: "mchess171", First;
    i386_tiger: "tiger10", First;
    i386_zeus: "zeus31", First;
    i386_battle: "battle", First;
    i386_battle4000: "battle4000", First;
    i386_kgambit: "kgambit", First;
    i386_cm3000: "cm3000", First;
    i386_cm2000: "cm2000", First;
    i386_cc2175: "cc2175", First;
    i386_gmchess: "gmchess", First;
    i386_cp2150: "cp2150", First;
    i386_kchess12: "kchess12", First;
    i386_kchess15: "kchess15", First;
    i386_kchess20: "kchess20", First;
    i386_kchess22: "kchess22", First;
    i386_siberian106: "siberian106", First;
    i386_siberian201: "siberian201", First;
    i386_siberian215: "siberian215", First;
    i386_wappler: "wappler", First;
    i386_bluebush: "bluebush", First;
    i386_bftc: "bftc", First;
    i386_cyrus: "cyrus", First;
    i386_kstalker: "kstalker", First;
    i386_mephadv: "mephadv", First;
    i386_patzer: "patzer", First;
    i386_spoc: "spoc", First;
    i386_mirage174: "mirage174", First;
    i386_gandalf21: "gandalf21", First;
    i386_diep140: "diep140", First;
    i386_genius4: "genius4", First;
    i386_hiarcs2: "hiarcs2", First;
    i386_hiarcs4: "hiarcs4", First;
    i386_mcp6: "mcp6", First;
    i386_mcp7: "mcp7", First;
    i386_decade3: "decade3", First;
    i386_century12: "century12", First;
    i386_vchess: "vchess", First;
    i386_edchess202: "edchess202", First;
    i386_edchess230: "edchess230", First;
    i386_edchess3: "edchess3", First;
    i386_phil1360: "phil1360", First;
    i386_phil1420: "phil1420", First;
    i386_phil1502: "phil1502", First;
    i386_wcc87: "wcc87", First;
    i386_chess88: "chess88", First;
    i386_chessfiz14: "chessfiz14", First;
    i386_chessfiz16: "chessfiz16", First;
    i386_mychess: "mychess", First;
    i386_nova100: "nova100", First;
    i386_nova111: "nova111", First;
    i386_nova112: "nova112", First;
    i386_now100: "now100", First;
    i386_power53: "power53", First;
    i386_power60: "power60", First;
    i386_ychess108: "ychess108", First;
    i386_ychess109: "ychess109", First;
    i386_ychess110: "ychess110", First;
    i386_quest31: "quest31", First;
    i386_ccs: "ccs", First;
    i386_cm2100: "cm2100", First;
    i386_sargon3: "sargon3", First;
    i386_sargon4: "sargon4", First;
    i386_sargon5: "sargon5", First;
    i386_rebel7: "rebel7", First;
    i386_rebel8: "rebel8", First;
    i386_rebel9: "rebel9", First;
    i386_rebel10: "rebel10", First;
    i386_rex: "rex230", First;
    i386_rebel: "rebel12", First;
    h8: "gk2000", Both;
    h8s: "ssapphire", Both;
    avr: "avrmax", Both;
    arm: "risc2500", Both;
    chessmachine: "chessm31", Both;
    sparclite: "osa_sparc", Both;
    m68000: "fdes2265", Both;
    m68000_with_half_a_megabyte: "berl16", Both;
    m68000_twice: "feagv5", Both;
    m68020: "feagv7", Both;
    m68020_with_a_megabyte: "lyon32", Both;
    m68030_at_zero: "lyon32t", Both;
    m68030_with_a_hash_bank: "gen32", First;
}

/// In the layout of the board, which copies with the P4's vector unit.
#[test]
#[ignore = "needs the ROMs"]
fn m68040() {
    Target::P4.select();
    plays_the_same_game("feagv11", Tiers::Both);
}

/// The V5's two processors on two threads, which pass their time slices to each other from inside
/// the emitted code, against the same run on one thread. In a process of its own.
#[test]
#[ignore = "needs the ROMs"]
fn m68000_pair_on_two_threads() {
    host::install();
    let archive = femtochess_test_support::rom_archive("feagv5");
    let rom = rom::load_set(&archive, "feagv5").expect("a complete archive");
    crate::machines::fidelity::eag68k::Machine::check_v5_pair(&rom);
    assert!(host::entries().first > 0);
}
