//! Historical chess programs as opponents, for nostalgia and for a spread of strengths from the
//! complete beginner up (CLAUDE.md §7.4). Each one plays as its original did: no added strength.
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
//! - Fidelity's 6502 machines, from the user's ROMs: [`elite`] (Prestige, Elite A/S, Elite
//!   Avant Garde), [`csc`] (Champion Sensory, Elite Champion, Super 9), [`sc9`] (Sensory 9,
//!   Playmatic S), [`sc12`] (Sensory 12), [`elegance`] (Elegance), [`chesster`] (Chesster,
//!   Kishon Chesster), [`fidelity`] (Excellence, Par Excellence).
//!
//! The HD6301 and HD6303 machines run on the `hitachi` module's loop, with the SCI's
//! serial link where they have one.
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

pub mod arb;
mod board;
mod bus68k;
pub mod cexpert;
pub mod chessmate;
pub mod chesster;
mod cmos65;
pub mod companion;
pub mod companion2;
pub mod conchess;
pub mod conic;
pub mod cpu;
pub mod csc;
pub mod desdis;
pub mod diablo;
pub mod dominator;
pub mod eag68k;
pub mod elegance;
pub mod elite;
pub mod europa;
mod fidel;
pub mod fidelity;
pub mod follow;
mod hd44780;
mod hitachi;
pub mod intchess;
mod keypad;
mod leds;
pub mod leonardo;
mod m6502;
pub mod machines;
pub mod mark5;
pub mod mephisto;
pub mod mephisto68k;
pub mod microchess;
pub mod modular;
pub mod mondial;
pub mod mondial68k;
pub mod montec;
pub mod novag;
pub mod novag6301;
mod pcf2112;
mod pia;
pub mod polgar;
mod pressure;
pub mod primo;
pub mod prodigy;
mod r65c02;
pub mod rom;
pub mod roma2;
mod run68k;
pub mod sc12;
pub mod sc9;
pub mod scisys;
mod sensors;
pub mod senterprise;
pub mod sexpert;
pub mod sphinx40;
pub mod ssystem3;
pub mod stratos;
pub mod superstar;
pub mod triomphe;
pub mod turbo16k;
pub mod turochamp;
mod via;
pub mod vip;
pub mod y301xl;
pub mod yeno;
