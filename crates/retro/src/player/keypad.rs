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

use shakmaty::{Chess, Move, Square};

use crate::follow::{Clocked, FollowError, Halt, Shown, move_from_to};
use crate::player::steady::Steady;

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
    /// A machine may also announce the end of the game on a separate lamp.
    fn read_reply(&mut self, position: &Chess) -> Result<Option<Move>, FollowError> {
        Ok(self.shown_move(position))
    }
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
) -> Result<Shown, FollowError> {
    let start = machine.seconds();
    let look = machine.look_time();
    let looks = (machine.steady_time() / look).ceil().max(1.0) as u32;
    let mut steady = Steady::new(looks, start);
    machine.shown_move(position);
    while machine.seconds() - start < longest {
        machine.watch(look, stop)?;
        let shown = machine.read_reply(position)?;
        if let Some((m, at)) = steady.look(shown, machine.seconds()) {
            return Ok(Shown { m, at });
        }
        machine.between_looks(stop)?;
    }
    Err(FollowError::Silent)
}
