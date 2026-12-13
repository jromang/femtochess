//! A machine on its ROM kept in step with a game, as Sandro Ronco's `mame-chessengine` plays
//! them (BSD-3-Clause): the other side's moves made by hand on its board, its own move read on
//! its LEDs, and a copy of the machine after each position of the game to go back to on a
//! takeback. The Mephisto and Novag machines share it.

use shakmaty::{CastlingSide, Chess, Color, Move, Position, Role, Square};

/// Why a run stopped early.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Halt {
    Stopped,
    /// The CPU met an instruction it cannot run.
    Crashed,
}

/// A machine played by hand.
pub trait Hands: Clone {
    /// Plays `m`, the other side's move in `position`, on the machine's board.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    /// Asks the machine to play White from the starting position.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    /// Lets the machine think until it shows its move in `position`, and completes the move on
    /// its board; `None` if it shows none or was stopped.
    fn answer(&mut self, position: &Chess, stop: &dyn Fn() -> bool) -> Option<Move>;
}

/// The machine after each position of the game so far (waiting for that side's move, or
/// thinking about it).
#[derive(Clone, Debug)]
pub struct Follower<M> {
    known: Vec<(Chess, M)>,
}

impl<M> Default for Follower<M> {
    fn default() -> Self {
        Follower { known: Vec::new() }
    }
}

impl<M: Hands> Follower<M> {
    /// Forgets the game: the next move starts from a machine switched on.
    pub fn clear(&mut self) {
        self.known.clear();
    }

    /// The machine's move in `position` after the game `history`, or `None` if it cannot follow
    /// the game (it did not start from the starting position, or its own move was replaced), or
    /// was stopped. `switched_on` gives the machine at the starting position, at its level.
    pub fn find(
        &mut self,
        switched_on: impl FnOnce() -> Result<M, Halt>,
        position: &Chess,
        history: &[Chess],
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        let positions: Vec<&Chess> = if history.last().is_some_and(|last| last == position) {
            history.iter().collect()
        } else {
            history.iter().chain([position]).collect()
        };
        if *positions[0] != Chess::default() {
            return None;
        }
        let ours = position.turn();
        // The longest stretch of the game the machine already knows.
        let same = self
            .known
            .iter()
            .zip(&positions)
            .take_while(|((known, _), p)| known == **p)
            .count();
        self.known.truncate(same);
        let mut machine = match self.known.last() {
            Some((_, m)) => m.clone(),
            None => {
                let m = switched_on().ok()?;
                self.known.push((Chess::default(), m.clone()));
                m
            }
        };
        // The rest of the game on the board: the other side's moves by hand; a move of the
        // machine's side it did not choose cannot be given to it.
        for pair in positions[self.known.len() - 1..].windows(2) {
            let m = move_between(pair[0], pair[1])?;
            if pair[0].turn() == ours {
                return None;
            }
            machine.play(pair[0], m, stop).ok()?;
            self.known.push((pair[1].clone(), machine.clone()));
        }
        if position.turn() == Color::White && *position == Chess::default() {
            machine.go(stop).ok()?;
        }
        let m = machine.answer(position, stop)?;
        let mut after = position.clone();
        after.play_unchecked(m);
        self.known.push((after, machine));
        Some(m)
    }
}

/// The move from one position to the next.
pub(crate) fn move_between(before: &Chess, after: &Chess) -> Option<Move> {
    before.legal_moves().into_iter().find(|&m| {
        let mut played = before.clone();
        played.play_unchecked(m);
        played.board() == after.board() && played.turn() == after.turn()
    })
}

/// Where a move takes its piece, as a machine shows it: a castling is the king's move.
pub(crate) fn target(position: &Chess, m: Move) -> Square {
    match m {
        Move::Castle { king, rook } => Square::from_coords(
            CastlingSide::from_queen_side(rook < king).king_to_file(),
            position.turn().backrank(),
        ),
        _ => m.to(),
    }
}

/// The legal move from `from` to `to` (a castling shown as the king's move), promoting to
/// `promotion` (a queen if none is shown).
pub(crate) fn move_from_to(
    position: &Chess,
    from: Square,
    to: Square,
    promotion: Option<Role>,
) -> Option<Move> {
    let wanted = promotion.unwrap_or(Role::Queen);
    position
        .legal_moves()
        .into_iter()
        .filter(|&m| m.from() == Some(from) && target(position, m) == to)
        .find(|m| m.promotion().is_none_or(|role| role == wanted))
}
