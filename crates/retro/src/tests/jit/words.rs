//! The words that the translators emit for the programs of the real machines, against those
//! recorded in `words.tsv` of `femtochess-retro-cpu`.

use crate::{machines, rom};
use femtochess_engines::Limits;
use femtochess_retro_cpu::rv32::words::{check, install};
use shakmaty::{Chess, Position, uci::UciMove};

/// The machine's reply to 1.Na3, which its search finds.
fn machine(set: &str) {
    install();
    let archive = femtochess_test_support::rom_archive(rom::archive_set(set));
    let rom = rom::load_set(&archive, set).expect("a complete archive");
    let mut engine = machines::engine(&rom).expect("a machine");
    let start = Chess::default();
    let mut position = start.clone();
    let played: UciMove = "b1a3".parse().expect("a move");
    position.play_unchecked(played.to_move(&position).expect("a legal move"));
    let reply = engine.go(&position, &[start, position.clone()], &Limits::default());
    assert!(position.is_legal(reply.expect("a reply").best), "{set}");
    check(set);
}

macro_rules! machines {
    ($($(#[$when:meta])* $family:ident: $set:literal;)*) => {
        mod machine {
            $(
                $(#[$when])*
                #[test]
                #[ignore = "needs the ROMs"]
                fn $family() {
                    super::machine($set);
                }
            )*

            /// As the board's firmware translates it.
            #[cfg(not(feature = "m68k-jit-check"))]
            #[test]
            #[ignore = "needs the ROMs"]
            fn m68040() {
                femtochess_retro_cpu::jit68k::Target::P4.select();
                super::machine("feagv11");
            }
        }
    };
}

// The checked builds compare the whole memory after each entry: hours, with half a megabyte or
// with a fast processor.
machines! {
    i386_real: "genius1";
    i386_flat: "comet";
    h8: "gk2000";
    h8s: "ssapphire";
    avr: "avrmax";
    arm: "risc2500";
    sparclite: "osa_sparc";
    m68000: "fdes2265";
    #[cfg(not(feature = "m68k-jit-check"))]
    m68000_with_half_a_megabyte: "berl16";
    m68020: "feagv7";
    #[cfg(not(feature = "m68k-jit-check"))]
    m68020_with_a_megabyte: "lyon32";
    #[cfg(not(feature = "m68k-jit-check"))]
    m68030_at_zero: "lyon32t";
    #[cfg(not(feature = "m68k-jit-check"))]
    m68030_with_a_hash_bank: "gen32";
}
