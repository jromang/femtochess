//! Historical chess programs as opponents, for nostalgia and for a spread of strengths from the
//! complete beginner up (CLAUDE.md §7.4). Each one plays as its original did: no added strength.
//!
//! The machines are kept in step with the game by [`follow::Follower`]: as fast as the host
//! allows, in real time, or live, switched on during the player's turn as the originals are
//! (the engines' `RealTime` option, [`follow::Speed`]).
//!
//! - [`turochamp`]: Turing and Champernowne's paper machine (1948), ported from PyTuroChamp.
//! - [`microchess`]: Peter Jennings's MicroChess for the KIM-1 (1976), its 6502 binary emulated.
//! - [`mephisto`]: the Mephisto modular machines on a 65C02 (B&P, MM II, Rebel 5.0, MM IV,
//!   MM V), from the user's ROMs.
//! - [`sexpert`]: Kittinger's Super Expert and Super Forte (1987–1990), from the user's ROMs.
//! - [`cexpert`]: Kittinger's Constellation Expert (1985) and Constellation Forte (1986–1987),
//!   from the user's ROMs.
//! - [`dominator`]: Frans Morsch's Sphinx Galaxy, Dominator and Commander (1988–1989), from the
//!   user's ROMs.
//! - [`yeno`]: Ulf Rathsman's 532 XL (1989), from the user's ROM.
//! - [`polgar`]: the Mephisto machines with a two-line LCD (Polgar, Academy, Milano, Nigel
//!   Short), from the user's ROMs.
//! - [`mondial`]: the Mephisto pressure-board machines (Mondial, Mondial II, Super Mondial,
//!   Mega IV, Super Mondial II, Modena), from the user's ROMs.
//! - [`montec`]: the Mephisto Monte Carlo and Monte Carlo IV, from the user's ROMs.
//! - [`modular`]: Richard Lang's programs for the Mephisto 16 and 32 bit modules, the Genius,
//!   the tournament machines on a 68030 and the Berlins (1989–1996), from the user's ROMs.
//! - [`roma2`]: Lang's Roma program on the Mephisto Roma II and Montreal, from the user's ROMs.
//! - [`mondial68k`]: Lang's Dallas program on the Mephisto Mondial 68000XL, from the user's
//!   ROMs.
//! - [`eag68k`]: Fidelity's Excel 68000, Elite Avant Garde 2265 and 2325 and Elite Premiere,
//!   from the user's ROMs.
//! - [`desdis`]: Fidelity's Designer 2000 and 2100 Display, Designer Mach III and Mach IV, from
//!   the user's ROMs.
//! - [`diablo`]: Novag's Diablo 68000 and Scorpio 68000, from the user's ROMs.
//! - [`sphinx40`]: Cyrus 68K on the Sphinx 40, from the user's ROMs.
//! - [`stratos`]: Saitek's Stratos, Turbo King, Simultano, 2150 and Corona (Kaplan and Barnes).
//! - [`superstar`]: SciSys's Superstar 28K and Turbostar 432.
//! - [`scisys`], [`companion`]: SciSys's President Chess, Sensor Chess and Chess Companion.
//! - [`mark5`], [`ssystem3`]: SciSys's Mark V and VI, Super System III and IV (Philidor
//!   Software), played on their keys.
//! - [`intchess`]: Intelligent Games' Intelligent Chess, played on its keys.
//! - [`conchess`]: the Conchess modules (Ulf Rathsman), standard to Victoria.
//! - [`prodigy`], [`conic`], [`chessmate`]: Applied Concepts' Destiny Prodigy, Conic's Computer
//!   Chess, Commodore's Chessmate.
//!
//! These 6502 machines run on the `m6502` module's scheduler, with the chips and boards they
//! share in `via`, `pia`, `board`, `leds` and `keypad`.
//!
//! - Fidelity's 6502 machines, from the user's ROMs: [`elite`] (Prestige, Elite A/S, Elite
//!   Avant Garde), [`csc`] (Champion Sensory, Elite Champion, Super 9), [`sc9`] (Sensory 9,
//!   Playmatic S), [`sc12`] (Sensory 12), [`elegance`] (Elegance), [`chesster`] (Chesster,
//!   Kishon Chesster), [`fidelity`] (Excellence, Par Excellence).
//!
//! The HD6301 and HD6303 machines run on the `hitachi` module's loop, with the SCI's
//! serial link where they have one.
//!
//! - [`leonardo`]: Kaplan and Barnes's Leonardo (1986), Galileo (1988), Renaissance (1989) and
//!   Turbo S-24K (1986), with the OSA serial link, from the user's ROMs.
//! - [`turbo16k`]: Kaplan and Barnes's Turbo 16K, 1850 Deluxe Table Chess (1986) and
//!   Conquistador (1988), on an HD6301Y0, from the user's ROMs.
//! - [`companion2`]: Kaare Danielsen's LogiChess on the Chess Companion II, the Explorer Chess
//!   (1983) and the Enterprise "S" (1984), on an HD6301V1, from the user's ROMs.
//! - [`europa`]: Frans Morsch's single-chip program on an HD6301Y0: the Mephisto Europa (1988),
//!   the Sphinx Chess Professor (1989) and the Yeno 416 XL (1989), from the user's ROMs.
//! - [`senterprise`]: Kaare Danielsen's Super Enterprise (1986), from the user's ROMs.
//! - [`y301xl`]: Yeno's 301 XL (1988), from the user's ROM.
//! - [`primo`]: Kittinger's Primo (1987), Supremo (1988), Beluga and Super Nova (1990), from the
//!   user's ROMs.
//! - [`vip`]: Kittinger's VIP (1987) and Super VIP (1989), keypad machines, from the user's
//!   ROMs.
//! - [`novag6301`]: Kittinger's Constellation Junior (1985), Accord (1987) and Mentor 16 (1989),
//!   on Hitachi single-chip computers, from the user's ROMs.
//! - [`triomphe`]: Intelligent Chess Software's Triomphe (1985), from the user's ROM.
//! - [`boris`]: Applied Concepts' Boris (1978) and Boris Diplomat (1979), on a Fairchild F8,
//!   played by their keys, from the user's ROMs.
//! - [`compuchess`]: DataCash's CompuChess (1977) and Second Edition (1978), Novag's MK I (1978)
//!   and Conic's Computer Chess (1979), on an F8, from the user's ROMs.
//! - [`chesstrv`]: SciSys's Chess Traveler (1980) and Intercontinental Traveler (1982), on an
//!   F8, from the user's ROMs.
//! - [`delta1`]: SciSys's Delta-1 (1980), on an F8, from the user's ROM.
//! - [`cp2000`]: SciSys's Chess Partner 2000 (1980), on an F8, from the user's ROM.
//! - [`exechess`]: SciSys's Executive Chess (1981), on an F8, its LCD board read, from the
//!   user's ROM.
//! - [`nmicro`]: Novag's Micro Chess (1981), on an F8, from the user's ROM.
//! - [`tryom`]: Tryom's Electronic Chess (1981), on an F8, from the user's ROM.
//! - [`brikett`]: Thomas Nitsche and Elmar Henne's first Mephistos on a CDP1802 (Mephisto I to
//!   III, 1980–1983), from the user's ROMs.
//! - [`mm1`]: Nitsche and Henne's Mephisto MM I (1983) and Mirage (1984) on a CDP1806, from the
//!   user's ROMs.
//! - [`mattel`]: Julio Kaplan's Computer Chess for Mattel (1980), from the user's ROM.
//! - [`sensory48`]: Fidelity's Z8 Mini Sensory (1981) with optional Advanced Chess or
//!   Book Openings, plus the Classic, Gambit Voice, Mini Sensory II and Eldorado (1982–1990)
//!   and Novag's Micro II (1982), on an MCS-48, from the user's ROMs.
//! - [`im01`]: Svetlana's Elektronika IM-01, IM-01T and IM-05 (1986–1993), Soviet machines on
//!   a PDP-11 chip, from the user's ROMs.
//! - [`debut`]: Vladimir Rybinkin's Mirage on Energopribor's Debut-M (1994), from the user's
//!   ROM.
//! - [`chessking`]: the program of I-Star's Chess King handheld (1994), from the user's ROM.
//! - [`cc1`]: Ron Nelson's first Chess Challengers on an 8080 (1977–1979), played on their
//!   keypads, from the user's ROMs.
//! - [`challenger`]: Nelson's Chess Challenger 7 and 10 and Voice Chess Challengers on a Z80
//!   (1978–1980), played on their keypads, from the user's ROMs.
//! - [`scc`]: Nelson's Sensory Chess Challenger 8 and Voice Sensory Chess Challenger (1980), from
//!   the user's ROMs.
//! - [`sc2`]: the SC 2 and SLC 1 of the GDR (1981–1989), played on their keypads, from the
//!   user's ROMs.
//! - [`chessmst`]: the Chess-Master and Chess-Master Diamond of the GDR (1984–1987), from the
//!   user's ROMs.
//! - [`cyrus`]: Richard Lang's Cyrus on La Régence and the Chess 2001 (1982–1984), from the
//!   user's ROMs.
//! - [`savant`]: David Kittinger's MyChess on the Savant and Savant II (1981–1982), a Z80 and an
//!   F8, from the user's ROMs.
//! - [`robotadv`]: Kittinger's MyChess on the Chess Robot Adversary (1982), its moves made by
//!   its robot arm, from the user's ROM.
//! - [`avrmax`]: H.G. Muller's micro-Max on Elektor's AVR-Max computers (2009), on an Atmel
//!   ATmega88, played on their keys, from the user's ROMs.
//!
//! The machines on a Hitachi HMCS40 run on the `hmcs` module's loop.
//!
//! - [`minichess`]: Mark Taylor's program on SciSys's Mini Chess (1981), played on its keys,
//!   from the user's ROM.
//! - [`tschess`]: Mark Taylor's program on SciSys's Travel Sensor Chess (1982), from the user's
//!   ROM.
//! - CXG Sensor Computachess (1981 and 1985), with pressure sensors.
//!
//! The CXG Sphinx Junior (keypad and LCD) and Royal, Granada and Supra
//! (pressure board and LEDs) share [`cpu::hmcs400`].
//!
//! The H8/300 machines share [`cpu::h8`]. They include [`gk2000`] and the Trainers,
//! Saitek's Blitz, Prisma and Chess Academy, the Sphinx Legend and Krypton Challenge,
//! [`novagh8`] (Diamond, Sapphire, Zircon II, Emerald Classic Plus and Obsidian),
//! [`ivan`] (Excalibur) and Mephisto's modular [`mm6`].
//!
//! Other boards include the magnetic CXG Chess 3008, Chess King [`master`],
//! Mephisto [`excalibur`] and the keypad consoles [`ggm`] and [`intel02`].

#[macro_use]
pub mod models;

pub mod arb;
pub mod avrmax;
mod blitz;
mod board;
pub mod boris;
pub mod brikett;
mod bus65;
mod bus68k;
mod bus8;
pub mod cartridge;
pub mod cc1;
pub mod cexpert;
pub mod challenger;
/// The translated code of the cores against their interpreters, instruction by instruction:
/// `tools/vintage/rv32/bench.rs` runs them on RV32, and the tests on the PC.
#[cfg(any(
    feature = "arm-jit-check",
    feature = "avr-jit-check",
    feature = "h8-jit-check",
    feature = "sparc-jit-check"
))]
pub mod checks {
    #[cfg(feature = "avr-jit-check")]
    pub use crate::cpu::avr8::check_opcodes as avr8;
    #[cfg(feature = "arm-jit-check")]
    pub use crate::cpu::check_arm_blocks as arm;
    #[cfg(feature = "sparc-jit-check")]
    pub use crate::cpu::check_sparc_arithmetic as sparclite;
    #[cfg(feature = "h8-jit-check")]
    pub use crate::cpu::h8::check_opcodes as h8;
    #[cfg(feature = "h8-jit-check")]
    pub use crate::cpu::h8s::check_opcodes as h8s;
}
mod chess3008;
mod chesscard;
pub mod chessking;
pub mod chessmate;
pub mod chessmst;
pub mod chesster;
pub mod chesstrv;
mod cmos65;
pub mod companion;
pub mod companion2;
pub mod compuchess;
mod computachess;
pub mod conchess;
pub mod conic;
pub mod cp2000;
mod cpu;
pub mod csc;
pub mod cyrus;
pub mod debut;
pub mod delta1;
pub mod desdis;
pub mod diablo;
pub mod dominator;
pub mod eag68k;
pub mod elegance;
pub mod elite;
pub mod europa;
pub mod excalibur;
pub mod exechess;
mod fairchild;
mod fidel;
pub mod fidelity;
pub mod follow;
pub mod ggm;
pub mod gk2000;
mod h8pressure;
mod hd44780;
mod hitachi;
mod hmcs;
mod hmcs_keypad;
mod i8255;
pub mod im01;
mod image;
pub mod intchess;
pub mod intel02;
pub mod ivan;
#[cfg(feature = "m68k-jit")]
pub mod jit68k;
mod keypad;
pub mod korchnoi;
mod leds;
pub mod leonardo;
mod m6502;
pub mod machines;
pub mod mark5;
pub mod master;
pub mod mattel;
pub mod mephisto;
pub mod mephisto68k;
pub mod microchess;
pub mod minichess;
pub mod mm1;
pub mod mm6;
pub mod modular;
pub mod mondial;
pub mod mondial68k;
pub mod montec;
pub mod nmicro;
pub mod novag;
pub mod novag6301;
pub mod novagh8;
pub mod opponent;
mod osa;
mod pcf2112;
mod pia;
pub mod polgar;
mod pressure;
pub mod primo;
pub mod prodigy;
mod r65c02;
pub mod risc;
pub mod robotadv;
pub mod rom;
pub mod roma2;
mod run68k;
mod run80;
#[cfg(any(
    feature = "m68k-jit",
    feature = "h8-jit",
    feature = "avr-jit",
    feature = "arm-jit",
    feature = "sparc-jit"
))]
pub mod rv32;
pub mod savant;
pub mod sc12;
pub mod sc2;
pub mod sc9;
pub mod scc;
pub mod scisys;
mod sdiamond;
mod sensors;
pub mod sensory48;
pub mod senterprise;
pub mod sexpert;
pub mod sphinx40;
mod sphinx400;
mod ssapphire;
pub mod ssystem3;
pub mod stratos;
pub mod superstar;
pub mod triomphe;
pub mod tryom;
pub mod tschess;
pub mod turbo16k;
pub mod turochamp;
mod via;
pub mod vip;
pub mod y301xl;
pub mod yeno;
mod z80pio;
mod zip;
