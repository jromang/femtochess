//! Opening names: ECO code and name, from the Lichess chess-openings list (CC0), found by
//! position so that a transposition gets its name too.
//!
//! The list is a text file of tab-separated lines `eco, name, pgn` (`books/openings.tsv` on
//! the card, the five files of <https://github.com/lichess-org/chess-openings> one after the
//! other).

use std::collections::HashMap;

use shakmaty::san::San;
use shakmaty::zobrist::Zobrist64;
use shakmaty::{Chess, EnPassantMode, Position};

/// Where the list lives on the card.
pub const PATH: &str = "books/openings.tsv";

/// A named opening.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opening {
    /// "C70".
    pub eco: String,
    /// "Ruy Lopez: Morphy Defense".
    pub name: String,
}

/// The named openings, by position.
#[derive(Clone, Debug, Default)]
pub struct Openings {
    list: Vec<Opening>,
    by_position: HashMap<u64, usize>,
}

fn key(position: &Chess) -> u64 {
    position.zobrist_hash::<Zobrist64>(EnPassantMode::Legal).0
}

impl Openings {
    /// Reads the list; header lines are skipped, lines that cannot be played are reported.
    pub fn from_tsv(text: &str) -> (Openings, Vec<String>) {
        let mut openings = Openings::default();
        let mut problems = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let mut fields = line.split('\t');
            let (Some(eco), Some(name), Some(pgn)) = (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            if eco == "eco" || eco.is_empty() {
                continue;
            }
            match play(pgn) {
                Some(position) => {
                    let index = openings.list.len();
                    openings.list.push(Opening {
                        eco: eco.to_string(),
                        name: name.to_string(),
                    });
                    // The first name given to a position is kept.
                    openings.by_position.entry(key(&position)).or_insert(index);
                }
                None => problems.push(format!("{PATH}:{}: cannot play {pgn:?}", number + 1)),
            }
        }
        (openings, problems)
    }

    /// Number of named openings.
    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Heap bytes the list takes on a target whose pointers are `pointer` bytes wide (8 on the
    /// PC, 4 on the board): names, entries and the position index.
    pub fn heap_bytes(&self, pointer: usize) -> usize {
        let text: usize = self
            .list
            .iter()
            .map(|o| o.eco.capacity() + o.name.capacity())
            .sum();
        // Two strings of three words each per entry.
        let entries = self.list.capacity() * 6 * pointer;
        // The index: buckets of (key, entry number) plus a control byte each.
        let buckets = (self.by_position.capacity() * 8 / 7).next_power_of_two();
        text + entries + buckets * (8 + pointer + 1)
    }

    /// The opening of this position, if it has a name.
    pub fn of_position(&self, position: &Chess) -> Option<&Opening> {
        self.by_position.get(&key(position)).map(|&i| &self.list[i])
    }

    /// The opening of a game: its last position that has a name (oldest first in `positions`).
    pub fn of_game(&self, positions: &[Chess]) -> Option<&Opening> {
        positions.iter().rev().find_map(|p| self.of_position(p))
    }
}

/// The position after a PGN move list ("1. e4 e5 2. Nf3"), if every move is legal.
fn play(pgn: &str) -> Option<Chess> {
    let mut position = Chess::default();
    for token in pgn.split_whitespace() {
        let san = token.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
        if san.is_empty() {
            continue;
        }
        let m = san.parse::<San>().ok()?.to_move(&position).ok()?;
        position.play_unchecked(m);
    }
    Some(position)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;
    use shakmaty::uci::UciMove;

    const LIST: &str = "eco\tname\tpgn\n\
        C20\tKing's Pawn Game\t1. e4 e5\n\
        C44\tKing's Knight Opening: Normal Variation\t1. e4 e5 2. Nf3 Nc6\n\
        C70\tRuy Lopez: Morphy Defense\t1. e4 e5 2. Nf3 Nc6 3. Bb5 a6\n\
        A00\tBroken line\t1. e4 e4\n";

    fn game(moves: &[&str]) -> Game {
        let mut game = Game::new();
        for uci in moves {
            let m = uci
                .parse::<UciMove>()
                .expect("uci")
                .to_move(game.current())
                .expect("legal");
            game.play(m);
        }
        game
    }

    #[test]
    fn names_positions_and_games() {
        let (openings, problems) = Openings::from_tsv(LIST);
        assert_eq!(openings.len(), 3);
        assert_eq!(problems.len(), 1, "the illegal line is reported");

        let ruy = game(&["e2e4", "e7e5", "g1f3", "b8c6", "f1b5", "a7a6"]);
        assert_eq!(
            openings.of_position(ruy.current()).map(|o| o.eco.as_str()),
            Some("C70")
        );

        // After the named moves the game keeps the last name it had.
        let later = game(&[
            "e2e4", "e7e5", "g1f3", "b8c6", "f1b5", "a7a6", "b5a4", "g8f6",
        ]);
        assert_eq!(
            openings.of_game(later.positions()).map(|o| o.name.as_str()),
            Some("Ruy Lopez: Morphy Defense")
        );

        // A transposition reaches the same position, so the same name.
        let transposed = game(&["g1f3", "b8c6", "e2e4", "e7e5"]);
        assert_eq!(
            openings
                .of_game(transposed.positions())
                .map(|o| o.eco.as_str()),
            Some("C44")
        );
        assert!(openings.of_game(game(&["d2d4"]).positions()).is_none());
    }
}
