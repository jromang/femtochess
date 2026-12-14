//! Historical chess programs as opponents, for nostalgia and for a spread of strengths from the
//! complete beginner up (CLAUDE.md §7.4). Each one plays as its original did: no added strength.
//!
//! - [`turochamp`]: Turing and Champernowne's paper machine (1948), ported from PyTuroChamp.
//! - [`microchess`]: Peter Jennings's MicroChess for the KIM-1 (1976), its 6502 binary emulated.
//! - [`mephisto`]: the Mephisto modular machines on a 65C02 (Rebel 5.0, MM IV, MM V), from the
//!   user's ROMs.

pub mod arb;
pub mod cpu;
pub mod fidelity;
pub mod follow;
pub mod mephisto;
pub mod mephisto68k;
pub mod microchess;
pub mod modular;
pub mod mondial68k;
pub mod novag;
mod pressure;
pub mod rom;
pub mod roma2;
mod run68k;
mod sensors;
pub mod turochamp;
