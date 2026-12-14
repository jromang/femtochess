//! Historical chess programs as opponents, for nostalgia and for a spread of strengths from the
//! complete beginner up (CLAUDE.md §7.4). Each one plays as its original did: no added strength.
//!
//! - [`turochamp`]: Turing and Champernowne's paper machine (1948), ported from PyTuroChamp.
//! - [`microchess`]: Peter Jennings's MicroChess for the KIM-1 (1976), its 6502 binary emulated.
//! - [`mephisto`]: the Mephisto modular machines on a 65C02 (Rebel 5.0, MM IV, MM V), from the
//!   user's ROMs.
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
