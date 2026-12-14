//! Machines without a sensory board, as Sandro Ronco's `mame-chessengine` interfaces play them
//! (BSD-3-Clause): the player keeps the game on a board of their own, types the other side's
//! moves on the machine's keypad (the squares' keys, then Enter), and reads the machine's moves
//! on its display, which it makes on its own board itself. The Chess Challengers 1 to 10 and the
//! machines of the GDR share it.

use shakmaty::{Chess, File, Move, Rank, Square};

use crate::follow::{Halt, move_from_to};

/// How long a finger stays on a key, and on Enter (seconds of the machine's time).
pub(crate) const KEY: f64 = 0.5;
pub(crate) const ENTER: f64 = 1.0;
/// How often the display is looked at while the machine thinks.
pub(crate) const LOOK: f64 = 0.25;
/// A move shown for this many looks is the machine's.
const STEADY: u32 = 3;
/// A move that takes longer than this (machine time) is a machine gone astray.
const LONGEST: f64 = 4.0 * 3600.0;

/// The files a to h, and the ranks 1 to 8, as most of these machines show them on 7-segment
/// digits (bit 0 segment a … bit 6 g): `A b C d E F g H` (g like a 9) and the digits.
pub(crate) const FILES: [u8; 8] = [0x77, 0x7c, 0x39, 0x5e, 0x79, 0x71, 0x6f, 0x76];
pub(crate) const RANKS: [u8; 8] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f];

/// The square a file's and a rank's segments show, in the tables `files` and `ranks`.
pub(crate) fn square_shown(file: u8, rank: u8, files: &[u8; 8], ranks: &[u8; 8]) -> Option<Square> {
    let f = files.iter().position(|&d| d == file & 0x7f)?;
    let r = ranks.iter().position(|&d| d == rank & 0x7f)?;
    Some(Square::from_coords(
        File::new(f as u32),
        Rank::new(r as u32),
    ))
}

/// The move of `position` from `from` to `to` (a castling shown as the king's move), a
/// promotion to a queen.
pub(crate) fn move_shown(
    position: &Chess,
    from: Option<Square>,
    to: Option<Square>,
) -> Option<Move> {
    move_from_to(position, from?, to?, None)
}

/// A machine played on its keypad.
pub(crate) trait Keypad {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    fn seconds(&self) -> f64;
    /// Types `m`, the other side's move in `position`.
    fn enter(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    /// The move of the side to move in `position` the display showed since the last look, if
    /// any.
    fn shown(&mut self, position: &Chess) -> Option<Move>;
    /// How long a look lasts: longer than the display's flashing.
    fn look_time(&self) -> f64 {
        LOOK
    }
}

/// Lets the machine think until its display shows the same move for a few looks: its move,
/// which it has made on its own board.
pub(crate) fn answer<M: Keypad>(
    machine: &mut M,
    position: &Chess,
    stop: &dyn Fn() -> bool,
) -> Option<Move> {
    let start = machine.seconds();
    let mut steady = 0;
    let mut last = None;
    machine.shown(position);
    while machine.seconds() - start < LONGEST {
        machine.run(machine.look_time(), stop).ok()?;
        let shown = machine.shown(position);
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
