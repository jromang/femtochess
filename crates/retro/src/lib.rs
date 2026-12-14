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
//! - [`cc1`]: Ron Nelson's first Chess Challengers on an 8080 (1977–1979), played on their
//!   keypads, from the user's ROMs.
//! - [`challenger`]: Nelson's Chess Challenger 7 and 10 and Voice Chess Challengers on a Z80
//!   (1978–1980), played on their keypads, from the user's ROMs.
//! - [`scc`]: Nelson's Sensory Chess Challenger 8 and Voice Sensory Chess Challenger (1980), from
//!   the user's ROMs.
//! - [`sc2`]: the SC 2 and SLC 1 of the GDR (1981–1989), played on their keypads, from the
//!   user's ROMs.
//! - [`chessmst`]: the Chess-Master and Chess-Master Diamond of the GDR (1984–1987), from the
//!   user's ROMs.
//! - [`cyrus`]: Richard Lang's Cyrus on La Régence and the Chess 2001 (1982–1984), from the
//!   user's ROMs.
//! - [`savant`]: David Kittinger's MyChess on the Savant and Savant II (1981–1982), a Z80 and an
//!   F8, from the user's ROMs.
//! - [`robotadv`]: Kittinger's MyChess on the Chess Robot Adversary (1982), its moves made by
//!   its robot arm, from the user's ROM.

pub mod arb;
pub mod cc1;
pub mod cexpert;
pub mod challenger;
pub mod chessmst;
mod cmos65;
pub mod cpu;
pub mod cyrus;
pub mod dominator;
pub mod fidelity;
pub mod follow;
mod hd44780;
mod i8255;
mod keypad;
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
pub mod robotadv;
pub mod rom;
pub mod roma2;
mod run68k;
mod run80;
pub mod savant;
pub mod sc2;
pub mod scc;
mod sensors;
pub mod sexpert;
pub mod turochamp;
pub mod yeno;
mod z80pio;
