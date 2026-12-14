//! Historical chess programs as opponents, for nostalgia and for a spread of strengths from the
//! complete beginner up (CLAUDE.md §7.4). Each one plays as its original did: no added strength.
//!
//! - [`turochamp`]: Turing and Champernowne's paper machine (1948), ported from PyTuroChamp.
//! - [`microchess`]: Peter Jennings's MicroChess for the KIM-1 (1976), its 6502 binary emulated.
//! - [`mephisto`]: the Mephisto modular machines on a 65C02 (Rebel 5.0, MM IV, MM V), from the
//!   user's ROMs.
//! - [`eag68k`]: Fidelity's Excel 68000, Elite Avant Garde 2265 and 2325 and Elite Premiere,
//!   from the user's ROMs.
//! - [`desdis`]: Fidelity's Designer 2000 and 2100 Display, Designer Mach III and Mach IV, from
//!   the user's ROMs.
//! - [`diablo`]: Novag's Diablo 68000 and Scorpio 68000, from the user's ROMs.
//! - [`sphinx40`]: Cyrus 68K on the Sphinx 40, from the user's ROMs.

pub mod arb;
mod bus68k;
pub mod cpu;
pub mod desdis;
pub mod diablo;
pub mod eag68k;
pub mod fidelity;
pub mod follow;
pub mod mephisto;
pub mod mephisto68k;
pub mod microchess;
pub mod novag;
mod pressure;
pub mod rom;
mod sensors;
pub mod sphinx40;
pub mod turochamp;
