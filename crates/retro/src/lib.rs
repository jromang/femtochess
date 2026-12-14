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
//! - Fidelity's 6502 machines, from the user's ROMs: [`elite`] (Prestige, Elite A/S, Elite
//!   Avant Garde), [`csc`] (Champion Sensory, Elite Champion, Super 9), [`sc9`] (Sensory 9,
//!   Playmatic S), [`sc12`] (Sensory 12), [`elegance`] (Elegance), [`chesster`] (Chesster,
//!   Kishon Chesster), [`fidelity`] (Excellence, Par Excellence).

pub mod arb;
pub mod cexpert;
pub mod chesster;
mod cmos65;
pub mod cpu;
pub mod csc;
pub mod dominator;
pub mod elegance;
pub mod elite;
mod fidel;
pub mod fidelity;
pub mod follow;
mod hd44780;
pub mod machines;
pub mod mephisto;
pub mod mephisto68k;
pub mod microchess;
pub mod mondial;
pub mod montec;
pub mod novag;
mod pcf2112;
pub mod polgar;
mod pressure;
mod r65c02;
pub mod rom;
pub mod sc12;
pub mod sc9;
mod sensors;
pub mod sexpert;
pub mod turochamp;
pub mod yeno;
