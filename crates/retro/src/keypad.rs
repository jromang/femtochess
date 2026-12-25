//! Machines played by their keys alone, without a board that sees the pieces, as Sandro Ronco's
//! `mame-chessengine` interfaces play them (BSD-3-Clause): the player keeps the game on a board
//! of their own and types the other side's moves on the machine's keys (the squares' letters and
//! digits, then the key that enters the move); the machine's own move is read on its display,
//! each square a letter and a digit (or the board an LCD draws), and made on the player's board
//! only.
//!
//! What is typed differs from machine to machine and stays in each driver; what they share is how
//! the machine's move is read: its display looked at every [`LOOK`] until it shows the same legal
//! move of the side to move at every look for [`STEADY`] seconds, each machine with its own look
//! and steadiness if it needs them ([`Keypad::look_time`], [`Keypad::steady_time`]).
//!
//! The 6502 machines (the Mark V and VI, the Super System III and IV, the Intelligent Chess, the
//! Chessmate), the F8, COSMAC, MCS-48 and AVR ones (Boris, the CompuChess, the Chess Travelers,
//! the first Mephistos, Mattel's Computer Chess, the AVR-Max…) and the Z80 and 8080 ones (the
//! Chess Challengers, the SC 2 and SLC 1) share it.

use shakmaty::{Chess, File, Move, Rank, Square};

use crate::follow::{Clocked, Halt, Shown, move_from_to};

/// How long a finger stays on a key, and on Enter (seconds of the machine's time), for the
/// machines typed as Ronco's Z80 and 8080 interfaces type them.
pub(crate) const KEY: f64 = 0.5;
pub(crate) const ENTER: f64 = 1.0;
/// How often the display is looked at while the machine thinks (seconds of its time).
pub(crate) const LOOK: f64 = 0.25;
/// A move shown at every look for this long (seconds of the machine's time, three looks of a
/// quarter of a second) is the machine's: a display that flashes while the machine thinks (its
/// best move so far) is not steady.
const STEADY: f64 = 0.75;

/// The files a to h as 7-segment patterns (bit 0 segment a … bit 6 g): `A b C d E F G H`.
pub(crate) const FILES: [u8; 8] = [0x77, 0x7c, 0x39, 0x5e, 0x79, 0x71, 0x3d, 0x76];
/// The files a to h as the Chess Challengers and the SC 2 show them: `A b C d E F g H`, the g
/// like a 9.
pub(crate) const FILES_LOW_G: [u8; 8] = [0x77, 0x7c, 0x39, 0x5e, 0x79, 0x71, 0x6f, 0x76];
/// The ranks 1 to 8 as 7-segment patterns.
pub(crate) const RANKS: [u8; 8] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f];

/// The square a letter and a digit of a 7-segment display show, in [`FILES`] and [`RANKS`]
/// (the dots ignored).
pub(crate) fn square_shown(file: u8, rank: u8) -> Option<Square> {
    square_in(file, rank, &FILES, &RANKS)
}

/// The square a file's and a rank's segments show, in the tables `files` and `ranks` (the dots
/// ignored).
pub(crate) fn square_in(file: u8, rank: u8, files: &[u8; 8], ranks: &[u8; 8]) -> Option<Square> {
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

/// What a machine played by its keys offers its player.
pub(crate) trait Keypad: Clocked {
    /// Runs the machine as [`Clocked::run`] does while its display must be watched: for the
    /// machines whose display flashes or changes too fast for a look now and then.
    fn watch(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(seconds, stop)
    }
    /// The legal move of the side to move in `position` the display showed since the last look,
    /// if any.
    fn shown_move(&mut self, position: &Chess) -> Option<Move>;
    /// How long a look lasts (seconds of the machine's time): longer than the display's
    /// multiplexing, shorter than the dark time of a display that flashes while the machine
    /// thinks.
    fn look_time(&self) -> f64 {
        LOOK
    }
    /// How long the same move must show at every look to be the machine's (seconds of its time,
    /// rounded up to whole looks, one at least).
    fn steady_time(&self) -> f64 {
        STEADY
    }
    /// What the machine needs between two looks while it thinks (an announcement cleared).
    fn between_looks(&mut self, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
}

/// Lets the machine think until its display shows the same move at every look for a while: the
/// machine's move in `position`, shown since the first of those looks, or `None` if it shows
/// none within `longest` seconds of its time, or was stopped.
pub(crate) fn answer<M: Keypad>(
    machine: &mut M,
    position: &Chess,
    longest: f64,
    stop: &dyn Fn() -> bool,
) -> Option<Shown> {
    let start = machine.seconds();
    let look = machine.look_time();
    let looks = (machine.steady_time() / look).ceil().max(1.0) as u32;
    let mut steady = 0;
    let mut last = None;
    let mut since = start;
    machine.shown_move(position);
    while machine.seconds() - start < longest {
        machine.watch(look, stop).ok()?;
        let shown = machine.shown_move(position);
        if shown.is_some() && shown == last {
            steady += 1;
        } else {
            steady = 0;
            since = machine.seconds();
        }
        last = shown;
        if steady >= looks {
            return shown.map(|m| Shown { m, at: since });
        }
        machine.between_looks(stop).ok()?;
    }
    None
}
