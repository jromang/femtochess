//! The moves and positions of a game.

use crate::books::BookShare;
use shakmaty::san::SanPlus;
use shakmaty::{Chess, Color, Move, Position};

/// A played book move, indexed like the moves and PGN annotations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BookMark {
    pub index: usize,
    pub share: BookShare,
}

/// How a game ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameEnd {
    Checkmate {
        winner: Color,
    },
    Stalemate,
    InsufficientMaterial,
    Timeout {
        loser: Color,
    },
    /// A side resigned: online, a historical program giving up, or the result declared on the
    /// board with the kings.
    Resignation {
        loser: Color,
    },
    /// Drawn by agreement or by a claim (repetition, fifty moves): online, or declared on the
    /// board with the kings.
    Draw,
    /// An online game: cancelled before it really started; no result.
    Aborted,
    /// An online game: a side left, and the other claimed the win.
    Abandoned {
        loser: Color,
    },
}

impl GameEnd {
    /// The winner, or `None` for a draw (or an aborted game).
    pub fn winner(self) -> Option<Color> {
        match self {
            GameEnd::Checkmate { winner } => Some(winner),
            GameEnd::Timeout { loser }
            | GameEnd::Resignation { loser }
            | GameEnd::Abandoned { loser } => Some(!loser),
            GameEnd::Stalemate
            | GameEnd::InsufficientMaterial
            | GameEnd::Draw
            | GameEnd::Aborted => None,
        }
    }
}

/// A game: its positions (the first one is the starting position) and the moves between them.
#[derive(Clone, Debug)]
pub struct Game {
    positions: Vec<Chess>,
    moves: Vec<Move>,
    book: Vec<BookMark>,
}

impl Default for Game {
    fn default() -> Game {
        Game::from_position(Chess::default())
    }
}

impl Game {
    /// A game from the standard starting position.
    pub fn new() -> Game {
        Game::default()
    }

    /// A game from any position.
    pub fn from_position(start: Chess) -> Game {
        Game {
            positions: vec![start],
            moves: Vec::new(),
            book: Vec::new(),
        }
    }

    /// The current position.
    pub fn current(&self) -> &Chess {
        self.positions
            .last()
            .unwrap_or_else(|| unreachable!("a game always has a position"))
    }

    /// Every position, oldest first.
    pub fn positions(&self) -> &[Chess] {
        &self.positions
    }

    /// Every move, in order.
    pub fn moves(&self) -> &[Move] {
        &self.moves
    }

    pub fn book_moves(&self) -> &[BookMark] {
        &self.book
    }

    pub(crate) fn play_reply(&mut self, m: Move, book: Option<BookShare>) {
        let index = self.ply_count();
        if self.play(m)
            && let Some(share) = book
        {
            self.book.push(BookMark { index, share });
        }
    }

    /// Number of plies played.
    pub fn ply_count(&self) -> usize {
        self.moves.len()
    }

    /// Plays a move; returns `false` (and changes nothing) if it is illegal.
    pub fn play(&mut self, m: Move) -> bool {
        let current = self.current();
        if !current.is_legal(m) {
            return false;
        }
        let mut next = current.clone();
        next.play_unchecked(m);
        self.positions.push(next);
        self.moves.push(m);
        true
    }

    /// Takes back up to `plies` moves; returns how many were taken back.
    pub fn undo(&mut self, plies: usize) -> usize {
        let plies = plies.min(self.moves.len());
        self.moves.truncate(self.moves.len() - plies);
        self.book.retain(|mark| mark.index < self.moves.len());
        self.positions.truncate(self.positions.len() - plies);
        plies
    }

    /// The last move in SAN with its check or mate suffix.
    pub fn last_san(&self) -> Option<SanPlus> {
        let m = *self.moves.last()?;
        let before = &self.positions[self.positions.len() - 2];
        Some(SanPlus::from_move(before.clone(), m))
    }

    /// How the game ended, judging from the board alone (clocks are the session's business).
    pub fn end(&self) -> Option<GameEnd> {
        let position = self.current();
        if position.is_checkmate() {
            Some(GameEnd::Checkmate {
                winner: !position.turn(),
            })
        } else if position.is_stalemate() {
            Some(GameEnd::Stalemate)
        } else if position.is_insufficient_material() {
            Some(GameEnd::InsufficientMaterial)
        } else {
            None
        }
    }

    /// The move number of the last move (1 for White's and Black's first moves).
    pub fn last_move_number(&self) -> Option<u32> {
        let before = self
            .positions
            .len()
            .checked_sub(2)
            .map(|i| &self.positions[i])?;
        Some(before.fullmoves().get())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::uci::UciMove;

    fn play(game: &mut Game, uci: &str) {
        let m = uci
            .parse::<UciMove>()
            .expect("uci")
            .to_move(game.current())
            .expect("legal");
        assert!(game.play(m));
    }

    #[test]
    fn plays_undoes_and_names_moves() {
        let mut game = Game::new();
        for m in ["f2f3", "e7e5", "g2g4", "d8h4"] {
            play(&mut game, m);
        }
        assert_eq!(
            game.last_san().map(|s| s.to_string()).as_deref(),
            Some("Qh4#")
        );
        assert_eq!(game.last_move_number(), Some(2));
        assert_eq!(
            game.end(),
            Some(GameEnd::Checkmate {
                winner: Color::Black
            })
        );
        assert_eq!(game.undo(3), 3);
        assert_eq!(game.ply_count(), 1);
        assert_eq!(game.end(), None);
        assert_eq!(game.undo(5), 1);
        assert!(game.last_san().is_none());
    }
}
