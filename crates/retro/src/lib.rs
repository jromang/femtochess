//! Historical chess programs as opponents, for nostalgia and for a spread of strengths from the
//! complete beginner up. Each one plays as its original did: no added strength.
//!
//! The machines are kept in step with the game by [`follow::Follower`]: as fast as the host
//! allows, in real time, or live, switched on during the player's turn as the originals are
//! (the engines' `RealTime` option, [`follow::Speed`]).
//!
//! They are in [`machines`], in a folder for each maker; each file says whose program it runs, on
//! what, and where its hardware was read. [`machines::engine`] builds the engine of a ROM set. Two
//! programs need none: [`turochamp`], Turing and Champernowne's paper machine (1948), and
//! [`microchess`], Peter Jennings's MicroChess for the KIM-1 (1976).
//!
//! What the machines are made of is in the crates below: the ROMs in `femtochess-romset`, the chips
//! in `femtochess-retro-devices`, and the processors, with their buses, their run loops and their
//! translators, in `femtochess-retro-cpu`. Here are the machines, the hands that play them
//! (`player`), and what keeps them in step with a game ([`follow`], [`opponent`]).

use femtochess_retro_cpu as cpu;
#[cfg(any(
    feature = "arm-jit-check",
    feature = "avr-jit-check",
    feature = "h8-jit-check",
    feature = "sparc-jit-check"
))]
pub use femtochess_retro_cpu::checks;
#[cfg(feature = "m68k-jit")]
pub use femtochess_retro_cpu::jit68k;
#[cfg(any(
    feature = "m68k-jit",
    feature = "i386-jit",
    feature = "h8-jit",
    feature = "avr-jit",
    feature = "arm-jit",
    feature = "sparc-jit"
))]
pub use femtochess_retro_cpu::rv32;
use femtochess_retro_devices as devices;
pub use femtochess_romset as rom;
/// The board starts the second processor of one of these machines itself.
pub use machines::fidelity::eag68k;

#[macro_use]
pub mod models;

pub mod cartridge;
pub mod follow;
mod image;
pub mod machines;
pub mod microchess;
pub mod opponent;
pub mod panel;
mod player;
#[cfg(test)]
mod tests;
pub mod turochamp;
