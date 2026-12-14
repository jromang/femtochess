//! Machines with a pressure-sensory board (Novag, Fidelity), played as Sandro Ronco's
//! `mame-chessengine` interfaces play them (BSD-3-Clause): a move is two presses, on the
//! piece's square and on the square it goes to; the machine shows its own move with the LEDs
//! beside and below the board, the piece's square first, then, once that is pressed, where it
//! goes.

use shakmaty::{Bitboard, CastlingSide, Chess, Move, Position, Role, Square};

use crate::follow::{Halt, move_from_to, target};

/// How long a finger presses a square or a key, and the pause after a piece is lifted (seconds
/// of the machine's time).
pub(crate) const FINGER: f64 = 1.0;
pub(crate) const PAUSE: f64 = 0.5;
/// How often the LEDs are looked at while the machine thinks.
pub(crate) const LOOK: f64 = 0.25;
/// A square shown for this many looks is the machine's.
const STEADY: u32 = 3;
/// A move that takes longer than this (machine time) is a machine gone astray.
const LONGEST: f64 = 4.0 * 3600.0;

/// What a pressure-board machine offers its player.
pub(crate) trait PressureBoard {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    fn seconds(&self) -> f64;
    /// Presses a piece down on `square`, then waits for the rest of `seconds`.
    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt>;
    /// Presses the key of a promotion's piece.
    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    /// What the LEDs showed since the last look: one square (one rank and one file lit), and
    /// the promotion piece if the machine shows one.
    fn look(&mut self) -> (Option<Square>, Option<Role>);
    /// The squares the LEDs showed since the last look, for a machine with an LED on each
    /// square (the piece's square and where it goes may be lit together), and the promotion
    /// piece; by default the one square of [`PressureBoard::look`].
    fn look_squares(&mut self) -> (Bitboard, Option<Role>) {
        let (square, promotion) = self.look();
        (
            square.map_or(Bitboard::EMPTY, Bitboard::from_square),
            promotion,
        )
    }
    /// What the machine needs between two looks while it thinks.
    fn between_looks(&mut self, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
    /// The machine follows a castling's rook and a pawn taken en passant on its board: their
    /// squares are pressed too.
    fn follows_extra_pieces(&self) -> bool {
        true
    }
    /// What the machine wants once its own promotion's piece is put down on `to` (nothing, or
    /// the square pressed again).
    fn own_promotion(&mut self, _to: Square, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
}

/// Lets the machine run until its LEDs show the same square, the only one lit `wanted`
/// accepts, for a few looks; with the promotion piece shown at the last look.
fn shown<M: PressureBoard>(
    machine: &mut M,
    wanted: impl Fn(Square) -> bool,
    stop: &dyn Fn() -> bool,
) -> Option<(Square, Option<Role>)> {
    let start = machine.seconds();
    let mut steady = 0;
    let mut last = None;
    machine.look_squares();
    while machine.seconds() - start < LONGEST {
        machine.run(LOOK, stop).ok()?;
        let (squares, promotion) = machine.look_squares();
        let mut accepted = squares.into_iter().filter(|&s| wanted(s));
        let square = match (accepted.next(), accepted.next()) {
            (Some(s), None) => Some(s),
            _ => None,
        };
        if square.is_some() && square == last {
            steady += 1;
        } else {
            steady = 0;
        }
        last = square;
        if steady >= STEADY {
            return square.map(|s| (s, promotion));
        }
        machine.between_looks(stop).ok()?;
    }
    None
}

/// The rest of a move once its piece is put down: the rook of a castling, the pawn taken en
/// passant.
fn finish<M: PressureBoard>(
    machine: &mut M,
    position: &Chess,
    m: Move,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    if !machine.follows_extra_pieces() {
        return Ok(());
    }
    match m {
        Move::Castle { king, rook } => {
            let side = CastlingSide::from_queen_side(rook < king);
            machine.press_square(rook, FINGER, stop)?;
            machine.run(PAUSE, stop)?;
            let to = Square::from_coords(side.rook_to_file(), position.turn().backrank());
            machine.press_square(to, FINGER, stop)
        }
        Move::EnPassant { from, to } => {
            machine.press_square(Square::from_coords(to.file(), from.rank()), FINGER, stop)?;
            machine.run(PAUSE, stop)
        }
        _ => Ok(()),
    }
}

/// Plays `m`, the other side's move in `position`: presses the piece's square, then the one it
/// goes to; then the rook's squares of a castling, the square of a pawn taken en passant, a
/// promotion's piece key.
pub(crate) fn play<M: PressureBoard>(
    machine: &mut M,
    position: &Chess,
    m: Move,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    let Some(from) = m.from() else {
        return Ok(());
    };
    machine.press_square(from, FINGER, stop)?;
    machine.run(PAUSE, stop)?;
    machine.press_square(target(position, m), FINGER, stop)?;
    finish(machine, position, m, stop)?;
    if let Some(role) = m.promotion() {
        machine.run(PAUSE + FINGER, stop)?;
        machine.press_promotion(role, stop)?;
    }
    Ok(())
}

/// The machine's move in `position`: the square of the piece it moves, pressed, then the
/// square it goes to, pressed; the move completed on its board.
pub(crate) fn answer<M: PressureBoard>(
    machine: &mut M,
    position: &Chess,
    stop: &dyn Fn() -> bool,
) -> Option<Move> {
    let ours = position.us();
    let (from, _) = shown(machine, |s| ours.contains(s), stop)?;
    machine.press_square(from, FINGER, stop).ok()?;
    machine.run(PAUSE, stop).ok()?;
    let moves: Vec<Move> = position
        .legal_moves()
        .into_iter()
        .filter(|m| m.from() == Some(from))
        .collect();
    let goes_to = |s: Square| moves.iter().any(|&m| target(position, m) == s);
    let (to, mut promotion) = shown(machine, |s| s != from && goes_to(s), stop)?;
    // A promotion's piece, on LEDs that flash: a few more looks if need be.
    let promotes = moves
        .iter()
        .any(|&m| m.is_promotion() && target(position, m) == to);
    for _ in 0..5 {
        if !promotes || promotion.is_some() {
            break;
        }
        machine.run(LOOK, stop).ok()?;
        promotion = machine.look_squares().1;
    }
    let m = move_from_to(position, from, to, promotion)?;
    machine.press_square(to, FINGER, stop).ok()?;
    finish(machine, position, m, stop).ok()?;
    if m.is_promotion() {
        machine.own_promotion(to, stop).ok()?;
    }
    Some(m)
}
