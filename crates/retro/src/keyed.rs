//! Machines played by their keys alone, as Sandro Ronco's `mame-chessengine` interfaces play
//! them (BSD-3-Clause): the other side's move is typed (its squares' letters and digits, then
//! the key that enters it); the machine's own is read on its display, each square a letter and
//! a digit, and made on the real board only. Boris, CompuChess, the Chess Traveler and the first
//! Mephistos share it.
//!
//! What is typed differs from machine to machine; what they share is how the machine's move is
//! read: its display looked at every quarter of a second until it shows the same legal move of
//! the side to move a few times running.
//!
//! The F8, COSMAC and MCS-48 machines use it; [`crate::keypad`] is the 6502 machines' version of
//! the same idea (the two are to be merged).

use shakmaty::{Chess, File, Move, Rank, Square};

use crate::follow::Halt;

/// How often the display is looked at while the machine thinks (seconds of its time).
pub(crate) const LOOK: f64 = 0.25;
/// A move shown at every look for this long (seconds of the machine's time) is the machine's: a
/// display that flashes while the machine thinks (its best move so far) is not steady.
const STEADY: f64 = 0.75;
/// A move that takes longer than this (machine time) is a machine gone astray.
const LONGEST: f64 = 4.0 * 3600.0;

/// The files a to h as 7-segment patterns (bit 0 segment a … bit 6 g): `A b C d E F G H`.
pub(crate) const FILES: [u8; 8] = [0x77, 0x7c, 0x39, 0x5e, 0x79, 0x71, 0x3d, 0x76];
/// The ranks 1 to 8 as 7-segment patterns.
pub(crate) const RANKS: [u8; 8] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f];

/// The square a letter and a digit of a 7-segment display show (the dots ignored).
pub(crate) fn square_shown(file: u8, rank: u8) -> Option<Square> {
    let f = FILES.iter().position(|&d| d == file & 0x7f)?;
    let r = RANKS.iter().position(|&d| d == rank & 0x7f)?;
    Some(Square::from_coords(
        File::new(f as u32),
        Rank::new(r as u32),
    ))
}

/// What a machine played by its keys offers its player.
pub(crate) trait Keypad {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    fn seconds(&self) -> f64;
    /// The legal move of the side to move in `position` the display showed since the last look,
    /// if any.
    fn shown_move(&mut self, position: &Chess) -> Option<Move>;
    /// How long a look lasts: shorter than the dark time of a display that flashes while the
    /// machine thinks.
    fn look_time(&self) -> f64 {
        LOOK
    }
    /// What the machine needs between two looks while it thinks (an announcement cleared).
    fn between_looks(&mut self, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
}

/// Lets the machine think until its display shows the same move at every look for a while: the
/// machine's move in `position`, or `None` if it shows none in time or was stopped.
pub(crate) fn answer<M: Keypad>(
    machine: &mut M,
    position: &Chess,
    stop: &dyn Fn() -> bool,
) -> Option<Move> {
    let start = machine.seconds();
    let look = machine.look_time();
    let looks = (STEADY / look).ceil().max(1.0) as u32;
    let mut steady = 0;
    let mut last = None;
    machine.shown_move(position);
    while machine.seconds() - start < LONGEST {
        machine.run(look, stop).ok()?;
        let shown = machine.shown_move(position);
        if shown.is_some() && shown == last {
            steady += 1;
        } else {
            steady = 0;
        }
        last = shown;
        if steady >= looks {
            return shown;
        }
        machine.between_looks(stop).ok()?;
    }
    None
}
