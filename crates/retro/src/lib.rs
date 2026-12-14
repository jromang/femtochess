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
//! - [`leonardo`]: Kaplan and Barnes's Leonardo (1986), Galileo (1988), Renaissance (1989) and
//!   Turbo S-24K (1986), with the OSA serial link, from the user's ROMs.
//! - [`turbo16k`]: Kaplan and Barnes's Turbo 16K, 1850 Deluxe Table Chess (1986) and
//!   Conquistador (1988), on an HD6301Y0, from the user's ROMs.
//! - [`companion2`]: Kaare Danielsen's LogiChess on the Chess Companion II, the Explorer Chess
//!   (1983) and the Enterprise "S" (1984), on an HD6301V1, from the user's ROMs.
//! - [`europa`]: Frans Morsch's single-chip program on an HD6301Y0: the Mephisto Europa (1988),
//!   the Sphinx Chess Professor (1989) and the Yeno 416 XL (1989), from the user's ROMs.
//! - [`senterprise`]: Kaare Danielsen's Super Enterprise (1986), from the user's ROMs.
//! - [`y301xl`]: Yeno's 301 XL (1988), from the user's ROM.
//! - [`primo`]: Kittinger's Primo (1987), Supremo (1988), Beluga and Super Nova (1990), from the
//!   user's ROMs.
//! - [`vip`]: Kittinger's VIP (1987) and Super VIP (1989), keypad machines, from the user's
//!   ROMs.
//! - [`novag6301`]: Kittinger's Constellation Junior (1985), Accord (1987) and Mentor 16 (1989),
//!   on Hitachi single-chip computers, from the user's ROMs.
//! - [`triomphe`]: Intelligent Chess Software's Triomphe (1985), from the user's ROM.

pub mod arb;
pub mod cexpert;
pub mod companion2;
pub mod cpu;
pub mod dominator;
pub mod europa;
pub mod fidelity;
pub mod follow;
mod hitachi;
pub mod leonardo;
pub mod mephisto;
pub mod mephisto68k;
pub mod microchess;
pub mod novag;
pub mod novag6301;
mod pressure;
pub mod primo;
mod r65c02;
pub mod rom;
mod sensors;
pub mod senterprise;
pub mod sexpert;
pub mod triomphe;
pub mod turbo16k;
pub mod turochamp;
pub mod vip;
pub mod y301xl;
pub mod yeno;
