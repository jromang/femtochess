//! Historical chess programs as opponents, for nostalgia and for a spread of strengths from the
//! complete beginner up (CLAUDE.md §7.4). Each one plays as its original did: no added strength.
//!
//! - [`turochamp`]: Turing and Champernowne's paper machine (1948), ported from PyTuroChamp.
//! - [`microchess`]: Peter Jennings's MicroChess for the KIM-1 (1976), its 6502 binary emulated.
//! - [`mephisto`]: the Mephisto modular machines on a 65C02 (Rebel 5.0, MM IV, MM V), from the
//!   user's ROMs.

pub mod arb;
mod board;
pub mod chessmate;
pub mod companion;
pub mod conchess;
pub mod conic;
pub mod cpu;
pub mod fidelity;
pub mod follow;
pub mod intchess;
mod keypad;
mod leds;
mod m6502;
pub mod mark5;
pub mod mephisto;
pub mod mephisto68k;
pub mod microchess;
pub mod novag;
mod pia;
mod pressure;
pub mod prodigy;
pub mod rom;
pub mod scisys;
mod sensors;
pub mod ssystem3;
pub mod stratos;
pub mod superstar;
pub mod turochamp;
mod via;
