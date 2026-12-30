//! Hegener + Glaser's modular sensor board, as Sandro Ronco's `mame-chessengine` interfaces play
//! the machines on it (BSD-3-Clause): a move is made by lifting and putting pieces on the
//! board's sensors; the machine shows its own move, on the board's LEDs or its display, until
//! it is made on the board. The 6502 and 68000 Mephistos share it, and other makers' boards of
//! magnets.

use shakmaty::{Bitboard, CastlingSide, Chess, Move, Position, Role, Square};

use crate::follow::{Clocked, FollowError, Halt, Shown};
use crate::player::steady::Steady;

/// How long a hand stays on a square, a finger on a key (seconds of the machine's time).
pub(crate) const HAND: f64 = 0.6;
pub(crate) const FINGER: f64 = 1.0;
/// How often the machine is looked at while it thinks.
pub(crate) const LOOK: f64 = 0.25;
/// A move shown for this many looks is the machine's.
const STEADY: u32 = 3;

/// What a machine on the sensor board offers its player.
pub(crate) trait SensorBoard: Clocked {
    /// Lifts the piece on `square` (or puts one there), then waits `seconds`.
    fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt>;
    /// Presses what tells the piece `role` of a promotion made on its board.
    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    /// The move of the side to move in `position` the machine showed since the last look, if
    /// any.
    fn shown_move(&mut self, position: &Chess) -> Option<Move>;
    /// What the machine needs before pieces are moved on its board (a display cleared).
    fn before_move(&mut self, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
    /// Some modules miss the first lift of their own capture while flashing the LEDs.
    fn confirm_lift(&mut self, _from: Square, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
    /// How long a look at the machine lasts: longer than its LEDs' flashing.
    fn look(&self) -> f64 {
        LOOK
    }
    /// How long the machine is left alone once its move is seen, before the move is made on
    /// its board (seconds; some do not read the board while they announce their move).
    fn settle(&self) -> f64 {
        0.0
    }
    /// The piece of the machine's own promotion, asked by its keys while it shows the move, or
    /// once it is made; `None` if it does not tell it.
    fn promotion_asked(&mut self, _stop: &dyn Fn() -> bool) -> Result<Option<Role>, Halt> {
        Ok(None)
    }
    /// The piece of the machine's own promotion on `to`, asked once the move is made on its
    /// board, when neither its display nor its LEDs told it; `None` if it cannot be asked.
    fn promotion_after(
        &mut self,
        _to: Square,
        _stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        Ok(None)
    }
    /// What the machine wants once its own promotion's piece, `role`, is put down (nothing, or
    /// the piece's key: some machines wait for it before they go on).
    fn own_promotion(&mut self, _role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
    /// What the machine needs between two looks while it thinks (a piece lifted to see where
    /// it goes).
    fn between_looks(&mut self, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
}

/// The squares of a move lit on the board: the one of a piece of the side to move, and the other.
pub(crate) fn two_lit(position: &Chess, lit: Bitboard) -> Option<(Square, Square)> {
    let from = (lit & position.us()).single_square()?;
    let to = lit.without(from).single_square()?;
    Some((from, to))
}

/// The squares a hand touches for a move, in order: `false` lifts, `true` puts.
fn touches(position: &Chess, m: Move) -> Vec<(Square, bool)> {
    match m {
        Move::Normal {
            from, to, capture, ..
        } => {
            let mut t = vec![(from, false)];
            if capture.is_some() {
                t.push((to, false));
            }
            t.push((to, true));
            t
        }
        Move::EnPassant { from, to } => vec![
            (from, false),
            (to, true),
            (Square::from_coords(to.file(), from.rank()), false),
        ],
        Move::Castle { king, rook } => {
            let side = CastlingSide::from_queen_side(rook < king);
            let back = position.turn().backrank();
            vec![
                (king, false),
                (Square::from_coords(side.king_to_file(), back), true),
                (rook, false),
                (Square::from_coords(side.rook_to_file(), back), true),
            ]
        }
        Move::Put { .. } => Vec::new(),
    }
}

enum Mover {
    Player,
    Machine,
}

/// Moves a move's pieces on the machine's board.
fn place<M: SensorBoard>(
    machine: &mut M,
    position: &Chess,
    m: Move,
    mover: Mover,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    machine.before_move(stop)?;
    for (square, put) in touches(position, m) {
        machine.set_square(square, put, HAND, stop)?;
        if matches!(mover, Mover::Machine)
            && matches!(m, Move::Normal { from, capture: Some(_), .. } if from == square)
        {
            machine.confirm_lift(square, stop)?;
        }
    }
    Ok(())
}

/// Makes a move by hand on the machine's board; a promotion's piece is told once it is down.
pub(crate) fn play<M: SensorBoard>(
    machine: &mut M,
    position: &Chess,
    m: Move,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    place(machine, position, m, Mover::Player, stop)?;
    if let Some(role) = m.promotion() {
        machine.press_promotion(role, stop)?;
    }
    Ok(())
}

/// Lets the machine think until it shows the same move for a few looks, then makes the move on
/// its board; `None` if it shows none within `longest` seconds of its time, or was stopped.
pub(crate) fn answer<M: SensorBoard>(
    machine: &mut M,
    position: &Chess,
    longest: f64,
    stop: &dyn Fn() -> bool,
) -> Result<Shown, FollowError> {
    let start = machine.seconds();
    let mut steady = Steady::new(STEADY, start);
    machine.shown_move(position);
    while machine.seconds() - start < longest {
        machine.run(machine.look(), stop)?;
        let shown = machine.shown_move(position);
        if let Some((m, since)) = steady.look(shown, machine.seconds()) {
            let settle = machine.settle();
            if settle > 0.0 {
                machine.run(settle, stop)?;
            }
            if !m.is_promotion() {
                place(machine, position, m, Mover::Machine, stop)?;
                return Ok(Shown { m, at: since });
            }
            // Its own promotion: the piece asked before the move is made, else after (some
            // machines tell it only then), else a queen; the piece put down, then its key if
            // the machine waits for it.
            let mut piece = machine.promotion_asked(stop)?;
            place(machine, position, m, Mover::Machine, stop)?;
            if piece.is_none() {
                piece = machine.promotion_asked(stop)?;
            }
            if piece.is_none() {
                piece = machine.promotion_after(m.to(), stop)?;
            }
            // A machine that cannot be asked keeps the piece it showed.
            let shown = Shown { m, at: since }.promoting(position, piece.or(m.promotion()))?;
            machine.own_promotion(shown.m.promotion().ok_or(FollowError::Misread)?, stop)?;
            return Ok(shown);
        }
        machine.between_looks(stop)?;
    }
    Err(FollowError::Silent)
}
