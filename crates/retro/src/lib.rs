//! Historical chess programs as opponents, for nostalgia and for a spread of strengths from the
//! complete beginner up (CLAUDE.md §7.4). Each one plays as its original did: no added strength.
//!
//! - [`turochamp`]: Turing and Champernowne's paper machine (1948), ported from PyTuroChamp.
//! - [`microchess`]: Peter Jennings's MicroChess for the KIM-1 (1976), its 6502 binary emulated.
//! - [`mephisto`]: the Mephisto modular machines on a 65C02 (Rebel 5.0, MM IV, MM V), from the
//!   user's ROMs.
//! - [`sexpert`]: Kittinger's Super Expert and Super Forte (1987–1990), from the user's ROMs.
//! - [`cexpert`]: Kittinger's Constellation Expert (1985) and Constellation Forte (1986–1987),
//!   from the user's ROMs.
//! - [`dominator`]: Frans Morsch's Sphinx Galaxy, Dominator and Commander (1988–1989), from the
//!   user's ROMs.
//! - [`yeno`]: Ulf Rathsman's 532 XL (1989), from the user's ROM.

pub mod arb;
pub mod boris;
pub mod cexpert;
pub mod chesstrv;
pub mod compuchess;
pub mod cp2000;
pub mod cpu;
pub mod delta1;
pub mod dominator;
pub mod exechess;
mod fairchild;
pub mod fidelity;
pub mod follow;
mod keypad;
pub mod machines;
pub mod mephisto;
pub mod mephisto68k;
pub mod microchess;
pub mod nmicro;
pub mod novag;
mod pressure;
mod r65c02;
pub mod rom;
mod sensors;
pub mod sexpert;
pub mod tryom;
pub mod turochamp;
pub mod yeno;
