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

pub mod arb;
mod bus68k;
pub mod cexpert;
mod cmos65;
pub mod cpu;
pub mod desdis;
pub mod diablo;
pub mod dominator;
pub mod eag68k;
pub mod fidelity;
pub mod follow;
mod hd44780;
pub mod machines;
pub mod mephisto;
pub mod mephisto68k;
pub mod microchess;
pub mod modular;
pub mod mondial;
pub mod mondial68k;
pub mod montec;
pub mod novag;
mod pcf2112;
pub mod polgar;
mod pressure;
mod r65c02;
pub mod rom;
pub mod roma2;
mod run68k;
mod sensors;
pub mod sexpert;
pub mod sphinx40;
pub mod turochamp;
pub mod yeno;
