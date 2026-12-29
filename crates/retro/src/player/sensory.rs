//! Machines on a sensory board that sees the pieces or feels the squares, one square shown at a
//! time, played as Sandro Ronco's `mame-chessengine` interfaces play them (BSD-3-Clause).

use shakmaty::{Bitboard, CastlingSide, Chess, Move, Position, Role, Square};

use crate::follow::{Clocked, FollowError, Halt, Shown, move_from_to, target};
use crate::player::steady::Steady;

/// How long a hand stays on a square or a finger on a key, and the pause between two touches
/// (seconds of the machine's time).
pub(crate) const FINGER: f64 = 1.0;
pub(crate) const PAUSE: f64 = 0.5;
/// How often the LEDs are looked at while the machine thinks.
pub(crate) const LOOK: f64 = 0.25;
/// A square shown for this many looks is the machine's.
const STEADY: u32 = 3;

/// A machine on a sensory board: buttons pressed under the pieces, or magnets (reed switches)
/// that see where pieces stand, as Sandro Ronco's `mame-chessengine` interfaces play them
/// (BSD-3-Clause): a move is made on the board's squares; the machine shows its own on LEDs
/// (both squares, or the piece's first and then, once it is touched, where it goes).
pub(crate) trait Sensory: Clocked {
    /// The board sees pieces (magnets): they are lifted and put down; else squares are pressed.
    fn magnets(&self) -> bool;
    /// Presses `square` (a button board), then waits for the rest of `seconds`.
    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt>;
    /// Lifts the piece on `square` or puts one there (a magnet board), then waits `seconds`.
    fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt>;
    /// Presses the key of a promotion's piece.
    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    /// The squares lit since the last look.
    fn look(&mut self) -> Bitboard;
    /// How long a look lasts: longer than the LEDs' flashing (a machine that shows its move's
    /// two squares in turn shows both in one look).
    fn look_time(&self) -> f64 {
        LOOK
    }
    /// Presses the taken pawn's square after an en passant capture (else it is taken off the
    /// board unseen, as on Yeno's board).
    fn presses_taken_pawn(&self) -> bool {
        true
    }
    /// The Chess-Master expects the captured pawn removed before either of the
    /// two squares it lights for its own en passant capture is touched.
    fn takes_pawn_first(&self) -> bool {
        false
    }
    /// Presses a castling's rook's squares on a button board (else the machine moves the rook
    /// on its own, as Fidelity's sensory boards do).
    fn presses_castling_rook(&self) -> bool {
        true
    }
    /// The piece of the machine's own promotion to `to`, if it shows it now (on its display or
    /// in its memory), or showed it at the last look (on its LEDs).
    fn promotion(&mut self, to: Square) -> Result<Option<Role>, Halt>;
    /// What the machine needs between two looks while it thinks (an announcement cleared).
    fn between_looks(&mut self, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
    /// The squares touched once the machine's promotion is read (CXG's machines want the
    /// promotion square pressed once more).
    fn after_promotion(&mut self, _to: Square, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
}

/// Picks up the piece on `square`: a press, or a lift.
fn pick<M: Sensory>(machine: &mut M, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    if machine.magnets() {
        machine.set_square(square, false, FINGER, stop)
    } else {
        machine.press_square(square, FINGER, stop)?;
        machine.run(PAUSE, stop)
    }
}

/// Puts a piece down on `square`, taking the one there first if `capture`.
fn drop<M: Sensory>(
    machine: &mut M,
    square: Square,
    capture: bool,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    if machine.magnets() {
        if capture {
            machine.set_square(square, false, PAUSE, stop)?;
        }
        machine.set_square(square, true, FINGER, stop)
    } else {
        machine.press_square(square, FINGER, stop)
    }
}

/// The rest of a move once its piece is down: a castling's rook, a pawn taken en passant.
fn finish<M: Sensory>(
    machine: &mut M,
    position: &Chess,
    m: Move,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    match m {
        Move::Castle { king, rook } => {
            if !machine.magnets() && !machine.presses_castling_rook() {
                return Ok(());
            }
            let side = CastlingSide::from_queen_side(rook < king);
            let to = Square::from_coords(side.rook_to_file(), position.turn().backrank());
            pick(machine, rook, stop)?;
            drop(machine, to, false, stop)
        }
        Move::EnPassant { from, to } => {
            let taken = Square::from_coords(to.file(), from.rank());
            if machine.magnets() {
                machine.set_square(taken, false, FINGER, stop)
            } else if machine.presses_taken_pawn() {
                machine.press_square(taken, FINGER, stop)?;
                machine.run(PAUSE, stop)
            } else {
                Ok(())
            }
        }
        _ => Ok(()),
    }
}

/// Plays `m`, the other side's move in `position`, on the machine's board: the piece taken up
/// and put down where it goes, then a castling's rook, a pawn taken en passant, a promotion's
/// piece key.
pub(crate) fn play<M: Sensory>(
    machine: &mut M,
    position: &Chess,
    m: Move,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    let Some(from) = m.from() else {
        return Ok(());
    };
    pick(machine, from, stop)?;
    drop(
        machine,
        target(position, m),
        m.is_capture() && !m.is_en_passant(),
        stop,
    )?;
    finish(machine, position, m, stop)?;
    if let Some(role) = m.promotion() {
        machine.run(PAUSE + FINGER, stop)?;
        machine.press_promotion(role, stop)?;
    }
    Ok(())
}

struct Indication {
    square: Square,
    lit: Bitboard,
    at: f64,
}

/// Lets the machine run until its LEDs show the same square, the only lit one `wanted`
/// accepts, for a few looks; the square, and the machine's time at the first of those looks.
/// `None` if none shows within `longest` seconds of the machine's time, or it was stopped.
fn shown<M: Sensory>(
    machine: &mut M,
    wanted: Bitboard,
    longest: f64,
    stop: &dyn Fn() -> bool,
) -> Result<Indication, FollowError> {
    let start = machine.seconds();
    let mut steady = Steady::new(STEADY, start);
    machine.look();
    while machine.seconds() - start < longest {
        machine.run(machine.look_time(), stop)?;
        let lit = machine.look();
        let square = (lit & wanted).single_square();
        if let Some((square, at)) = steady.look(square, machine.seconds()) {
            return Ok(Indication { square, lit, at });
        }
        machine.between_looks(stop)?;
    }
    Err(FollowError::Silent)
}

/// The machine's move in `position`: the square of the piece it moves, taken up, then the
/// square it goes to, where it is put down; the move completed on its board (a castling's rook,
/// a pawn taken en passant, a promotion's piece read on the machine), shown since its piece's
/// square was. `None` if a square does not show within `longest` seconds of the machine's time,
/// or it was stopped.
pub(crate) fn answer<M: Sensory>(
    machine: &mut M,
    position: &Chess,
    longest: f64,
    stop: &dyn Fn() -> bool,
) -> Result<Shown, FollowError> {
    let moves = position.legal_moves();
    let movable = moves
        .iter()
        .filter_map(|m| m.from())
        .fold(Bitboard::EMPTY, |b, s| b | Bitboard::from_square(s));
    let Indication {
        square: from,
        lit,
        at,
    } = shown(machine, movable, longest, stop)?;
    if machine.takes_pawn_first()
        && let Some(&m) = moves.iter().find(|m| {
            m.is_en_passant()
                && m.from() == Some(from)
                && lit == Bitboard::from_square(from).with(m.to())
        })
    {
        finish(machine, position, m, stop)?;
        pick(machine, from, stop)?;
        drop(machine, m.to(), false, stop)?;
        return Ok(Shown { m, at });
    }
    pick(machine, from, stop)?;
    let targets = moves
        .iter()
        .filter(|m| m.from() == Some(from))
        .fold(Bitboard::EMPTY, |b, &m| {
            b | Bitboard::from_square(target(position, m))
        });
    let to = shown(
        machine,
        targets & !Bitboard::from_square(from),
        longest,
        stop,
    )?
    .square;
    let promotes = moves
        .iter()
        .any(|&m| m.from() == Some(from) && m.is_promotion() && target(position, m) == to);
    let mut promotion = None;
    if promotes {
        promotion = machine.promotion(to)?;
    }
    let capture = position.board().piece_at(to).is_some();
    drop(machine, to, capture, stop)?;
    let m = if promotes {
        // Some machines tell their piece only once the pawn is down.
        for _ in 0..5 {
            if promotion.is_some() {
                break;
            }
            machine.look();
            machine.run(machine.look_time(), stop)?;
            machine.look();
            promotion = machine.promotion(to)?;
        }
        if promotion.is_some() {
            machine.after_promotion(to, stop)?;
        }
        move_from_to(position, from, to, promotion)
    } else {
        move_from_to(position, from, to, None)
    }
    .ok_or(FollowError::Misread)?;
    finish(machine, position, m, stop)?;
    Ok(Shown { m, at })
}
