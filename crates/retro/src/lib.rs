//! Historical chess programs as opponents, for nostalgia and for a spread of strengths from the
//! complete beginner up (CLAUDE.md §7.4). Each one plays as its original did: no added strength.
//!
//! - [`turochamp`]: Turing and Champernowne's paper machine (1948), ported from PyTuroChamp.
//! - [`microchess`]: Peter Jennings's MicroChess for the KIM-1 (1976), its 6502 binary emulated.
//! - [`mephisto`]: the Mephisto modular machines on a 65C02 (B&P, MM II, Rebel 5.0, MM IV,
//!   MM V), from the user's ROMs.
//! - [`polgar`]: the Mephisto machines with a two-line LCD (Polgar, Academy, Milano, Nigel
//!   Short), from the user's ROMs.
//! - [`mondial`]: the Mephisto pressure-board machines (Mondial, Mondial II, Super Mondial,
//!   Mega IV, Super Mondial II, Modena), from the user's ROMs.
//! - [`montec`]: the Mephisto Monte Carlo and Monte Carlo IV, from the user's ROMs.

pub mod arb;
mod cmos65;
pub mod cpu;
pub mod fidelity;
pub mod follow;
mod hd44780;
pub mod mephisto;
pub mod mephisto68k;
pub mod microchess;
pub mod mondial;
pub mod montec;
pub mod novag;
mod pcf2112;
pub mod polgar;
mod pressure;
pub mod rom;
mod sensors;
pub mod turochamp;
