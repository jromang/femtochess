//! The player's training: which puzzle to ask for next, the one on the board, and what it does to
//! their rating.

use femtochess_core::puzzle::{News, Progress, Solver};
use femtochess_core::rating::Rating;
use femtochess_core::standing::{PlayerRating, RatingSource};
use femtochess_random::Xorshift64;
use shakmaty::Board;

use crate::{Puzzle, Request, Wanted, themes};

/// The pieces of a puzzle that is quick to set up.
const FEW: u32 = 10;
/// The rating a player without one starts from.
const FIRST_GUESS: u32 = 1500;

/// The rating a player who has done no puzzle starts from: theirs, when it is known.
pub fn first_guess(player: &PlayerRating) -> u32 {
    match player.source {
        RatingSource::Maia => FIRST_GUESS,
        _ => player.elo,
    }
}

impl Request {
    /// The next puzzle as `progress` chooses it, near the pieces of `board`. The one `left`
    /// without an answer is not proposed again at once.
    pub fn next(
        progress: &Progress,
        left: Option<&Attempt>,
        board: Board,
        random: Xorshift64,
    ) -> Request {
        let left = left.map(|attempt| attempt.puzzle.id.clone());
        Request {
            wanted: Wanted {
                rating: progress.wanted(),
                themes: progress.theme.as_deref().map_or(0, |t| themes([t])),
                pieces: progress.few.then_some(FEW),
            },
            board,
            seen: progress.recent().iter().cloned().chain(left).collect(),
            random,
        }
    }
}

/// The puzzle on the board.
#[derive(Clone, Debug)]
pub struct Attempt {
    pub puzzle: Puzzle,
    pub solver: Solver,
    /// The player's rating before it.
    pub before: Rating,
}

impl Attempt {
    /// None when the puzzle has no move to find.
    pub fn new(puzzle: Puzzle, progress: &Progress) -> Option<Attempt> {
        let solver = Solver::new(puzzle.start.clone(), puzzle.moves.clone())?;
        Some(Attempt {
            puzzle,
            solver,
            before: progress.rating,
        })
    }

    /// Counts the puzzle once it is solved or missed. Whether the progress changed.
    pub fn score(&self, news: &[News], progress: &mut Progress) -> bool {
        let scored = news.iter().find_map(|news| match news {
            News::Scored(solved) => Some(*solved),
            _ => None,
        });
        if let Some(solved) = scored {
            progress.score(&self.puzzle.id, self.puzzle.rating, solved);
        }
        scored.is_some()
    }
}
