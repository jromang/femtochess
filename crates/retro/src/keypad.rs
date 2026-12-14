//! Machines played on their keys, without a sensory board, as Sandro Ronco's
//! `mame-chessengine` interfaces play them (BSD-3-Clause): the other side's move typed (its two
//! squares, then the machine's Enter), the machine's own move read on its display until it shows
//! it steadily.

use shakmaty::{Chess, File, Move, Rank, Square};

use crate::follow::Halt;

/// How often the display is looked at while the machine thinks.
pub(crate) const LOOK: f64 = 0.25;
/// A move shown for this many looks is the machine's.
const STEADY: u32 = 3;
/// A move that takes longer than this (machine time) is a machine gone astray.
const LONGEST: f64 = 4.0 * 3600.0;

/// What a machine played on its keys offers its player.
pub(crate) trait Keypad {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    fn seconds(&self) -> f64;
    /// The move of the side to move in `position` the display showed since the last look, if
    /// any.
    fn shown_move(&mut self, position: &Chess) -> Option<Move>;
    /// How long a look at the machine lasts.
    fn look(&self) -> f64 {
        LOOK
    }
}

/// Lets the machine think until it shows the same move for a few looks.
pub(crate) fn answer<M: Keypad>(
    machine: &mut M,
    position: &Chess,
    stop: &dyn Fn() -> bool,
) -> Option<Move> {
    let start = machine.seconds();
    let mut steady = 0;
    let mut last = None;
    machine.shown_move(position);
    while machine.seconds() - start < LONGEST {
        machine.run(machine.look(), stop).ok()?;
        let shown = machine.shown_move(position);
        if shown.is_some() && shown == last {
            steady += 1;
        } else {
            steady = 0;
        }
        last = shown;
        if steady >= STEADY {
            return shown;
        }
    }
    None
}

/// The 7-segment patterns of the files' letters, A to H (`b` and `d` in lower case).
const FILES: [u8; 8] = [0x77, 0x7c, 0x39, 0x5e, 0x79, 0x71, 0x3d, 0x76];
/// The 7-segment patterns of the ranks' digits, 1 to 8.
const RANKS: [u8; 8] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f];

/// The square two 7-segment digits show: a file's letter, a rank's digit.
pub(crate) fn square_of(file: u8, rank: u8) -> Option<Square> {
    let f = FILES.iter().position(|&p| p == file & 0x7f)?;
    let r = RANKS.iter().position(|&p| p == rank & 0x7f)?;
    Some(Square::from_coords(
        File::new(f as u32),
        Rank::new(r as u32),
    ))
}
