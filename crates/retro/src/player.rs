//! The player's hands and eyes, whatever the machine: how its keys are pressed, its pieces moved
//! and its own move read, by the kind of board it has.
//!
//! - [`keypad`]: no board that sees the pieces, the moves typed;
//! - [`pressure`]: a board of squares to press, the machine's move shown a square at a time;
//! - [`sensors`]: a board of magnets, the machine's move shown whole;
//! - [`sensory`]: squares to press or magnets, the machine's move shown a square at a time.
//!
//! What a machine shows is its move once it is [`steady`].

mod indication;
pub(crate) mod keypad;
mod keys;
pub(crate) use keys::{key, press};
pub(crate) mod pressure;
pub(crate) mod sensors;
pub(crate) mod sensory;
pub(crate) mod steady;
#[cfg(test)]
mod tests;

use crate::follow::FollowError;
use shakmaty::{Chess, Color, Move, Piece, Position, Role, Square};

/// Sargon and Schach use ten cells per rank and the same piece
/// numbers. Their different flags for moved pieces sit outside bits 0..2.
pub(crate) fn mailbox_reply(position: &Chess, ram: &[u8]) -> Result<Move, FollowError> {
    board_reply(position, |sq| {
        let code = *ram.get(usize::from(sq.file()) + 10 * usize::from(sq.rank()))?;
        Role::ALL
            .get(usize::from((code & 7).checked_sub(1)?))
            .map(|role| role.of(Color::from_white(code & 128 == 0)))
    })
}

/// Read a committed board at the keyboard prompt. A transient search
/// position or a rejected keystroke must never become a guessed reply.
pub(crate) fn board_reply(
    position: &Chess,
    read: impl Fn(Square) -> Option<Piece>,
) -> Result<Move, FollowError> {
    let mut board = shakmaty::Board::empty();
    for square in Square::ALL {
        if let Some(piece) = read(square) {
            board.set_piece_at(square, piece);
        }
    }
    position
        .legal_moves()
        .into_iter()
        .find(|&m| {
            let mut after = position.clone();
            after.play_unchecked(m);
            after.board() == &board
        })
        .ok_or(FollowError::Misread)
}
