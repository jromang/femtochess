//! Boards which show the two ends of a move separately.

use shakmaty::{Bitboard, Chess, Move, Role, Square};

use super::steady::Steady;
use crate::follow::{Clocked, FollowError, Halt, candidate, target};

/// Further matching readings after the first indication.
const STEADY: u32 = 3;

pub(super) struct Indication {
    pub square: Square,
    pub lit: Bitboard,
    pub promotion: Option<Role>,
    pub at: f64,
}

/// Discard any old lamps. Keep the time of the first stable reading
/// and the other lamps and promotion evidence from the last.
pub(super) fn wait<M: Clocked>(
    machine: &mut M,
    wanted: Bitboard,
    longest: f64,
    read: impl Fn(&mut M) -> (Bitboard, Option<Role>),
    advance: impl Fn(&mut M) -> Result<(), Halt>,
    between: impl Fn(&mut M) -> Result<(), Halt>,
) -> Result<Indication, FollowError> {
    let start = machine.seconds();
    let mut steady = Steady::new(STEADY, start);
    read(machine);
    while machine.seconds() - start < longest {
        advance(machine)?;
        let (lit, promotion) = read(machine);
        let square = (lit & wanted).single_square();
        if let Some((square, at)) = steady.look(square, machine.seconds()) {
            return Ok(Indication {
                square,
                lit,
                promotion,
                at,
            });
        }
        between(machine)?;
    }
    Err(FollowError::Silent)
}

/// The answer is read against the same legal moves throughout, including
/// when the board supplies its choice of promotion after the pawn lands.
pub(super) struct Targets<'a> {
    position: &'a Chess,
    moves: &'a [Move],
    from: Square,
}

impl<'a> Targets<'a> {
    pub(super) fn new(position: &'a Chess, moves: &'a [Move], from: Square) -> Self {
        Self {
            position,
            moves,
            from,
        }
    }

    pub(super) fn squares(&self) -> Bitboard {
        self.moves
            .iter()
            .filter(|m| m.from() == Some(self.from))
            .fold(Bitboard::EMPTY, |b, &m| b.with(target(self.position, m)))
            .without(self.from)
    }

    pub(super) fn promotes(&self, to: Square) -> bool {
        self.moves
            .iter()
            .any(|m| m.from() == Some(self.from) && m.is_promotion() && m.to() == to)
    }

    pub(super) fn resolve(&self, to: Square, role: Option<Role>) -> Result<Move, FollowError> {
        candidate(self.position, self.moves, self.from, to, role).ok_or(FollowError::Misread)
    }
}
