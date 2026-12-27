//! Games between a machine and a player whose moves are known in advance: the same game each time.

use std::time::Duration;

use femtochess_engines::{Engine, Limits};
use femtochess_retro::machines;
use femtochess_retro::rom::VerifiedSet;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Move, Position};

use super::keyed::{self, player_move, uci};

/// The engine playing the program of `set`, at `level` (at its own first level if it has none
/// such).
pub(crate) fn engine_at(set: &VerifiedSet, level: &str) -> Box<dyn Engine> {
    let mut machine = machines::engine(set).expect("a machine's set");
    machine.set_option("Level", level);
    machine
}

/// A machine asked for its move alone, or for none.
pub(crate) trait Find: Engine {
    fn find(&mut self, position: &Chess, history: &[Chess]) -> Option<Move> {
        let found = self.go(position, history, &Limits::default());
        found.map(|found| found.best)
    }

    /// [`Find::find`], the machine given up after two minutes of its time: for one that refuses a
    /// move, and waits.
    fn find_soon(&mut self, position: &Chess, history: &[Chess]) -> Option<Move> {
        let limits = Limits {
            movetime: Some(Duration::ZERO),
            ..Limits::default()
        };
        self.go(position, history, &limits).map(|found| found.best)
    }
}

impl<E: Engine + ?Sized> Find for E {}

/// The machine's move, which must be there and legal.
fn answer(machine: &mut dyn Engine, position: &Chess, history: &[Chess]) -> Move {
    let found = machine.go(position, history, &Limits::default());
    let m = found.expect("the machine's move").best;
    assert!(position.is_legal(m), "{}", uci(m));
    m
}

/// A game in which the machine plays `white`'s side: the positions, and the moves in UCI.
pub(crate) fn game(
    machine: &mut dyn Engine,
    white: bool,
    plies: usize,
) -> (Vec<Chess>, Vec<String>) {
    let mut find = |position: &Chess, history: &[Chess]| Some(answer(machine, position, history));
    keyed::game(&mut find, white, plies, player_move)
}

/// Check the first reply after the rook joins the king, then play on.
pub(crate) fn castle(machine: &mut dyn Engine, set: &str) {
    const LINE: [&str; 5] = ["g1f3", "g2g3", "f1g2", "e1g1", "d2d3"];
    let mut find = |position: &Chess, history: &[Chess]| machine.find(position, history);
    let (_, moves) = keyed::game(&mut find, false, 2 * LINE.len(), |position, ply| {
        UciMove::from_ascii(LINE[ply / 2].as_bytes())
            .expect("the castling line is UCI")
            .to_move(position)
            .unwrap_or_else(|_| player_move(position, 0))
    });
    assert!(moves.iter().any(|m| m == "e1g1"), "{set}: {moves:?}");
    assert_eq!(moves.len(), 2 * LINE.len(), "{set}: {moves:?}");
}

/// Takes back two moves of a game the machine played as Black, plays another move instead, and
/// asks the machine again.
pub(crate) fn takeback(machine: &mut dyn Engine) {
    keyed::takeback(&mut |position, history| Some(answer(machine, position, history)));
}

/// Plays `moves`, those of the machine on `white`'s side being its own.
pub(crate) fn replay(machine: &mut dyn Engine, white: bool, moves: &str) -> (Chess, Vec<Chess>) {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    for (ply, expected) in moves.split_whitespace().enumerate() {
        let m = if (ply % 2 == 0) == white {
            let m = answer(machine, &position, &history);
            assert_eq!(uci(m), expected, "ply {ply}");
            m
        } else {
            UciMove::from_ascii(expected.as_bytes())
                .expect("UCI")
                .to_move(&position)
                .expect("legal")
        };
        position.play_unchecked(m);
        history.push(position.clone());
    }
    (position, history)
}

/// The machine's move after `moves` ([`replay`]).
pub(crate) fn last_move(machine: &mut dyn Engine, white: bool, moves: &str) -> Move {
    let (position, history) = replay(machine, white, moves);
    answer(machine, &position, &history)
}

/// The player's move after `position`, then the machine's.
fn exchange(
    machine: &mut dyn Engine,
    mut position: Chess,
    mut history: Vec<Chess>,
    ply: usize,
) -> Move {
    position.play_unchecked(player_move(&position, ply));
    history.push(position.clone());
    answer(machine, &position, &history)
}

/// `moves` end with one of the machine's (a promotion, a castling…): the game goes on after it. Its
/// next move.
pub(crate) fn plays_on(machine: &mut dyn Engine, white: bool, moves: &str) -> Move {
    let (position, history) = replay(machine, white, moves);
    let ply = history.len() - 1;
    exchange(machine, position, history, ply)
}

/// The machine's move after `moves`, after which the game goes on unless it ended it.
pub(crate) fn ends_and_plays_on(machine: &mut dyn Engine, white: bool, moves: &str) -> Move {
    let (mut position, mut history) = replay(machine, white, moves);
    let last = answer(machine, &position, &history);
    position.play_unchecked(last);
    history.push(position.clone());
    if !position.is_game_over() {
        let ply = history.len();
        exchange(machine, position, history, ply);
    }
    last
}
