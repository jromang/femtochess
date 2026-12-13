//! Hegener + Glaser's modular sensor board, as Sandro Ronco's `mame-chessengine` interfaces play
//! the machines on it (BSD-3-Clause): a move is made by lifting and putting pieces on the
//! board's sensors; the machine shows its own move, on the board's LEDs or its display, until
//! it is made on the board. The 6502 and 68000 Mephistos share it.

use shakmaty::{CastlingSide, Chess, Move, Position, Role, Square};

use crate::follow::Halt;
use crate::mephisto::Key;

/// How long a hand stays on a square, a finger on a key (seconds of the machine's time).
pub(crate) const HAND: f64 = 0.6;
pub(crate) const FINGER: f64 = 1.0;
/// How often the machine is looked at while it thinks.
const LOOK: f64 = 0.25;
/// A move shown for this many looks is the machine's.
const STEADY: u32 = 3;
/// A move that takes longer than this (machine time) is a machine gone astray.
const LONGEST: f64 = 4.0 * 3600.0;

/// What a machine on the sensor board offers its player.
pub(crate) trait SensorBoard {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    fn seconds(&self) -> f64;
    fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    /// Lifts the piece on `square` (or puts one there), then waits `seconds`.
    fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt>;
    fn display_text(&self) -> String;
    /// The key that tells a promotion's piece.
    fn promotion_key(&self, role: Role) -> Key;
    /// The move of the side to move in `position` the machine showed since the last look, if
    /// any.
    fn shown_move(&mut self, position: &Chess) -> Option<Move>;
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

/// Makes a move by hand on the machine's board; a promotion is told with the piece's key, then
/// ENT.
pub(crate) fn play<M: SensorBoard>(
    machine: &mut M,
    position: &Chess,
    m: Move,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    // A machine showing TIME or A1A1 wants CL first (Ronco's interface for MM IV).
    if matches!(machine.display_text().as_str(), "TI7E" | "A1A1") {
        machine.press(Key::Cl, FINGER, stop)?;
    }
    for (square, put) in touches(position, m) {
        machine.set_square(square, put, HAND, stop)?;
    }
    if let Some(role) = m.promotion() {
        let key = machine.promotion_key(role);
        machine.press(key, FINGER, stop)?;
        machine.press(Key::Ent, FINGER, stop)?;
    }
    Ok(())
}

/// Lets the machine think until it shows the same move for a few looks, then makes the move on
/// its board.
pub(crate) fn answer<M: SensorBoard>(
    machine: &mut M,
    position: &Chess,
    stop: &dyn Fn() -> bool,
) -> Option<Move> {
    let start = machine.seconds();
    let mut steady = 0;
    let mut last = None;
    machine.shown_move(position);
    while machine.seconds() - start < LONGEST {
        machine.run(LOOK, stop).ok()?;
        let shown = machine.shown_move(position);
        if shown.is_some() && shown == last {
            steady += 1;
        } else {
            steady = 0;
        }
        last = shown;
        if steady >= STEADY {
            let m = shown?;
            play(machine, position, m, stop).ok()?;
            return Some(m);
        }
    }
    None
}
