//! Machines with a pressure-sensory board (Novag, Fidelity), played as Sandro Ronco's
//! `mame-chessengine` interfaces play them (BSD-3-Clause): a move is two presses, on the
//! piece's square and on the square it goes to; the machine shows its own move with the LEDs
//! beside and below the board, the piece's square first, then, once that is pressed, where it
//! goes.

use shakmaty::{Bitboard, CastlingSide, Chess, Move, Position, Role, Square};

use crate::follow::{Clocked, FollowError, Halt, Shown, move_from_to, target};
use crate::player::steady::Steady;

/// How long a finger presses a square or a key, and the pause after a piece is lifted (seconds
/// of the machine's time).
pub(crate) const FINGER: f64 = 1.0;
pub(crate) const PAUSE: f64 = 0.5;
/// How often the LEDs are looked at while the machine thinks.
pub(crate) const LOOK: f64 = 0.25;
/// A square shown for this many looks is the machine's.
const STEADY: u32 = 3;

/// What a pressure-board machine offers its player.
pub(crate) trait PressureBoard: Clocked {
    /// Runs the machine as [`Clocked::run`] does while its display must be watched: for the
    /// machines whose display flashes or changes too fast for a look now and then.
    fn watch(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(seconds, stop)
    }
    /// Presses a piece down on `square`, then waits for the rest of `seconds`.
    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt>;
    /// Some ROMs commit the piece as soon as the target square is pressed.
    fn promotion_before_target(&self) -> bool {
        false
    }
    /// Presses the key of a promotion's piece.
    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    /// What the LEDs showed since the last look: one square (one rank and one file lit), and
    /// the promotion piece if the machine shows one.
    fn look(&mut self) -> (Option<Square>, Option<Role>);
    /// The squares the LEDs showed since the last look (machines with an LED on each square
    /// may show the move's two squares at once), and the promotion piece if one is shown; by
    /// default, [`PressureBoard::look`]'s square.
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
    /// What the machine wants once its own promotion's piece, `role`, is put down on `to`
    /// (nothing, the square pressed again, or the piece's key: some machines wait for it before
    /// they go on).
    fn own_promotion(
        &mut self,
        _to: Square,
        _role: Role,
        _stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Ok(())
    }
    /// The piece of the machine's own promotion on `to`, asked once the move is made on its
    /// board, when its LEDs did not show it; `None` if it cannot be asked (a queen, then).
    fn promotion_after(
        &mut self,
        _to: Square,
        _stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        Ok(None)
    }
    /// The machine follows a castling's rook pressed on its board (by default, as it follows
    /// the extra pieces).
    fn follows_castling_rook(&self) -> bool {
        self.follows_extra_pieces()
    }
    /// Some magnetic boards start thinking as soon as the king lands.
    fn lift_castling_rook(&mut self, rook: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press_square(rook, FINGER, stop)?;
        self.watch(PAUSE, stop)
    }
    /// The machine follows a pawn taken en passant pressed on its board (by default, as it
    /// follows the extra pieces).
    fn follows_en_passant(&self) -> bool {
        self.follows_extra_pieces()
    }
}

/// Lets the machine run until its LEDs show the same square, the one `wanted` accepts among
/// those lit, for a few looks; with the promotion piece shown at the last look, and the
/// machine's time at the first of those looks. `None` if none shows within `longest` seconds of
/// the machine's time, or it was stopped.
fn shown<M: PressureBoard>(
    machine: &mut M,
    wanted: impl Fn(Square) -> bool,
    longest: f64,
    stop: &dyn Fn() -> bool,
) -> Result<(Square, Option<Role>, f64), FollowError> {
    let start = machine.seconds();
    let mut steady = Steady::new(STEADY, start);
    machine.look_squares();
    while machine.seconds() - start < longest {
        machine.watch(LOOK, stop)?;
        let (lit, promotion) = machine.look_squares();
        let square = lit
            .into_iter()
            .filter(|&s| wanted(s))
            .fold(Bitboard::EMPTY, shakmaty::Bitboard::with)
            .single_square();
        if let Some((square, since)) = steady.look(square, machine.seconds()) {
            return Ok((square, promotion, since));
        }
        machine.between_looks(stop)?;
    }
    Err(FollowError::Silent)
}

/// The rest of a move once its piece is put down: the rook of a castling, the pawn taken en
/// passant.
fn finish<M: PressureBoard>(
    machine: &mut M,
    position: &Chess,
    m: Move,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    match m {
        Move::Castle { king, rook } if machine.follows_castling_rook() => {
            let side = CastlingSide::from_queen_side(rook < king);
            machine.lift_castling_rook(rook, stop)?;
            let to = Square::from_coords(side.rook_to_file(), position.turn().backrank());
            machine.press_square(to, FINGER, stop)
        }
        Move::EnPassant { from, to } if machine.follows_en_passant() => {
            machine.press_square(Square::from_coords(to.file(), from.rank()), FINGER, stop)?;
            machine.watch(PAUSE, stop)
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
    machine.watch(PAUSE, stop)?;
    let early = machine.promotion_before_target();
    if let Some(role) = m.promotion().filter(|_| early) {
        machine.press_promotion(role, stop)?;
    }
    machine.press_square(target(position, m), FINGER, stop)?;
    finish(machine, position, m, stop)?;
    if let Some(role) = m.promotion().filter(|_| !early) {
        machine.watch(PAUSE + FINGER, stop)?;
        machine.press_promotion(role, stop)?;
    }
    Ok(())
}

/// The machine's move in `position`: the square of the piece it moves, pressed, then the
/// square it goes to, pressed; the move completed on its board, shown since its piece's square
/// was. `None` if a square does not show within `longest` seconds of the machine's time, or it
/// was stopped.
pub(crate) fn answer<M: PressureBoard>(
    machine: &mut M,
    position: &Chess,
    longest: f64,
    stop: &dyn Fn() -> bool,
) -> Result<Shown, FollowError> {
    let ours = position.us();
    let (from, _, at) = shown(machine, |s| ours.contains(s), longest, stop)?;
    machine.press_square(from, FINGER, stop)?;
    machine.watch(PAUSE, stop)?;
    let moves: Vec<Move> = position
        .legal_moves()
        .into_iter()
        .filter(|m| m.from() == Some(from))
        .collect();
    let goes_to = |s: Square| moves.iter().any(|&m| target(position, m) == s);
    let (to, mut promotion, _) = shown(machine, |s| s != from && goes_to(s), longest, stop)?;
    // A promotion's piece, on LEDs that flash: a few more looks if need be.
    let promotes = moves
        .iter()
        .any(|&m| m.is_promotion() && target(position, m) == to);
    for _ in 0..5 {
        if !promotes || promotion.is_some() {
            break;
        }
        machine.watch(LOOK, stop)?;
        promotion = machine.look_squares().1;
    }
    let mut m = move_from_to(position, from, to, promotion).ok_or(FollowError::Misread)?;
    machine.press_square(to, FINGER, stop)?;
    finish(machine, position, m, stop)?;
    if m.is_promotion() {
        // The piece shown, else asked once the move is made (some machines tell it only
        // then), else the queen the move was read as.
        if promotion.is_none()
            && let Some(asked) = machine.promotion_after(to, stop)?
        {
            m = move_from_to(position, from, to, Some(asked)).ok_or(FollowError::Misread)?;
        }
        machine.own_promotion(to, m.promotion().ok_or(FollowError::Misread)?, stop)?;
    }
    Ok(Shown { m, at })
}
