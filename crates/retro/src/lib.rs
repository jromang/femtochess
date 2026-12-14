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
//! - [`sensory48`]: Ron Nelson's Classic, Gambit Voice, Mini Sensory II and Eldorado (1982–1990),
//!   and Novag's Micro II (1982), on an MCS-48, from the user's ROMs.

pub mod arb;
pub mod boris;
pub mod brikett;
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
pub mod mattel;
pub mod mephisto;
pub mod mephisto68k;
pub mod microchess;
pub mod mm1;
pub mod nmicro;
pub mod novag;
mod pressure;
mod r65c02;
pub mod rom;
mod sensors;
pub mod sensory48;
pub mod sexpert;
pub mod tryom;
pub mod turochamp;
pub mod yeno;
