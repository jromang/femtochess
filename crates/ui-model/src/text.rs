//! The English texts of the screens, in one place until the translation files exist.

use femtochess_core::game::GameEnd;
use femtochess_core::session::Note;
use femtochess_core::shakmaty::{CastlingSide, Chess, Color, Move, Position, Role};

pub const YOU: &str = "You";
pub const TO_MOVE: &str = "to move";
pub const NEW_GAME: &str = "New game";
pub const HUMAN_LIKE: &str = "Human-like";
pub const STRONG: &str = "Strong";
/// The strong opponent, in place of the Elo: its name and what it is.
pub const GAIA: (&str, &str) = (
    "Gaia",
    "Jean-François Romang and David Rabel's engine, at full strength",
);
pub const VINTAGE: &str = "Vintage";
/// A vintage program's level: "Level 3 · 20 s a move".
pub fn vintage_level(n: u8, pace: femtochess_core::preferences::Pace) -> String {
    format!("{} · {}", level_number(n), vintage_pace(pace))
}

/// The vintage opponent's programs, by their name in the preferences: what the New game screen
/// shows, and what each is.
pub fn vintage(name: &str) -> (&'static str, &'static str) {
    match name {
        "microchess" => (
            "MicroChess 1976",
            "Peter Jennings's KIM-1 program, the first sold for a home computer",
        ),
        "sargon25" => (
            "Sargon 2.5 1980",
            "Dan and Kathe Spracklen's Sargon on AVE's Auto Response Board, from your ROM",
        ),
        "gms30" => (
            "Sargon 3.0 GMS 1981",
            "The Spracklens' Sargon 3.0, AVE's Grand Master Series module for the Auto Response Board, from your ROM",
        ),
        "gms40" => (
            "Sargon 4.0 GMS 1984",
            "The Spracklens' Sargon 4.0, AVE's Grand Master Series module for the Auto Response Board, from your ROM",
        ),
        "sargon35" => (
            "Sargon 3.5 1983",
            "The Spracklens' Sargon 3.5, a module for the Auto Response Board, from your ROM",
        ),
        "arbv2" => (
            "Sargon 4.0",
            "The Spracklens' Sargon 4.0 on Steve Braid's ARB V2 (2012), from your ROM",
        ),
        "rebel5" => (
            "Rebel 5.0 1986",
            "Ed Schröder's program for the Mephisto modular board, from your ROM",
        ),
        "mm4" => (
            "MM IV 1987",
            "Ed Schröder's program for the Mephisto modular board, from your ROM",
        ),
        "mm5" => (
            "MM V 1990",
            "Ed Schröder's program for the Mephisto modular board, from your ROM",
        ),
        "ssensor4" => (
            "Super Sensor IV 1981",
            "David Kittinger's first program for Novag's pressure board, from your ROM",
        ),
        "const" => (
            "Constellation 1983",
            "David Kittinger's new program for Novag's pressure board, from your ROM",
        ),
        "const36" => (
            "Constellation 3.6 1984",
            "The Constellation's program improved, on a 3.6 MHz 65C02, from your ROM",
        ),
        "constq" => (
            "Constellation Quattro 1986",
            "The last Constellation, on a 4 MHz 65C02, from your ROM",
        ),
        "supercon" => (
            "Super Constellation 1984",
            "David Kittinger's tactical program for Novag's pressure board, from your ROM",
        ),
        "fexcel12a" => (
            "Excellence EP12 1985",
            "The Excellence's first program, model EP12, from your ROM",
        ),
        "fexcel12" => (
            "Excellence EP12 4 MHz 1985",
            "Model EP12's other program, on a 4 MHz 65C02, from your ROM",
        ),
        "fexcela" => (
            "Excellence 1985",
            "Dan and Kathe Spracklen's program for Fidelity's pressure board, from your ROM",
        ),
        "fexcel" => (
            "Excellence 1987",
            "The Excellence's later program, the Voice Excellence's too, from your ROM",
        ),
        "fexcelp" => (
            "Par Excellence 1986",
            "Dan and Kathe Spracklen's program for Fidelity's pressure board, from your ROM",
        ),
        "granits" => (
            "Granit S 1986",
            "Peter Reckwitz's Par Excellence on an 8 MHz 65C02, by Remote Control Systems, from your ROM",
        ),
        "glasgow" => (
            "Glasgow 1984",
            "Thomas Nitsche and Elmar Henne's world microcomputer champion of 1984, a 68000 Mephisto, from your ROM",
        ),
        "amsterd" => (
            "Amsterdam 1985",
            "Richard Lang's world microcomputer champion of 1985, a 68000 Mephisto, from your ROM",
        ),
        "amsterdg" => (
            "Amsterdam (Glasgow) 1985",
            "Richard Lang's Amsterdam on the Glasgow's board, from your ROM",
        ),
        "dallas16" => (
            "Dallas 1986",
            "Richard Lang's world microcomputer champion of 1986, a 68000 Mephisto, from your ROM",
        ),
        "dallas16g" => (
            "Dallas (Glasgow) 1986",
            "Richard Lang's Dallas on the Glasgow's board, from your ROM",
        ),
        "roma16" => (
            "Roma 1987",
            "Richard Lang's world microcomputer champion of 1987, a 68000 Mephisto, from your ROM",
        ),
        "roma16g" => (
            "Roma (Glasgow) 1987",
            "Richard Lang's Roma on the Glasgow's board, from your ROM",
        ),
        "dallas32" => (
            "Dallas 68020 1986",
            "Richard Lang's Dallas on a 68020 at 14 MHz, a 32-bit Mephisto, from your ROM",
        ),
        "dallas32a" => (
            "Dallas 68020 (2) 1986",
            "Another version of Richard Lang's Dallas 68020, from your ROM",
        ),
        "roma32" => (
            "Roma 68020 1987",
            "Richard Lang's Roma on a 68020 at 14 MHz, a 32-bit Mephisto, from your ROM",
        ),
        "const36a" => (
            "Constellation 3.6 1986",
            "David Kittinger's Quattro program for the Novag Constellation 3.6 MHz, from your ROM",
        ),
        "cexpert" => (
            "Constellation Expert 1985",
            "David Kittinger's program for the Novag Constellation Expert, from your ROM",
        ),
        "cfortea" => (
            "Constellation Forte A 1986",
            "David Kittinger's program for the Novag Constellation Forte, version A, from your ROM",
        ),
        "cfortea1" => (
            "Constellation Forte A2 1986",
            "David Kittinger's program for the Novag Constellation Forte, version A (second set), from your ROM",
        ),
        "cforteb" => (
            "Constellation Forte B 1987",
            "David Kittinger's program for the Novag Constellation Forte, version B, from your ROM",
        ),
        "cforteb1" => (
            "Constellation Forte B2 1987",
            "David Kittinger's program for the Novag Constellation Forte, version B (second set), from your ROM",
        ),
        "sexperta" => (
            "Super Expert A 1988",
            "David Kittinger's program for the Novag Super Expert, version A, from your ROM",
        ),
        "sexperta1" => (
            "Super Expert A2 1987",
            "David Kittinger's program for the Novag Super Expert, version A (second set), from your ROM",
        ),
        "sexperta2" => (
            "Super Expert A3 1987",
            "David Kittinger's program for the Novag Super Expert, version A (third set), from your ROM",
        ),
        "sexpertb" => (
            "Super Expert B 1988",
            "David Kittinger's program for the Novag Super Expert, version B, from your ROM",
        ),
        "sexpertc" => (
            "Super Expert C 3.6 1990",
            "David Kittinger's program for the Novag Super Expert, version C 3.6, from your ROM",
        ),
        "sexpertc1" => (
            "Super Expert C 3.0 1990",
            "David Kittinger's program for the Novag Super Expert, version C 3.0, from your ROM",
        ),
        "sexpertc2" => (
            "Super Expert C 1.2 1990",
            "David Kittinger's program for the Novag Super Expert, version C 1.2, from your ROM",
        ),
        "sfortea" => (
            "Super Forte A 1987",
            "David Kittinger's program for the Novag Super Forte, version A, from your ROM",
        ),
        "sfortea1" => (
            "Super Forte A2 1987",
            "David Kittinger's program for the Novag Super Forte, version A (second set), from your ROM",
        ),
        "sfortea2" => (
            "Super Forte A3 1987",
            "David Kittinger's program for the Novag Super Forte, version A (third set), from your ROM",
        ),
        "sforteb" => (
            "Super Forte B 1988",
            "David Kittinger's program for the Novag Super Forte, version B, from your ROM",
        ),
        "sfortec" => (
            "Super Forte C 3.6 1990",
            "David Kittinger's program for the Novag Super Forte, version C 3.6, from your ROM",
        ),
        "sfortec1" => (
            "Super Forte C 1.2 1990",
            "David Kittinger's program for the Novag Super Forte, version C 1.2, from your ROM",
        ),
        "sgalaxyb" => (
            "Galaxy 1.03 1988",
            "Frans Morsch's program for the CXG Sphinx Galaxy (version 1.03), from your ROM",
        ),
        "sgalaxya" => (
            "Galaxy 2.00 1988",
            "Frans Morsch's program for the CXG Sphinx Galaxy (version 2.00), from your ROM",
        ),
        "sgalaxy" => (
            "Galaxy 2.03 1988",
            "Frans Morsch's program for the CXG Sphinx Galaxy, from your ROM",
        ),
        "sdtora" => (
            "Dominator 2.04 1989",
            "Frans Morsch's program for the CXG Sphinx Dominator (version 2.04), from your ROM",
        ),
        "sdtor" => (
            "Dominator 2.05 1989",
            "Frans Morsch's program for the CXG Sphinx Dominator, from your ROM",
        ),
        "scmder" => (
            "Commander 2.00 1989",
            "Frans Morsch's program for the CXG Sphinx Commander, from your ROM",
        ),
        "y532xl" => (
            "532 XL 1989",
            "Ulf Rathsman's program for the Yeno 532 XL, from your ROM",
        ),
        "mondial" => (
            "Mondial 1985",
            "Frans Morsch's Nona for the Mephisto Mondial, from your ROM",
        ),
        "bup" => (
            "B&P 1985",
            "Ulf Rathsman's blitz and problem module for the Mephisto modular boards, from your ROM",
        ),
        "bupa" => (
            "B&P (set 2) 1985",
            "Ulf Rathsman's blitz and problem module for the Mephisto modular boards, from your ROM",
        ),
        "bupb" => (
            "B&P (set 3) 1985",
            "Ulf Rathsman's blitz and problem module for the Mephisto modular boards, from your ROM",
        ),
        "bupp" => (
            "B&P (prototype) 1985",
            "Ulf Rathsman's B&P prototype at 2 MHz, from your ROM",
        ),
        "mm2" => (
            "MM II 1985",
            "Ulf Rathsman's program for the Mephisto MM II (v4.00), from your ROM",
        ),
        "mm2a" => (
            "MM II v3.00 1985",
            "Ulf Rathsman's program for the Mephisto MM II (v3.00), from your ROM",
        ),
        "mm2b" => (
            "MM II v2.00 1985",
            "Ulf Rathsman's program for the Mephisto MM II (v2.00), from your ROM",
        ),
        "mm2c" => (
            "MM II (set 4) 1985",
            "Ulf Rathsman's program for the Mephisto MM II, an earlier set, from your ROM",
        ),
        "mm2d" => (
            "MM II (set 5) 1985",
            "Ulf Rathsman's program for the Mephisto MM II, an earlier set, from your ROM",
        ),
        "mm2e" => (
            "MM II (set 6) 1985",
            "Ulf Rathsman's program for the Mephisto MM II, an earlier set, from your ROM",
        ),
        "mm2f" => (
            "MM II (set 7) 1985",
            "Ulf Rathsman's program for the Mephisto MM II, an earlier set, from your ROM",
        ),
        "mm2nona" => (
            "Nona (MM II) 1985",
            "Frans Morsch's Nona on the Mephisto MM II's board, Dutch champion of 1985, from your ROM",
        ),
        "smondial" => (
            "Super Mondial 1986",
            "Frans Morsch's program for the Mephisto Super Mondial, from your ROM",
        ),
        "smondialab" => (
            "Super Mondial (AB) 1986",
            "Frans Morsch's program for the Mephisto Super Mondial (AB), from your ROM",
        ),
        "smondialb" => (
            "Super Mondial (B) 1986",
            "Frans Morsch's program for the Mephisto Super Mondial (B), from your ROM",
        ),
        "rebel5a" => (
            "Rebel 5.0 (set 2) 1986",
            "Ed Schröder's program for the Mephisto Rebell 5,0, another set, from your ROM",
        ),
        "rebel5b" => (
            "Rebel 5.0 (set 3) 1986",
            "Ed Schröder's program for the Mephisto Rebell 5,0, another set, from your ROM",
        ),
        "mm4a" => (
            "MM IV v7.00 1987",
            "Ed Schröder's program for the Mephisto MM IV (v7.00), from your ROM",
        ),
        "mm4b" => (
            "MM IV v6.00 1987",
            "Ed Schröder's program for the Mephisto MM IV (v6.00), from your ROM",
        ),
        "mm4tk" => (
            "MM IV TurboKit 1987",
            "Ed Schröder's MM IV program, hacked for the 18 MHz TurboKit, from your ROM",
        ),
        "montec" => (
            "Monte Carlo 1987",
            "Frans Morsch's program for the Mephisto Monte Carlo, from your ROM",
        ),
        "monteca" => (
            "Monte Carlo (MC2) 1987",
            "Frans Morsch's program for the Mephisto Monte Carlo (MC2), from your ROM",
        ),
        "mondial2" => (
            "Mondial II 1987",
            "Frans Morsch's program for the Mephisto Mondial II, from your ROM",
        ),
        "mega4" => (
            "Mega IV 1988",
            "Ed Schröder's program for the Mephisto Mega IV, from your ROM",
        ),
        "mega4a" => (
            "Mega IV (set 2) 1988",
            "Ed Schröder's program for the Mephisto Mega IV, another set, from your ROM",
        ),
        "smondial2" => (
            "Super Mondial II 1989",
            "Ed Schröder's program for the Mephisto Super Mondial II, from your ROM",
        ),
        "academy" => (
            "Academy 1989",
            "Ed Schröder's program for the Mephisto Academy, from your ROM",
        ),
        "academyg" => (
            "Academy (German) 1989",
            "Ed Schröder's program for the Mephisto Academy, in German, from your ROM",
        ),
        "academyga" => (
            "Academy (German, set 2) 1989",
            "Ed Schröder's program for the Mephisto Academy, in German, from your ROM",
        ),
        "academygb" => (
            "Academy (German, set 3) 1989",
            "Ed Schröder's program for the Mephisto Academy, in German, from your ROM",
        ),
        "academyd" => (
            "Academy (Dutch) 1989",
            "Ed Schröder's program for the Mephisto Academy, in Dutch, from your ROM",
        ),
        "academytt" => (
            "Academy T+T 1989",
            "Ed Schröder's Polgar program on the Mephisto Academy (prototype), from your ROM",
        ),
        "mm4rebel" => (
            "Rebel (MM IV) 1989",
            "Ed Schröder's Polgar program on a Mephisto MM IV module, world champion of 1989, from your ROM",
        ),
        "montec4" => (
            "Monte Carlo IV 1989",
            "Ed Schröder's program for the Mephisto Monte Carlo IV, from your ROM",
        ),
        "polgara" => (
            "Polgar v1.10 1989",
            "Ed Schröder's program for the Mephisto Polgar (v1.10), from your ROM",
        ),
        "polgar" => (
            "Polgar 1990",
            "Ed Schröder's program for the Mephisto Polgar, from your ROM",
        ),
        "polgar10" => (
            "Polgar 10 MHz 1990",
            "Ed Schröder's program for the Mephisto Polgar 10 MHz, from your ROM",
        ),
        "polgar101" => (
            "Polgar 10 MHz v10.1 1990",
            "Ed Schröder's program for the Mephisto Polgar 10 MHz (v10.1), from your ROM",
        ),
        "montec4le" => (
            "Monte Carlo IV LE 1990",
            "Ed Schröder's program for the Mephisto Monte Carlo IV Limited Edition, from your ROM",
        ),
        "mm5a" => (
            "MM V v5.0 1990",
            "Ed Schröder's program for the Mephisto MM V (v5.0), from your ROM",
        ),
        "milano" => (
            "Milano 1991",
            "Ed Schröder's program for the Mephisto Milano, from your ROM",
        ),
        "milanoa" => (
            "Milano v1.01 1991",
            "Ed Schröder's program for the Mephisto Milano (v1.01), from your ROM",
        ),
        "modena" => (
            "Modena 1992",
            "Frans Morsch's program for the Mephisto Modena, from your ROM",
        ),
        "modenaa" => (
            "Modena (set 2) 1992",
            "Frans Morsch's program for the Mephisto Modena, another set, from your ROM",
        ),
        "modenab" => (
            "Modena (set 3) 1992",
            "Frans Morsch's program for the Mephisto Modena, another set, from your ROM",
        ),
        "nshort" => (
            "Nigel Short 1993",
            "Ed Schröder's program for the Mephisto Nigel Short (Milano 2.00), from your ROM",
        ),
        "bup25" => (
            "B&P 25.2 2025",
            "Lars Hjorth's 2025 update of Ulf Rathsman's B&P module for the Mephisto modular boards, from your ROM",
        ),
        "mondl68k" => (
            "Mondial 68000XL 1988",
            "Richard Lang's Dallas program for the Mephisto Mondial 68000XL, from your ROM",
        ),
        "alm16" => (
            "Almeria 16 Bit 1988",
            "Richard Lang's program for the Mephisto Almeria 16 Bit module (v0.13), from your ROM",
        ),
        "roma2" => (
            "Roma II 1989",
            "Richard Lang's Roma program for the Mephisto Roma II module, from your ROM",
        ),
        "port16" => (
            "Portorose 16 Bit 1989",
            "Richard Lang's program for the Mephisto Portorose 16 Bit module, from your ROM",
        ),
        "port32" => (
            "Portorose 32 Bit 1989",
            "Richard Lang's program for the Mephisto Portorose 32 Bit module (v1.04), from your ROM",
        ),
        "port32a" => (
            "Portorose 32 Bit (v1.03) 1989",
            "Richard Lang's program for the Mephisto Portorose 32 Bit module (v1.03), from your ROM",
        ),
        "port32b" => (
            "Portorose 32 Bit (v1.01) 1989",
            "Richard Lang's program for the Mephisto Portorose 32 Bit module (v1.01), from your ROM",
        ),
        "port32t" => (
            "Portorose 68030 1989",
            "Richard Lang's Portorose program on the Mephisto 68030 tournament machine (home version, 36 MHz), from your ROM",
        ),
        "lyon16" => (
            "Lyon 16 Bit 1990",
            "Richard Lang's program for the Mephisto Lyon 16 Bit module (v2.09), from your ROM",
        ),
        "lyon16a" => (
            "Lyon 16 Bit (v2.07) 1990",
            "Richard Lang's program for the Mephisto Lyon 16 Bit module (v2.07), from your ROM",
        ),
        "lyon32" => (
            "Lyon 32 Bit 1990",
            "Richard Lang's program for the Mephisto Lyon 32 Bit module, from your ROM",
        ),
        "lyon32t" => (
            "Lyon 68030 1990",
            "Richard Lang's Lyon program on the Mephisto 68030 tournament machine (home version), from your ROM",
        ),
        "lyon32t8" => (
            "TM Lyon 1990",
            "Richard Lang's Lyon program on the Mephisto tournament machine (50 MHz, 8 MB), from your ROM",
        ),
        "van16" => (
            "Vancouver 16 Bit 1991",
            "Richard Lang's program for the Mephisto Vancouver 16 Bit module, from your ROM",
        ),
        "van32" => (
            "Vancouver 32 Bit 1991",
            "Richard Lang's program for the Mephisto Vancouver 32 Bit module, from your ROM",
        ),
        "van32t" => (
            "Vancouver 68030 1991",
            "Richard Lang's Vancouver program on the Mephisto 68030 tournament machine (home version), from your ROM",
        ),
        "van32t8" => (
            "TM Vancouver 1991",
            "Richard Lang's Vancouver program on the Mephisto tournament machine (50 MHz, 8 MB), from your ROM",
        ),
        "berl32t8p" => (
            "TM Berlin (prototype) 1991",
            "Richard Lang's unreleased TM Berlin program for the Mephisto tournament machine, from your ROM",
        ),
        "berl16" => (
            "Berlin 68000 1992",
            "Richard Lang's program for the Mephisto Berlin 68000 (v0.03), from your ROM",
        ),
        "berl16a" => (
            "Berlin 68000 (v0.02) 1992",
            "Richard Lang's program for the Mephisto Berlin 68000 (v0.02), from your ROM",
        ),
        "gen32" => (
            "Genius 68030 1993",
            "Richard Lang's program for the Mephisto Genius 68030 module (v4.01), from your ROM",
        ),
        "gen32a" => (
            "Genius 68030 (v4.00) 1993",
            "Richard Lang's program for the Mephisto Genius 68030 module (v4.00), from your ROM",
        ),
        "montreal" => (
            "Montreal 1993",
            "Richard Lang's Roma program for the Mephisto Montreal 68000, from your ROM",
        ),
        "berlinp" => (
            "Berlin Professional 1994",
            "Richard Lang's program, the Genius's, for the Mephisto Berlin Professional 68020, from your ROM",
        ),
        "lond16" => (
            "London 16 Bit 1996",
            "Richard Lang's London program, the upgrade for the Mephisto 16 Bit modules, from your ROM",
        ),
        "lond32" => (
            "London 32 Bit 1996",
            "Richard Lang's London program, the upgrade for the Mephisto 32 Bit modules, from your ROM",
        ),
        "lond32t" => (
            "London 68030 1996",
            "Richard Lang's London program on the Mephisto 68030 tournament machine (home version), from your ROM",
        ),
        "lond32t8" => (
            "TM London 1996",
            "Richard Lang's London program on the Mephisto tournament machine (50 MHz, 8 MB), from your ROM",
        ),
        "gen32l" => (
            "Genius 68030 (London) 1996",
            "Richard Lang's London program, the upgrade for the Mephisto Genius 68030 module, from your ROM",
        ),
        "berl16l" => (
            "Berlin 68000 (London) 1996",
            "Richard Lang's London program, the upgrade for the Mephisto Berlin 68000, from your ROM",
        ),
        "berlinpl" => (
            "Berlin Professional (London) 1996",
            "Richard Lang's London program, the upgrade for the Mephisto Berlin Professional, from your ROM",
        ),
        "fex68k" => (
            "Excel 68000 1987",
            "Dan and Kathe Spracklen's program for the Fidelity Excel 68000, from your ROM",
        ),
        "fex68ka" => (
            "Excel 68000 (2) 1987",
            "Another dump of the Spracklens' program for the Fidelity Excel 68000, from your ROM",
        ),
        "fex68kb" => (
            "Excel 68000 (3) 1987",
            "A third dump of the Spracklens' program for the Fidelity Excel 68000, from your ROM",
        ),
        "fdes2000d" => (
            "Designer 2000 Display 1988",
            "Dan and Kathe Spracklen's program for the Fidelity Designer 2000 Display, from your ROM",
        ),
        "fdes2100d" => (
            "Designer 2100 Display 1988",
            "Dan and Kathe Spracklen's program for the Fidelity Designer 2100 Display, with its opening book, from your ROM",
        ),
        "fdes2100da" => (
            "Designer 2100 Display (2) 1988",
            "Dan and Kathe Spracklen's program for the Fidelity Designer 2100 Display, with another book ROM, from your ROM",
        ),
        "fex68km2" => (
            "Excel Mach II 1988",
            "Dan and Kathe Spracklen's program for the Fidelity Excel 68000 Mach II, from your ROM",
        ),
        "fex68km2a" => (
            "Excel Mach II (2) 1988",
            "Dan and Kathe Spracklen's program for the Fidelity Excel 68000 Mach II, another dump, from your ROM",
        ),
        "fex68km3" => (
            "Excel Mach III 1988",
            "Dan and Kathe Spracklen's program for the Fidelity Excel 68000 Mach III Master 2265, from your ROM",
        ),
        "fex68km3a" => (
            "Excel Mach III (2) 1988",
            "Dan and Kathe Spracklen's program for the Fidelity Excel 68000 Mach III Master 2265, another dump, from your ROM",
        ),
        "fex68km3b" => (
            "Excel Mach III (3) 1988",
            "Dan and Kathe Spracklen's program for the Fidelity Excel 68000 Mach III Master 2265, a third dump, from your ROM",
        ),
        "feagv4" => (
            "Elite Avant Garde 2265 1989",
            "Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde 2265, from your ROM",
        ),
        "feagv4a" => (
            "Elite Avant Garde 2265 (2) 1989",
            "Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde 2265, another dump, from your ROM",
        ),
        "feagv4b" => (
            "Elite Avant Garde 2265 (3) 1989",
            "Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde 2265, a third dump, from your ROM",
        ),
        "feagv5" => (
            "Elite Avant Garde V5 1989",
            "The Spracklens' program on the Fidelity Elite Avant Garde V5's two 68000s, from your ROM",
        ),
        "feagv7" => (
            "Elite Avant Garde 2325 1989",
            "Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde 2325 on a 68020, from your ROM",
        ),
        "feagv7a" => (
            "Elite Avant Garde 2325 (2) 1989",
            "Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde 2325, another dump, from your ROM",
        ),
        "feagv7b" => (
            "Elite Avant Garde 2325 (3) 1989",
            "Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde 2325, a third dump, from your ROM",
        ),
        "feagv7c" => (
            "Elite Avant Garde 2325 (4) 1989",
            "Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde 2325, a fourth dump, from your ROM",
        ),
        "fdes2265" => (
            "Designer Mach III 1989",
            "Dan and Kathe Spracklen's program for the Fidelity Designer Mach III Master 2265, from your ROM",
        ),
        "fdes2265a" => (
            "Designer Mach III (2) 1989",
            "Dan and Kathe Spracklen's program for the Fidelity Designer Mach III Master 2265, another dump, from your ROM",
        ),
        "fex68km4" => (
            "Excel Mach IV 1989",
            "Dan and Kathe Spracklen's program for the Fidelity Excel 68020 Mach IV Master 2325, from your ROM",
        ),
        "fex68km4a" => (
            "Excel Mach IV (2) 1989",
            "Dan and Kathe Spracklen's program for the Fidelity Excel 68020 Mach IV Master 2325, another dump, from your ROM",
        ),
        "feagv10" => (
            "Elite Avant Garde V10 1990",
            "The Spracklens' program for the Fidelity Elite Avant Garde V10 on a 68040, from your ROM",
        ),
        "fdes2325" => (
            "Designer Mach IV 1991",
            "Dan and Kathe Spracklen's program for the Fidelity Designer Mach IV 68020 Master 2325, from your ROM",
        ),
        "premiere" => (
            "Elite Premiere 1992",
            "Richard Lang's Vancouver program for the Fidelity Elite Premiere, from your ROM",
        ),
        "feagv11" => (
            "Elite Avant Garde V11 2001",
            "Wilfried Bucke's 68060 Fidelity Elite Avant Garde, with the Spracklens' V10 program, from your ROM",
        ),
        "diablo68" => (
            "Diablo 68000 1991",
            "David Kittinger's program for the Novag Diablo 68000, from your ROM",
        ),
        "diablo68a" => (
            "Diablo 68000 (2) 1991",
            "David Kittinger's program for the Novag Diablo 68000, another dump, from your ROM",
        ),
        "diablo68b" => (
            "Diablo 68000 (3) 1991",
            "David Kittinger's program for the Novag Diablo 68000, a third dump, from your ROM",
        ),
        "diablo68c" => (
            "Diablo 68000 (4) 1991",
            "David Kittinger's program for the Novag Diablo 68000, a fourth dump, from your ROM",
        ),
        "scorpio68" => (
            "Scorpio 68000 1991",
            "David Kittinger's program for the Novag Scorpio 68000, from your ROM",
        ),
        "sphinx40" => (
            "Sphinx 40 1987",
            "Mark Taylor's Cyrus 68K, with advice from David Levy, for the CXG Sphinx 40, from your ROM",
        ),
        "chmate" => (
            "Chessmate 1978",
            "Peter Jennings's MicroChess, improved, for the Commodore Chessmate, from your ROM",
        ),
        "prodigy" => (
            "Destiny Prodigy 1982",
            "Morphy, after Sargon 2.5, for the Applied Concepts Destiny Prodigy, from your ROM",
        ),
        "ssystem3" => (
            "Super System III 1979",
            "Mike Johnson's program (Philidor Software) for the SciSys Chess Champion Super System III, from your ROM",
        ),
        "ssystem4" => (
            "Super System IV 1980",
            "Mike Johnson's program (Philidor Software) for the SciSys Chess Champion Super System IV, from your ROM",
        ),
        "intchess" => (
            "Intelligent Chess 1980",
            "Intelligent Games' program for their Intelligent Chess, made by SciSys, from your ROM",
        ),
        "cncchess2" => (
            "Computer Chess (Conic) 1980",
            "The program of Conic's Computer Chess (model 7012), from your ROM",
        ),
        "schess" => (
            "Sensor Chess 1981",
            "Julio Kaplan and Craig Barnes's program for the SciSys Sensor Chess, from your ROM",
        ),
        "ccmk5" => (
            "Mark V 1981",
            "David Broughton and Mark Taylor's program (Philidor Software) for the SciSys Chess Champion Mark V, from your ROM",
        ),
        "prschess" => (
            "President Chess 1982",
            "Julio Kaplan and Craig Barnes's program for the SciSys President Chess, from your ROM",
        ),
        "compan" => (
            "Chess Companion 1982",
            "Julio Kaplan and Craig Barnes's program for the SciSys Chess Companion, from your ROM",
        ),
        "ccmk6" => (
            "Mark VI/Philidor 1982",
            "David Broughton and Mark Taylor's program (Philidor Software) for the SciSys Chess Champion Mark VI, from your ROM",
        ),
        "conc" => (
            "Conchess 1982",
            "Ulf Rathsman's program for the Conchess standard module, from your ROM",
        ),
        "conca" => (
            "Conchess (2) 1982",
            "Ulf Rathsman's program for the Conchess standard module, another dump, from your ROM",
        ),
        "sstar28k" => (
            "Superstar 28K 1983",
            "Julio Kaplan and Craig Barnes's program for the SciSys Superstar 28K, from your ROM",
        ),
        "concgla" => (
            "Princhess Glasgow 1984",
            "Ulf Rathsman's Glasgow for the Conchess Princhess, from your ROM",
        ),
        "concglap" => (
            "Plymate Glasgow Plus 1984",
            "Ulf Rathsman's Glasgow Plus for the Conchess Plymate, from your ROM",
        ),
        "concglapa" => (
            "Plymate Glasgow Plus (2) 1984",
            "Ulf Rathsman's Glasgow Plus for the Conchess Plymate, another dump, from your ROM",
        ),
        "tstar432" => (
            "Turbostar 432 1985",
            "Julio Kaplan and Craig Barnes's program for the SciSys Kasparov Turbostar 432, from your ROM",
        ),
        "tstar432a" => (
            "Turbostar 432 (2) 1985",
            "Julio Kaplan and Craig Barnes's program for the SciSys Kasparov Turbostar 432, dumped from a Superstar 36K, from your ROM",
        ),
        "tstar432b" => (
            "Turbostar 432 (3) 1985",
            "Julio Kaplan and Craig Barnes's program for the SciSys Kasparov Turbostar 432, another dump, from your ROM",
        ),
        "concams" => (
            "Plymate Amsterdam 1985",
            "Ulf Rathsman's Amsterdam for the Conchess Plymate, from your ROM",
        ),
        "concams5" => (
            "Plymate Amsterdam 5.5 MHz 1985",
            "Ulf Rathsman's Amsterdam for the Conchess Plymate, its 5.5 MHz module, from your ROM",
        ),
        "stratos" => (
            "Stratos 1987",
            "Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Stratos, from your ROM",
        ),
        "stratosa" => (
            "Stratos (2) 1987",
            "Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Stratos, another revision, from your ROM",
        ),
        "tkinga" => (
            "Turbo King 1988",
            "Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Turbo King (version B), from your ROM",
        ),
        "tkingb" => (
            "Turbo King (2) 1988",
            "Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Turbo King (version B, another revision), from your ROM",
        ),
        "cc2150" => (
            "Chess Champion 2150 1988",
            "Julio Kaplan and Craig Barnes's program for the Chess Champion 2150, made by Saitek, from your ROM",
        ),
        "coronaa" => (
            "Corona 1988",
            "Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Corona (version C), from your ROM",
        ),
        "coronab" => (
            "Corona (2) 1988",
            "Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Corona (version C, another revision), from your ROM",
        ),
        "simultanoa" => (
            "Simultano B 1989",
            "Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Simultano (version B), from your ROM",
        ),
        "simultano" => (
            "Simultano 1989",
            "Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Simultano (version C), from your ROM",
        ),
        "tking" => (
            "Turbo King II 1990",
            "Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Turbo King (version D), from your ROM",
        ),
        "corona" => (
            "Corona II 1990",
            "Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Corona (version D+), from your ROM",
        ),
        "concvicp" => (
            "Plymate Victoria 1990",
            "Ulf Rathsman's Victoria for the Conchess Plymate (prototype), from your ROM",
        ),
        "csc" => (
            "Champion Sensory Challenger 1981",
            "Dan and Kathe Spracklen's program for the Fidelity Champion Sensory Chess Challenger, from your ROM",
        ),
        "csce" => (
            "Elite Champion Challenger 1981",
            "The Spracklens' program for the Fidelity Elite Champion Challenger, from your ROM",
        ),
        "cscet" => (
            "Elite Champion Travemünde 1981",
            "The Fidelity Elite Champion that won the 1981 world championship in Travemünde, from your ROM",
        ),
        "fpres" => (
            "Prestige 1982",
            "Dan and Kathe Spracklen's program for the Fidelity Prestige Challenger, from your ROM",
        ),
        "fpresa" => (
            "Prestige (set 2) 1982",
            "Another set of the Fidelity Prestige Challenger's original program by Dan and Kathe Spracklen, from your ROM",
        ),
        "fpresb" => (
            "Prestige (set 3) 1982",
            "Another set of the Fidelity Prestige Challenger's original program by Dan and Kathe Spracklen, from your ROM",
        ),
        "fpresc" => (
            "Prestige (set 4) 1982",
            "Another set of the Fidelity Prestige Challenger's original program by Dan and Kathe Spracklen, from your ROM",
        ),
        "fpresd" => (
            "Prestige (set 5) 1982",
            "Another set of the Fidelity Prestige Challenger's original program by Dan and Kathe Spracklen, from your ROM",
        ),
        "fprese" => (
            "Prestige (set 6) 1982",
            "Another set of the Fidelity Prestige Challenger's original program by Dan and Kathe Spracklen, from your ROM",
        ),
        "fscc9b" => (
            "Sensory 9 (rev. B) 1982",
            "Dan and Kathe Spracklen's program for the Fidelity Sensory Chess Challenger \"9\", revision B, from your ROM",
        ),
        "fscc9c" => (
            "Sensory 9 (rev. C) 1982",
            "Dan and Kathe Spracklen's program for the Fidelity Sensory Chess Challenger \"9\", revision C, from your ROM",
        ),
        "fscc9" => (
            "Sensory 9 1982",
            "Dan and Kathe Spracklen's program for the Fidelity Sensory Chess Challenger \"9\" (rev. D), from your ROM",
        ),
        "super9cc" => (
            "Super 9 Sensory Challenger 1983",
            "The Elite A/S program on the Fidelity Super \"9\" Sensory Chess Challenger, from your ROM",
        ),
        "feas" => (
            "Elite A/S 1983",
            "Dan and Kathe Spracklen's program for the Fidelity Elite A/S Challenger, from your ROM",
        ),
        "fpresbu" => (
            "Prestige Budapest 1983",
            "The Spracklens' Budapest program for the Fidelity Prestige Challenger, from your ROM",
        ),
        "feasbu" => (
            "Elite A/S Budapest 1983",
            "The Spracklens' Budapest program for the Fidelity Elite A/S Challenger, from your ROM",
        ),
        "feasbua" => (
            "Elite A/S Budapest EWC 1983",
            "The Budapest program on the Fidelity Elite A/S model EWC (3.58 MHz), from your ROM",
        ),
        "fscc9ps" => (
            "Sensory 9 Playmatic S 1983",
            "Fidelity Deutschland's Sensory 9 on a board of magnets, from your ROM",
        ),
        "fpresgla" => (
            "Prestige Glasgow 1984",
            "The Spracklens' Glasgow program for the Fidelity Prestige Challenger, from your ROM",
        ),
        "feasgla" => (
            "Elite A/S Glasgow 1984",
            "The Spracklens' Glasgow program for the Fidelity Elite A/S Challenger, from your ROM",
        ),
        "feasglaa" => (
            "Elite A/S Glasgow (set 2) 1984",
            "The Spracklens' Glasgow program for the Fidelity Elite A/S Challenger, another set, from your ROM",
        ),
        "feasglab" => (
            "Elite A/S Glasgow (set 3) 1984",
            "The Spracklens' Glasgow program for the Fidelity Elite A/S Challenger, a third set, from your ROM",
        ),
        "fscc12a" => (
            "Sensory 12 1984",
            "The Spracklens' program for the Fidelity Sensory Chess Challenger \"12\", from your ROM",
        ),
        "felega" => (
            "Elegance AS12 1984",
            "The Spracklens' program for the Fidelity Elegance Chess Challenger (model AS12), from your ROM",
        ),
        "felega1" => (
            "Elegance AS12 (set 2) 1984",
            "The Spracklens' program for the Fidelity Elegance Chess Challenger (model AS12), another set, from your ROM",
        ),
        "felega2" => (
            "Elegance AS12 (set 3) 1984",
            "The Spracklens' program for the Fidelity Elegance Chess Challenger (model AS12), a third set, from your ROM",
        ),
        "felega3" => (
            "Elegance AS12 (set 4) 1984",
            "The Spracklens' program for the Fidelity Elegance Chess Challenger (model AS12), a fourth set, from your ROM",
        ),
        "feasx" => (
            "Elite A/S Experimental 1985",
            "A 5 MHz prototype of the Fidelity Elite A/S, from your ROM",
        ),
        "fexceld" => (
            "Excel Display 1987",
            "The Spracklens' 1987 Excellence program in the Fidelity Excel Display, from your ROM",
        ),
        "fexcelv" => (
            "Voice Excellence 1987",
            "The Spracklens' 1987 Excellence program in the Fidelity Voice Excellence, from your ROM",
        ),
        "fexcelpa" => (
            "Par Excellence (set 2) 1986",
            "Another ROM of the Fidelity Par Excellence, from your ROM",
        ),
        "feag" => (
            "Elite Avant Garde 1986",
            "The Spracklens' program for the Fidelity Elite Avant Garde (model 6081), from your ROM",
        ),
        "feagpriv" => (
            "Elite Private Line 1986",
            "Fidelity Deutschland's conversion of the Elite Avant Garde, from your ROM",
        ),
        "feag2100" => (
            "Elite Avant Garde 2100 1986",
            "The Spracklens' program for the Fidelity Elite Avant Garde 2100, from your ROM",
        ),
        "feag2100a" => (
            "Elite Avant Garde 2100 (set 2) 1986",
            "The Spracklens' program for the Fidelity Elite Avant Garde 2100, another set, from your ROM",
        ),
        "feleg" => (
            "Elegance 1986",
            "The Spracklens' program for the Fidelity Elegance Chess Challenger (model 6085), from your ROM",
        ),
        "fscc12" => (
            "Sensory 12 B 1986",
            "The Spracklens' program for the Fidelity Sensory Chess Challenger \"12 B\" (model 6086), from your ROM",
        ),
        "chesstera" => (
            "Chesster 1990",
            "Fidelity's talking Chesster Challenger, from your ROM",
        ),
        "chesster" => (
            "Chesster 1.3 1990",
            "Fidelity's talking Chesster Challenger, version 1.3, from your ROM",
        ),
        "kishona" => (
            "Kishon Chesster 2.2 1991",
            "The German Kishon Chesster (Fidelity), version 2.2, from your ROM",
        ),
        "kishon" => (
            "Kishon Chesster 2.3 1991",
            "The German Kishon Chesster (Fidelity), version 2.3, from your ROM",
        ),
        "compan2" => (
            "Chess Companion II 1983",
            "Kaare Danielsen's LogiChess for the SciSys Chess Companion II, from your ROM",
        ),
        "expchess" => (
            "Explorer Chess 1983",
            "Kaare Danielsen's LogiChess for the SciSys Explorer Chess, from your ROM",
        ),
        "turbo16k" => (
            "Turbo 16K 1986",
            "Julio Kaplan and Craig Barnes's program for the SciSys Kasparov Turbo 16K, from your ROM",
        ),
        "t1850" => (
            "1850 Table Chess 1986",
            "Julio Kaplan and Craig Barnes's 16-level program for Tandy's 1850 Deluxe Table Chess, made by SciSys, from your ROM",
        ),
        "leonardob" => (
            "Leonardo 1.0 1986",
            "Julio Kaplan and Craig Barnes's program for the SciSys Kasparov Leonardo (version 1.0), from your ROM",
        ),
        "leonardoa" => (
            "Leonardo 1.2 1986",
            "Julio Kaplan and Craig Barnes's program for the SciSys Kasparov Leonardo (version 1.2), from your ROM",
        ),
        "leonardo" => (
            "Leonardo 1.4 1986",
            "Julio Kaplan and Craig Barnes's program for the SciSys Kasparov Leonardo, from your ROM",
        ),
        "turbos24k" => (
            "Turbo S-24K 1986",
            "Julio Kaplan and Craig Barnes's program for the SciSys Kasparov Turbo S-24K, from your ROM",
        ),
        "galileo" => (
            "Galileo 1988",
            "Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Galileo, from your ROM",
        ),
        "conquist" => (
            "Conquistador 1988",
            "Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Conquistador, from your ROM",
        ),
        "renaissa" => (
            "Renaissance 1989",
            "Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Renaissance, from your ROM",
        ),
        "renaissaa" => (
            "Renaissance (2) 1989",
            "Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Renaissance, second ROM, from your ROM",
        ),
        "renaissab" => (
            "Renaissance (3) 1989",
            "Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Renaissance, third ROM, from your ROM",
        ),
        "constjr" => (
            "Constellation Junior 1985",
            "David Kittinger's program for the Novag Constellation Junior, from your ROM",
        ),
        "nvip" => (
            "VIP 1987",
            "David Kittinger's program for the Novag VIP, a keypad machine, from your ROM",
        ),
        "nprimo" => (
            "Primo 1987",
            "David Kittinger's program for the Novag Primo, from your ROM",
        ),
        "accord" => (
            "Accord 1987",
            "David Kittinger's program for the Novag Accord, from your ROM",
        ),
        "supremo" => (
            "Supremo 1988",
            "David Kittinger's program for the Novag Supremo, from your ROM",
        ),
        "nsvipc" => (
            "Super VIP 1.01 1989",
            "David Kittinger's program for the Novag Super VIP (version 1.01), from your ROM",
        ),
        "nsvipb" => (
            "Super VIP 1.03 1989",
            "David Kittinger's program for the Novag Super VIP (version 1.03), from your ROM",
        ),
        "nsvipa" => (
            "Super VIP 3.6 1989",
            "David Kittinger's program for the Novag Super VIP (version 3.6), from your ROM",
        ),
        "nsvip" => (
            "Super VIP 3.7 1989",
            "David Kittinger's program for the Novag Super VIP, from your ROM",
        ),
        "mentor16" => (
            "Mentor 16 1989",
            "David Kittinger's program for the Novag Mentor 16, from your ROM",
        ),
        "beluga" => (
            "Beluga 1990",
            "David Kittinger's program for the Novag Beluga, from your ROM",
        ),
        "nsnova" => (
            "Super Nova 1990",
            "David Kittinger's program for the Novag Super Nova, from your ROM",
        ),
        "nsnovaa" => (
            "Super Nova (2) 1990",
            "David Kittinger's program for the Novag Super Nova, second ROM, from your ROM",
        ),
        "enterp" => (
            "Enterprise S 1984",
            "Kaare Danielsen's LogiChess for the CXG Enterprise \"S\" by Newcrest, from your ROM",
        ),
        "senterp" => (
            "Super Enterprise 1986",
            "Kaare Danielsen's program for CXG's Super Enterprise (model 210), from your ROM",
        ),
        "senterpc" => (
            "Super Enterprise 210.C 1986",
            "Kaare Danielsen's program for CXG's Super Enterprise (model 210.C), from your ROM",
        ),
        "scprof" => (
            "Chess Professor 1989",
            "Frans Morsch's program for CXG's Sphinx Chess Professor, from your ROM",
        ),
        "y301xl" => (
            "301 XL 1988",
            "Intelligent Chess Software's program for the Yeno 301 XL, from your ROM",
        ),
        "y416xl" => (
            "416 XL 1989",
            "Frans Morsch's program for the Yeno 416 XL, from your ROM",
        ),
        "europa" => (
            "Europa 1988",
            "Frans Morsch's single-chip program for the Mephisto Europa, from your ROM",
        ),
        "triomphe" => (
            "Triomphe 1985",
            "Intelligent Chess Software's program for the Chess King Triomphe, from your ROM",
        ),
        "cmpchess" => (
            "CompuChess 1977",
            "DataCash Systems' program for the CompuChess, played by its keys, from your ROM",
        ),
        "ccmk1" => (
            "MK I 1978",
            "CompuChess's program in Novag's Chess Champion MK I, from your ROM",
        ),
        "cmpchess2" => (
            "CompuChess Second Edition 1978",
            "DataCash Systems' program for the CompuChess Second Edition, from your ROM",
        ),
        "borisa" => (
            "Boris rev. 00 1978",
            "Applied Concepts' first program for Boris, played by its keys, from your ROM",
        ),
        "boris" => (
            "Boris 1978",
            "Applied Concepts' program for Boris (rev. 01), played by its keys, from your ROM",
        ),
        "borisdpl" => (
            "Boris Diplomat 1979",
            "Applied Concepts' program for the Boris Diplomat, played by its keys, from your ROM",
        ),
        "cncchess" => (
            "Computer Chess 7011 1979",
            "Conic's reworked CompuChess Second Edition for its Computer Chess (model 7011), from your ROM",
        ),
        "chesstrv" => (
            "Chess Traveler 1980",
            "Philidor Software's program for SciSys's Chess Traveler (Novag Pocket Chess), from your ROM",
        ),
        "ccdelta1" => (
            "Delta-1 1980",
            "SciSys's rework of Boris Master for the Chess Champion Delta-1, from your ROM",
        ),
        "cp2000" => (
            "Chess Partner 2000 1980",
            "Philidor Software's program for SciSys's Chess Partner 2000, from your ROM",
        ),
        "mchess" => (
            "Computer Chess (Teletape) 1980",
            "Julio Kaplan's Teletape Productions program for Mattel's Computer Chess, from your ROM",
        ),
        "exechess" => (
            "Executive Chess 1981",
            "Philidor Software's program for SciSys's Executive Chess, from your ROM",
        ),
        "tchess" => (
            "Electronic Chess 1981",
            "Tryom's Electronic Chess program, from your ROM",
        ),
        "chesstrvi" => (
            "Intercontinental Traveler 1982",
            "Philidor Software's program for SciSys's Chess Intercontinental Traveler, from your ROM",
        ),
        "nmicro" => (
            "Micro Chess 1981",
            "Novag's Micro Chess program, from your ROM",
        ),
        "nmicro2" => (
            "Micro II 1982",
            "Heuristic Software's program for the Novag Micro II, from your ROM",
        ),
        "mephisto" => (
            "Nitsche-Henne I 1980",
            "Thomas Nitsche and Elmar Henne's program for the first Mephisto, from your ROM",
        ),
        "mephistoa" => (
            "Nitsche-Henne I (2) 1980",
            "Thomas Nitsche and Elmar Henne's program for the first Mephisto, second ROM set, from your ROM",
        ),
        "mephisto1x" => (
            "Nitsche-Henne 1X 1981",
            "Thomas Nitsche and Elmar Henne's program for the Mephisto 1X, from your ROM",
        ),
        "mephisto2" => (
            "Nitsche-Henne II 1981",
            "Thomas Nitsche and Elmar Henne's program for the Mephisto II, from your ROM",
        ),
        "mephisto2a" => (
            "Nitsche-Henne II (2) 1981",
            "Thomas Nitsche and Elmar Henne's program for the Mephisto II, set 2, from your ROM",
        ),
        "mephisto2b" => (
            "Nitsche-Henne II (3) 1981",
            "Thomas Nitsche and Elmar Henne's program for the Mephisto II, set 3, from your ROM",
        ),
        "mephistoe2o" => (
            "ESB II (ESB II board) 1981",
            "Thomas Nitsche and Elmar Henne's program for the first Mephisto ESB II, from your ROM",
        ),
        "mephistoe2" => (
            "ESB II 1981",
            "Thomas Nitsche and Elmar Henne's program for the Mephisto ESB II (ESB 6000 board), from your ROM",
        ),
        "mephistoe2a" => (
            "ESB II (2) 1981",
            "Thomas Nitsche and Elmar Henne's program for the Mephisto ESB II, set 2, from your ROM",
        ),
        "mephistoj" => (
            "Junior 1982",
            "Thomas Nitsche and Elmar Henne's program for the Mephisto Junior, from your ROM",
        ),
        "mephisto3" => (
            "Nitsche-Henne III 1983",
            "Thomas Nitsche and Elmar Henne's program for the Mephisto III, on its ESB 6000 board, from your ROM",
        ),
        "mephisto3a" => (
            "Nitsche-Henne III (2) 1983",
            "Thomas Nitsche and Elmar Henne's program for the Mephisto III, set 2, from your ROM",
        ),
        "mephisto3b" => (
            "Nitsche-Henne III (3) 1983",
            "Thomas Nitsche and Elmar Henne's program for the Mephisto III, set 3, from your ROM",
        ),
        "mephisto3c" => (
            "Nitsche-Henne III (4) 1983",
            "Thomas Nitsche and Elmar Henne's program for the Mephisto III, set 4, from your ROM",
        ),
        "mephisto3d" => (
            "Nitsche-Henne III (5) 1983",
            "Thomas Nitsche and Elmar Henne's program for the Mephisto III, set 5, from your ROM",
        ),
        "mm1" => (
            "MM I 1983",
            "Thomas Nitsche and Elmar Henne's program for the Mephisto MM I modular, from your ROM",
        ),
        "mm1a" => (
            "MM I (A) 1983",
            "Thomas Nitsche and Elmar Henne's program for the Mephisto MM I modular, version A, from your ROM",
        ),
        "mmirage" => (
            "Mirage 1984",
            "Thomas Nitsche and Elmar Henne's program for the Mephisto Mirage, from your ROM",
        ),
        "miniscc" => (
            "Mini Sensory II 1982",
            "Ron Nelson's program for the Fidelity Mini Sensory Chess Challenger (MCS-48 version), from your ROM",
        ),
        "classica" => (
            "Classic CC8 1985",
            "Ron Nelson's program for the Fidelity Classic (model CC8), from your ROM",
        ),
        "classic" => (
            "Classic 1986",
            "Ron Nelson's program for the Fidelity Classic (model 6079), also the Gambit's, from your ROM",
        ),
        "gambitv" => (
            "Gambit Voice 1987",
            "Ron Nelson's program for the Fidelity Gambit Voice, from your ROM",
        ),
        "feldo" => (
            "Eldorado 1990",
            "Ron Nelson's program for the Fidelity Eldorado Chess Challenger, made by CXG, from your ROM",
        ),
        "im01" => (
            "IM-01 1986",
            "The program of Svetlana's Soviet Elektronika IM-01, from your ROM",
        ),
        "im01t" => (
            "IM-01T 1991",
            "The improved program of Svetlana's Elektronika IM-01T, from your ROM",
        ),
        "im05" => (
            "IM-05 1993",
            "The program of Svetlana's Elektronika IM-05, from your ROM",
        ),
        "debutm" => (
            "Mirage (Debut-M) 1994",
            "Vladimir Rybinkin's Mirage program for Energopribor's Debut-M, from your ROM",
        ),
        "chesskng" => (
            "Chess King 1994",
            "The chess program of I-Star's Chess King handheld, from your ROM",
        ),
        "cc1" => (
            "Chess Challenger 1977",
            "Ron Nelson's program for the Fidelity Chess Challenger, the first chess computer sold, from your ROM",
        ),
        "cc3" => (
            "Chess Challenger 3 1977",
            "Ron Nelson's program for the Fidelity upgraded Chess Challenger (3 levels), from your ROM",
        ),
        "cc10a" => (
            "Chess Challenger 10 A 1978",
            "Ron Nelson's first program for the Fidelity Chess Challenger \"10\", from your ROM",
        ),
        "cc10" => (
            "Chess Challenger 10 B 1978",
            "Ron Nelson's program for the Fidelity Chess Challenger \"10\" (model CCX, rev. B), from your ROM",
        ),
        "cc10c" => (
            "Chess Challenger 10 C 1979",
            "Ron Nelson's program for the Fidelity Chess Challenger UCC10 (10 levels), from your ROM",
        ),
        "cc7a" => (
            "Chess Challenger 7 1979",
            "Ron Nelson's program for the Fidelity Chess Challenger \"7\" (revision B), from your ROM",
        ),
        "vcca" => (
            "Voice Chess Challenger A 1979",
            "Ron Nelson's program for the Fidelity Voice Chess Challenger, its first ROM (voice left out), from your ROM",
        ),
        "vcc" => (
            "Voice Chess Challenger 1979",
            "Ron Nelson's program for the Fidelity Voice Chess Challenger (voice left out), from your ROM",
        ),
        "cc7" => (
            "Chess Challenger 7 1980",
            "Ron Nelson's program for the Fidelity Chess Challenger \"7\", from your ROM",
        ),
        "avcc" => (
            "Advanced Voice Chess Challenger 1980",
            "Ron Nelson's program for the Fidelity Advanced Voice Chess Challenger (voice left out), from your ROM",
        ),
        "fscc8" => (
            "Sensory Chess Challenger 8 1980",
            "Ron Nelson's program for the Fidelity Sensory Chess Challenger \"8\", the first sensory board, from your ROM",
        ),
        "vsc" => (
            "Voice Sensory Chess Challenger 1980",
            "Ron Nelson's program for the Fidelity Voice Sensory Chess Challenger (voice left out), from your ROM",
        ),
        "sc2a" => (
            "SC 2 1981",
            "Fidelity's Chess Challenger 10 C program as patched for the GDR's Schachcomputer SC 2, its first ROM, from your ROM",
        ),
        "sc2" => (
            "SC 2 E 1981",
            "Fidelity's Chess Challenger 10 C program as patched for the GDR's Schachcomputer SC 2 (rev. E), from your ROM",
        ),
        "regence" => (
            "La Régence 1982",
            "Richard Lang's Cyrus for France Double R's La Régence, from your ROM",
        ),
        "chessmsta" => (
            "Chess-Master G-5003-500 1984",
            "Rüdiger Worbs and Dieter Schultze's program for the GDR's Chess-Master, on its first model (2.46 MHz), from your ROM",
        ),
        "chessmst" => (
            "Chess-Master 1984",
            "Rüdiger Worbs and Dieter Schultze's program for the GDR's Chess-Master, from your ROM",
        ),
        "chessmstdm" => (
            "Chess-Master Diamond 1987",
            "Rüdiger Worbs and Dieter Schultze's program for the GDR's Chess-Master Diamond, from your ROM",
        ),
        "slc1" => (
            "SLC 1 1989",
            "Dieter Scheuschner's Schach- und Lerncomputer SLC 1 kit, its program the Sensory Chess Challenger 8's, from your ROM",
        ),
        "ch2001" => (
            "Chess 2001 1984",
            "Richard Lang's Cyrus for the Newcrest (CXG) Chess 2001, from your ROM",
        ),
        "savant" => (
            "Savant 1981",
            "David Kittinger's MyChess for the Novag Savant, from your ROM",
        ),
        "savant2" => (
            "Savant II 1982",
            "David Kittinger's MyChess for the Novag Savant II, with its bigger opening book, from your ROM",
        ),
        "robotadv" => (
            "Chess Robot Adversary 1982",
            "David Kittinger's MyChess for the Novag Chess Robot Adversary, its moves made by its robot arm, from your ROM",
        ),
        "avrmax" => (
            "AVR-Max 2009",
            "H.G. Muller's micro-Max on Elektor's AVR-Max Chess Computer, from your ROM",
        ),
        "avrmaxg" => (
            "AVR-Max-Schachzwerg 2009",
            "H.G. Muller's micro-Max on Elektor's AVR-Max-Schachzwerg (German), from your ROM",
        ),
        "atm18mcc" => (
            "ATM18 Mini Chess 2009",
            "H.G. Muller's micro-Max on Elektor's ATM18 Mini Chess Computer, from your ROM",
        ),
        "cc2schach" => (
            "CC2-Schachzwerg 2009",
            "H.G. Muller's micro-Max on Elektor's CC2-Schachzwerg (German), from your ROM",
        ),
        "smchess" => (
            "Mini Chess 1981",
            "Mark Taylor's program for the SciSys Mini Chess, from your ROM",
        ),
        "tschess" => (
            "Travel Sensor Chess 1982",
            "Mark Taylor's program for the SciSys Travel Sensor Chess, from your ROM",
        ),
        _ => (
            "Turochamp 1948",
            "Turing and Champernowne's paper machine: for beginners",
        ),
    }
}
/// A machine whose ROM is not on the card, in place of its description.
pub const ROM_MISSING: &str = "Its ROM is not on the card: add yours with the FemtoChess installer";
pub const ELO: &str = "Elo";
pub const WHITE: &str = "White";
pub const BLACK: &str = "Black";
pub const RANDOM: &str = "Random";
pub const CLOCK: &str = "Clock";
pub const TOURNAMENT: &str = "Tournament";
pub const PER_MOVE: &str = "Per move";
pub const DEPTH: &str = "Depth";
pub const NODES: &str = "Nodes";
pub const A_MOVE: &str = "a move";
/// The clock screen's modes, in [`femtochess_core::preferences::CADENCES`]'s order.
pub const CLOCK_MODES: [&str; 5] = ["Game", "Tourn.", "Move", "Depth", "Nodes"];
pub const MAIAS_TIME: &str = "Maia's thinking time";
pub const HUMAN_TIME: &str = "As a human would, from the clock";
pub const INSTANT: &str = "At once";
/// The settings' row of the vintage machines' speed, and its values.
pub const VINTAGE_TIME: &str = "Vintage machines";
pub const VINTAGE_LIVE: &str = "Always on, thinking on your time";
pub const VINTAGE_REAL: &str = "Real time, off on your time";
pub const VINTAGE_FAST: &str = "As fast as possible";

/// The vintage machines' speed, as the settings' row shows it.
pub fn vintage_speed(speed: femtochess_core::preferences::VintageSpeed) -> &'static str {
    use femtochess_core::preferences::VintageSpeed;
    match speed {
        VintageSpeed::Live => VINTAGE_LIVE,
        VintageSpeed::Real => VINTAGE_REAL,
        VintageSpeed::Fast => VINTAGE_FAST,
    }
}
pub const OPENING_BOOK: &str = "Opening book";
pub const NO_BOOK: &str = "No book";
pub const NOT_FOR_MAIA: &str = "not used by Maia";
pub const NO_BOOKS_ON_CARD: &str = "None on the card";

/// Why what needs a part is greyed: the device has none.
pub fn part_absent(part: femtochess_platform::Part) -> &'static str {
    use femtochess_platform::Part;
    match part {
        Part::Eboard => "No e-board link on this device",
        Part::Card => "No SD card",
        Part::Ble => "No Bluetooth on this device",
        Part::Wifi => "No Wi-Fi on this device",
        Part::AudioOut => "No sound on this device",
        Part::Microphone => "No microphone on this device",
    }
}

/// Why what needs a part is greyed: the device has it, but it did not start.
pub fn part_failed(part: femtochess_platform::Part) -> &'static str {
    use femtochess_platform::Part;
    match part {
        Part::Eboard => "The e-board's USB port did not start",
        Part::Card => "The SD card could not be read",
        Part::Ble => "Bluetooth did not start",
        Part::Wifi => "The radio module did not start",
        Part::AudioOut => "The sound chip did not start",
        Part::Microphone => "The microphones did not start",
    }
}

/// A choice kept that the device cannot use now: "Study PC · No Wi-Fi on this device".
pub fn kept_unused(choice: &str, why: &str) -> String {
    format!("{choice} · {why}")
}
pub const WIFI: &str = "Wi-Fi";
pub const CHECKING_WIFI: &str = "Looking for your network…";
pub const NOT_SET_UP: &str = "Not set up";
pub const NO_NETWORK_IN_RANGE: &str = "No network in range";
pub const SETTING_UP: &str = "Setting up…";
pub const ON_IT: &str = "connected";
pub const CONNECTING: &str = "Connecting…";
pub const OFFLINE: &str = "Offline";
pub const NONE_IN_RANGE: &str = "None of your networks is in range.";
pub const WIFI_WHY: &str = "Set up Wi-Fi with your phone, to play on Lichess without it.";
pub const SET_UP_A_NETWORK: &str = "Set up a network";
pub const ANOTHER_NETWORK: &str = "Another network";
pub const FORGET: &str = "Forget";
pub const SCAN_WITH_PHONE: &str = "Scan with your phone";
pub const SCAN_WIFI_HINT: &str = "It joins the board's network, then a page opens to choose yours.";
pub const ON_YOUR_PHONE: &str = "On your phone";
pub const CHOOSE_ON_PHONE: &str = "Choose your network on the page, and type its password.";
pub const TRY_AGAIN_ON_PHONE: &str = "Try again on your phone.";
pub const WRONG_PASSWORD: &str = "wrong password";
pub const NOT_IN_RANGE: &str = "not in range";
pub const NO_ADDRESS: &str = "no address from the network";

pub fn connecting_to(ssid: &str) -> String {
    format!("Connecting to {ssid}…")
}

pub fn could_not_join(ssid: &str, why: &str) -> String {
    format!("Could not join “{ssid}”: {why}.")
}

/// The board's own network, under the QR code.
pub fn own_network(network: &str, password: &str) -> String {
    format!("{network} · password {password}")
}

/// For a phone whose page did not open by itself.
pub fn page_address(address: &str) -> String {
    format!("No page? Open {address}")
}
pub const START: &str = "Start";
pub const SET_UP_POSITION: &str = "Set up a position";
pub const TO_MOVE_LABEL: &str = "To move";
pub const CASTLING: &str = "Castling";
pub const FLIP: &str = "Flip board";
/// "on the board" kept on one line (a no-break space).
pub const SETUP_HINT: &str = "Place the pieces on\u{a0}the board.";
pub const PHONE_APP: &str = "Phone app";
pub const CONNECTED: &str = "Connected";
pub const APP_ASKS: &str = "The app asks";
pub const PHONE_HINT: &str = "Play on the board: the app follows.";
pub const PHONE_LIGHTS: &str = "The board's lights, drawn here.";
pub const LICHESS: &str = "Lichess";
pub const SETTINGS: &str = "Settings";
pub const SOUND_AND_VOICE: &str = "Sound and voice";
pub const SOUNDS: &str = "Sounds";
pub const VOICE: &str = "Voice";
pub const SPEAKER: &str = "Speaker";
pub const MOVES_SAID: &str = "Moves said";
pub const OFF: &str = "Off";
pub const ESSENTIAL: &str = "Essential";
pub const ALL: &str = "All";
pub const MAN: &str = "Man";
pub const WOMAN: &str = "Woman";
pub const OPPONENTS: &str = "Opponent";
pub const BOTH_SIDES: &str = "Both";
pub const TRY: &str = "Try";
pub const NO_VOICE: &str = "no voice";

/// A book chosen on the board.
pub fn book_chosen(name: &str, maia: bool) -> String {
    if maia {
        format!("Book: {name} ({NOT_FOR_MAIA})")
    } else {
        format!("Book: {name}")
    }
}

/// "Maia 1500".
pub fn maia(elo: u32) -> String {
    format!("Maia {elo}")
}

/// A level chosen on the board.
pub fn level_chosen(level: &str) -> String {
    format!("Level: {level}")
}

/// A level asked of Gaia on the board.
pub const FULL_STRENGTH: &str = "Gaia plays at full strength";

/// An engine chosen on the board.
pub fn engine_chosen(name: &str) -> String {
    format!("Engine: {name}")
}

/// PicoChess's modes.
pub fn mode_name(mode: femtochess_core::commands::Mode) -> &'static str {
    use femtochess_core::commands::Mode;
    match mode {
        Mode::Normal => "Normal",
        Mode::PgnReplay => "PGN replay",
        Mode::Analysis => "Analysis",
        Mode::Kibitz => "Kibitz",
        Mode::Observe => "Observe",
        Mode::Ponder => "Ponder",
        Mode::Training => "Training",
        Mode::Remote => "Remote",
        Mode::Brain => "Brain",
    }
}

/// A mode chosen.
pub fn mode_chosen(mode: femtochess_core::commands::Mode) -> String {
    format!("Mode: {}", mode_name(mode))
}

/// A mode that does not exist yet.
pub fn mode_unavailable(mode: femtochess_core::commands::Mode) -> String {
    format!("{}: not available yet", mode_name(mode))
}

pub const SWITCHING_OFF: &str = "Switching off";
pub const RESTARTING: &str = "Restarting";

/// "English, a woman's voice".
pub fn voice_summary(language: &str, woman: bool) -> String {
    let who = if woman { "a woman's" } else { "a man's" };
    format!("{language}, {who} voice")
}

/// "Signed in as jromang".
pub fn signed_in_as(user: &str) -> String {
    format!("Signed in as {user}")
}
pub const SIGNED_IN: &str = "Signed in";
pub const SCAN: &str = "Scan with your phone";
pub const SCAN_HINT: &str = "Then tap Authorize on Lichess. Same Wi-Fi as the board.";
pub const CHECKING: &str = "Connecting to Lichess…";
pub const NOT_SIGNED_IN: &str = "Not signed in";
pub const SIGN_IN: &str = "Sign in";
pub const SIGN_OUT: &str = "Sign out";
pub const TRY_AGAIN: &str = "Try again";
pub const CANNOT_SIGN_IN: &str = "Could not sign in";
pub const READY_ONLINE: &str = "This board can play on Lichess.";
pub const LICHESS_AI: &str = "Lichess AI";
pub const CASUAL: &str = "Casual";
pub const RATED: &str = "Rated";
pub const NO_ENGINE_HELP: &str = "No engine help while you play online.";
pub const LOOKING: &str = "Looking for an opponent";
pub const STARTING: &str = "Starting the game";
pub const CANCEL: &str = "Cancel";
pub const ANONYMOUS: &str = "Anonymous";
pub const OFFER_DRAW: &str = "Offer draw";
pub const ACCEPT_DRAW: &str = "Accept draw";
pub const DRAW_OFFERED: &str = "Your opponent offers a draw";
pub const OPPONENT_GONE: &str = "Your opponent left the game";
pub const RESIGN: &str = "Resign";
pub const CONFIRM_RESIGN: &str = "Resign?";
pub const CONFIRM_RESIGN_HINT: &str = "Tap again to resign";
pub const ABORT: &str = "Abort";
pub const CLAIM_VICTORY: &str = "Claim win";
pub const CLAIM_HINT: &str = "Your opponent left: you can claim the win";
pub const RECONNECTING: &str = "Connection lost, reconnecting…";
/// The link to the board is lost: in a local game, the clock waits for it.
pub const BOARD_LOST: &str = "Board disconnected: the clock waits";
/// The link to the board is lost in an online game: the server's clock runs.
pub const BOARD_LOST_ONLINE: &str = "Board disconnected: your clock runs";
pub const CHALLENGE: &str = "Challenge";
pub const ACCEPT: &str = "Accept";
pub const DECLINE: &str = "Decline";
pub const RANDOM_COLOURS: &str = "Random colours";
pub const UNDO: &str = "Undo";
pub const UNDO_MY_MOVE: &str = "Undo my move";
pub const SET_UP: &str = "Set up";

/// "Lichess AI level 3".
pub fn ai_name(level: u8) -> String {
    format!("Lichess AI level {level}")
}

/// The AI on the game screens, where room is short: "AI level 3".
pub fn ai_short(level: u8) -> String {
    format!("AI level {level}")
}

/// "Level 3".
pub fn level(level: u8) -> String {
    format!("Level {level}")
}

/// Lichess's name for a clock's speed, from its estimated length (base + 40 increments).
pub fn speed(tc: femtochess_core::clock::TimeControl) -> &'static str {
    match tc.base.as_secs() + 40 * tc.increment.as_secs() {
        0..29 => "UltraBullet",
        29..179 => "Bullet",
        179..479 => "Blitz",
        479..1499 => "Rapid",
        _ => "Classical",
    }
}

/// "Casual · Rapid 10+5".
pub fn online_caption(rated: bool, tc: femtochess_core::clock::TimeControl) -> String {
    let mode = if rated { RATED } else { CASUAL };
    format!("{mode} · {} {}", speed(tc), tc.label())
}

/// "Your clock: 8:05".
pub fn your_clock(clock: &str) -> String {
    format!("Your clock: {clock}")
}

/// Why signing in to Lichess failed.
pub fn failure(why: &crate::Failure) -> String {
    match why {
        crate::Failure::Denied => "Access was refused on Lichess.".to_string(),
        crate::Failure::NoNetwork => "The board is not on a network.".to_string(),
        crate::Failure::Unreachable => "Lichess cannot be reached.".to_string(),
        crate::Failure::Refused(detail) => format!("Lichess: {detail}"),
    }
}

/// The board's sign-in page, for a computer: "On a computer: 192.168.1.20:8645".
pub fn or_open(address: &str) -> String {
    let short = address.trim_start_matches("http://").trim_end_matches('/');
    format!("On a computer: {short}")
}

/// What is wrong with a position, for the setup screen.
pub fn position_error(kinds: femtochess_core::shakmaty::PositionErrorKinds) -> String {
    use femtochess_core::shakmaty::PositionErrorKinds as K;
    let text = if kinds.contains(K::EMPTY_BOARD) {
        "The board is empty"
    } else if kinds.contains(K::MISSING_KING) {
        "A king is missing"
    } else if kinds.contains(K::TOO_MANY_KINGS) {
        "Too many kings"
    } else if kinds.contains(K::PAWNS_ON_BACKRANK) {
        "A pawn is on the first or last rank"
    } else if kinds.contains(K::OPPOSITE_CHECK) {
        "The side not to move is in check"
    } else if kinds.contains(K::IMPOSSIBLE_CHECK) {
        "This check cannot happen"
    } else if kinds.contains(K::TOO_MUCH_MATERIAL) {
        "Too many pieces"
    } else {
        "This position is not legal"
    };
    text.to_string()
}
pub const YOU_PLAY_WHITE: &str = "You play White";
pub const YOU_PLAY_BLACK: &str = "You play Black";
pub const CLOCKS_PAUSED: &str = "Clocks paused";
pub const FIX_THE_BOARD: &str = "Fix the board";
pub const PUT: &str = "Put";
pub const CLEAR: &str = "Clear";
pub const SET_UP_TITLE: &str = "Set up the pieces";
pub const SET_UP_HINT: &str = "Start position: you play White.\nTurned round: you play Black.";
/// A game a power cut interrupted, offered when the board is switched on again.
pub const INTERRUPTED_TITLE: &str = "Interrupted game";
pub const INTERRUPTED_HINT: &str = "Set up this position to go on, or:";
pub const RESUME: &str = "Resume";

/// The interrupted game: its move and the player's side.
pub fn interrupted_detail(move_number: u32, human: Color) -> String {
    let side = match human {
        Color::White => "White",
        Color::Black => "Black",
    };
    format!("Move {move_number} · you play {side}")
}

/// The set-up screen while the link to the board is lost.
pub const BOARD_LOST_SET_UP: &str = "Board disconnected.\nPlug it in to play.";

pub fn played(who: &str, move_number: u32) -> String {
    format!("{who} played · move {move_number}")
}

pub fn plays(who: &str) -> String {
    format!("{who} plays")
}

pub fn thinking(who: &str) -> String {
    format!("{who} is thinking…")
}

pub fn note(note: Note) -> String {
    match note {
        Note::NewGame => NEW_GAME.to_string(),
        Note::TakenBack(1) => "One move taken back".to_string(),
        Note::TakenBack(n) => format!("{n} moves taken back"),
        Note::OtherMoveAccepted => "Your move for the engine was kept".to_string(),
        Note::BoardFixed => "Board OK".to_string(),
        Note::BoardBack => "Board connected".to_string(),
        Note::GameResumed => "Game resumed".to_string(),
    }
}

pub fn game_end(end: GameEnd, human: Color) -> String {
    let outcome = match end.winner() {
        None => "draw",
        Some(winner) if winner == human => "you win",
        Some(_) => "you lose",
    };
    let reason = match end {
        GameEnd::Checkmate { .. } => "Checkmate",
        GameEnd::Stalemate => "Stalemate",
        GameEnd::InsufficientMaterial => "Insufficient material",
        GameEnd::Timeout { .. } => "Time",
        GameEnd::Resignation { .. } => "Resignation",
        GameEnd::Draw => return "Draw".to_string(),
        GameEnd::Abandoned { .. } => "Abandoned",
        GameEnd::Aborted => return "Game aborted".to_string(),
    };
    format!("{reason} · {outcome}")
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Pawn => "Pawn",
        Role::Knight => "Knight",
        Role::Bishop => "Bishop",
        Role::Rook => "Rook",
        Role::Queen => "Queen",
        Role::King => "King",
    }
}

/// The move as said aloud: "Knight f6", "d takes e5", "Castles kingside", ", check".
pub fn spoken(before: &Chess, m: Move) -> String {
    let mut text = match m {
        Move::Castle { .. } => match m.castling_side() {
            Some(CastlingSide::KingSide) => "Castles kingside".to_string(),
            _ => "Castles queenside".to_string(),
        },
        _ => {
            let to = m.to();
            match (m.role(), m.is_capture(), m.from()) {
                (Role::Pawn, true, Some(from)) => format!("{} takes {to}", from.file()),
                (Role::Pawn, false, _) => to.to_string(),
                (role, true, _) => format!("{} takes {to}", role_name(role)),
                (role, false, _) => format!("{} {to}", role_name(role)),
            }
        }
    };
    if let Some(role) = m.promotion() {
        text.push_str(&format!(", promotes to {}", role_name(role).to_lowercase()));
    }
    let mut after = before.clone();
    after.play_unchecked(m);
    if after.is_checkmate() {
        text.push_str(", checkmate");
    } else if after.is_check() {
        text.push_str(", check");
    }
    text
}

// Gaia watching, and the hint.
pub const DEPTH_LOWER: &str = "depth";
pub const THINKING_SHORT: &str = "thinking…";
pub const WHITE_TO_MOVE: &str = "White to move";
pub const BLACK_TO_MOVE: &str = "Black to move";
pub const HINT: &str = "Hint";
pub const ANALYSIS: &str = "Analysis";
/// Back to a game against the engine, from a mode where Gaia watches.
pub const PLAY: &str = "Play";
pub const CLOSE: &str = "Close";
pub const MODE: &str = "Mode";
pub const BEST_MOVE: &str = "Gaia's best move";

/// "Hint: ♘f3".
pub fn hint(san: &str) -> String {
    format!("{HINT}: {san}")
}

/// A mode that needs Gaia, without its network on the card.
pub fn needs_gaia(mode: femtochess_core::commands::Mode) -> String {
    format!("{}: needs Gaia's network", mode_name(mode))
}
/// The endgame tables, and their distance to zeroing (the next capture or pawn move).
pub const SYZYGY: &str = "Syzygy";
pub const DTZ: &str = "DTZ";
pub const LICHESS_CLOUD: &str = "Lichess cloud";
pub const GAMES: &str = "games";

// The player's rating.
pub const YOUR_RATING: &str = "Your rating";

/// Under Maia's Elo on the New game screen: "you 1720".
pub fn you_rated(elo: u32) -> String {
    format!("you {elo}")
}

/// The settings' row: "1600", "Lichess rapid 1720", "Maia's level".
pub fn rating_summary(rating: &crate::PlayerRating) -> String {
    match &rating.source {
        crate::RatingSource::Set => rating.elo.to_string(),
        crate::RatingSource::Lichess(pool) => format!("Lichess {pool} {}", rating.elo),
        crate::RatingSource::Maia => "Maia's level".to_string(),
    }
}

/// The opening tree's section of the analysis: "Players 1400–1599 · 1 234 games".
pub const PLAYERS: &str = "Players";

// The computers of the network, for their engines.
pub const COMPUTER_ENGINE: &str = "Computer engine";
pub const BOARD_ONLY: &str = "This board only";
pub const IN_USE: &str = "In use";
pub const IN_USE_NOT_FOUND: &str = "In use · not found now";
pub const PAIRED: &str = "Paired";
pub const TAP_TO_PAIR: &str = "Tap to pair";
pub const PAIRING: &str = "Pairing…";
pub const SEARCH_AGAIN: &str = "Search again";
pub const NO_COMPUTER: &str = "Start femtochess-bridge on a PC";

/// The pairing's code, as the computer shows it too: "Code 123 456".
pub fn pairing_code(code: &str) -> String {
    format!("Code {}", femtochess_remote::spaced(code))
}

/// Under the code: "Accept it on Study PC · tap to cancel".
pub fn accept_on(computer: &str) -> String {
    format!("Accept it on {computer} · tap to cancel")
}

pub fn not_paired(why: &str) -> String {
    format!("Not paired: {why}")
}

// The vintage machines' picker.
pub const RECENT: &str = "Recent";
pub const STRENGTH: &str = "Strength";
pub const MAKER: &str = "Maker";
/// The Strength tab: "near 1900 Elo".
pub const NEAR: &str = "near";
pub const BY_YEAR: &str = "by year";
/// The Maker tab's group of the makers of a single program, and of the programs without one.
pub const OTHER_MAKERS: &str = "Others";
/// At the end of the Maker tab: the brands name groups of machines, no more.
pub const NOT_AFFILIATED: &str =
    "Names and brands belong to their owners; FemtoChess is not affiliated with them.";
/// The Recent tab before any machine was chosen.
pub const NO_RECENT: &str = "The machines you choose show here; a star keeps one here.";
/// A program's version the picker offers first: the strongest, then the newest.
pub const RECOMMENDED: &str = "recommended";

/// The picker's title line: "103 on card", the programs it offers.
pub fn on_card(programs: usize) -> String {
    format!("{programs} on card")
}

/// A maker's line: "41 programs · 22 on the card".
pub fn maker_programs(programs: usize, on_card: usize) -> String {
    let programs = match programs {
        1 => "1 program".to_string(),
        n => format!("{n} programs"),
    };
    match on_card {
        0 => format!("{programs} · none on the card"),
        n => format!("{programs} · {n} on the card"),
    }
}

/// The heading of a maker's programs without their ROM: "Not on the card · 19".
pub fn not_on_card(programs: usize) -> String {
    format!("Not on the card · {programs}")
}

/// A program's strength, from the catalogue: "≈2040".
pub fn about_elo(elo: u16) -> String {
    format!("≈{elo}")
}

/// A vintage program's level, on its own: "Level 3".
pub fn level_number(n: u8) -> String {
    format!("Level {n}")
}

/// How long a vintage program's level thinks: "30 s a move", "40 moves in 2 h".
pub fn vintage_pace(pace: femtochess_core::preferences::Pace) -> String {
    use femtochess_core::preferences::Pace;
    match pace {
        Pace::Move(s) if s < 60 || s % 60 != 0 => format!("{s} s a move"),
        Pace::Move(s) => format!("{} min a move", s / 60),
        Pace::Game(m) => format!("{m} min a game"),
        Pace::Moves(moves, minutes) if minutes % 60 == 0 => {
            format!("{moves} moves in {} h", minutes / 60)
        }
        Pace::Moves(moves, minutes) => format!("{moves} moves in {minutes} min"),
    }
}

// The date and time (#170).
/// The top bar's name, when the time is not shown there.
pub const NAME: &str = "FemtoChess";
pub const DATE_AND_TIME: &str = "Date and time";
pub const TIME_ZONE: &str = "Time zone";
pub const TIME: &str = "Time";
pub const FORMAT: &str = "Format";
pub const CLOCK_AT_REST: &str = "Clock at rest";
pub const IN_THE_TOP_BAR: &str = "In the top bar";
pub const TIME_AND_DATE: &str = "Time and date";
/// Where the time came from, after it: "14:32 · from the network".
pub const FROM_NETWORK: &str = "from the network";
pub const SET_BY_HAND: &str = "set by hand";
pub const NOT_SET: &str = "not set yet";
/// The time while it is not known.
pub const UNKNOWN_TIME: &str = "--:--";
pub const TIME_NOT_SET: &str = "Time not set yet";
pub const SETS_ITSELF: &str = "It sets itself once Wi-Fi is on";
pub const SET_IT_BY_HAND: &str = "Set it by hand";
pub const MOVE_OR_TOUCH: &str = "Move a piece or touch to start";
pub const BOARD_DISCONNECTED: &str = "Board disconnected";
pub const SET_THE_TIME: &str = "Set the time";
/// Keeps the time set by hand.
pub const SET: &str = "Set";
pub const NEVER: &str = "Never";
/// The time set by hand's fields: hour, minute, day, month, year.
pub const TIME_FIELDS: [&str; 5] = ["Hour", "Min", "Day", "Month", "Year"];

const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn weekday(t: &femtochess_platform::DateTime) -> &'static str {
    t.weekday().map_or("", |d| WEEKDAYS[usize::from(d) % 7])
}

fn month(m: u8) -> &'static str {
    MONTHS[usize::from(m.clamp(1, 12)) - 1]
}

/// A month, short: "Dec".
pub fn month_short(m: u8) -> &'static str {
    &month(m)[..3]
}

/// The time: "14:32", or on 12 hours "2:32" and "PM".
pub fn clock(t: &femtochess_platform::DateTime, twelve: bool) -> (String, String) {
    if twelve {
        let hour = match t.hour % 12 {
            0 => 12,
            h => h,
        };
        let suffix = if t.hour < 12 { "AM" } else { "PM" };
        (format!("{hour}:{:02}", t.minute), suffix.to_string())
    } else {
        (format!("{:02}:{:02}", t.hour, t.minute), String::new())
    }
}

/// "Wed 16 Dec".
pub fn short_date(t: &femtochess_platform::DateTime) -> String {
    format!("{} {} {}", &weekday(t)[..3], t.day, month_short(t.month))
}

/// "Wednesday 16 December".
pub fn long_date(t: &femtochess_platform::DateTime) -> String {
    format!("{} {} {}", weekday(t), t.day, month(t.month))
}

/// "Wednesday 16 December 2026".
pub fn full_date(t: &femtochess_platform::DateTime) -> String {
    format!("{} {}", long_date(t), t.year)
}

/// An offset east of UTC, in seconds: "UTC+1", "UTC+5:30", "UTC−3", "UTC+0".
pub fn utc_offset(seconds: i32) -> String {
    let sign = if seconds < 0 { "−" } else { "+" };
    let minutes = seconds.unsigned_abs() / 60;
    match minutes % 60 {
        0 => format!("UTC{sign}{}", minutes / 60),
        m => format!("UTC{sign}{}:{m:02}", minutes / 60),
    }
}

/// The format's row: "24-hour · as the language".
pub fn time_format(format: femtochess_core::preferences::TimeFormat) -> &'static str {
    use femtochess_core::preferences::TimeFormat;
    match format {
        // Every language so far writes 24 hours (#98).
        TimeFormat::Auto => "24-hour · as the language",
        TimeFormat::H24 => "24-hour",
        TimeFormat::H12 => "12-hour",
    }
}

/// The clock at rest's row: "After 2 min · not in a game", "Never".
pub fn clock_at_rest(minutes: Option<u8>) -> String {
    match minutes {
        Some(m) => format!("After {m} min · not in a game"),
        None => NEVER.to_string(),
    }
}

/// A region's tab.
pub fn region(region: femtochess_core::zones::Region) -> &'static str {
    use femtochess_core::zones::Region;
    match region {
        Region::Europe => "Europe",
        Region::Americas => "Americas",
        Region::Asia => "Asia",
        Region::Other => "Other",
    }
}

/// The clock at rest's line: "Board ready · Maia 1500 · 15+10".
pub fn board_ready(opponent: &str, cadence: &femtochess_core::clock::Cadence) -> String {
    format!("Board ready · {opponent} · {}", cadence.text())
}

// The Home screen (#176).
/// Back to it: from the set-up screen, a game no longer in progress, Gaia's analysis.
pub const HOME: &str = "Home";
/// Its card that opens New game.
pub const PLAY_CARD: &str = "Play";
/// Its card's way to the set-up screen.
pub const OR_SET_UP: &str = "or set up the pieces";
pub const ANALYSE: &str = "Analyse";
pub const ONLINE: &str = "Online";
pub const PUZZLES: &str = "Puzzles";
pub const FROM_THE_CARD: &str = "From the SD card";
/// Under Settings.
pub const SETTINGS_DETAIL: &str = "Wi-Fi, voice…";
/// What is not built yet (the puzzles, #100).
pub const NOT_YET: &str = "Not yet";
/// Analyse, without Gaia's network on the card (nor a computer of the network in its place).
pub const NO_GAIA: &str = "Gaia not on card";

/// The Play card's line: the opponent and the clock of the next game, "Maia 1500 · 15+10".
pub fn next_game(opponent: &str, cadence: &femtochess_core::clock::Cadence) -> String {
    format!("{opponent} · {}", cadence.text())
}

/// Why a tile of Home is greyed, short enough for it: the device has no such part.
pub fn part_absent_short(part: femtochess_platform::Part) -> &'static str {
    use femtochess_platform::Part;
    match part {
        Part::Eboard => "No e-board link",
        Part::Card => "No SD card",
        Part::Ble => "No Bluetooth",
        Part::Wifi => "No Wi-Fi",
        Part::AudioOut => "No sound",
        Part::Microphone => "No microphone",
    }
}

/// The same, the part did not start.
pub fn part_failed_short(part: femtochess_platform::Part) -> &'static str {
    use femtochess_platform::Part;
    match part {
        Part::Eboard => "E-board port failed",
        Part::Card => "SD card failed",
        Part::Ble => "Bluetooth failed",
        Part::Wifi => "Wi-Fi failed",
        Part::AudioOut => "Sound failed",
        Part::Microphone => "Microphones failed",
    }
}
