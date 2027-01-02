//! A deliberately weak engine to bring up the board and the screens before Maia-3: material
//! only, two plies, a little randomness.

use femtochess_random::Xorshift64;
use shakmaty::{Board, Chess, Color, Position, Role};

use crate::{Engine, Limits, Score, SearchResult};

const MATE: i32 = 100_000;
/// Random spread between moves of equal material, in centipawns.
const JITTER: u64 = 30;

/// The provisional engine.
#[derive(Clone, Debug)]
pub struct Provisional {
    chance: Xorshift64,
}

impl Provisional {
    /// Its name.
    pub const NAME: &str = "Provisional";

    /// An engine whose choices among equal moves follow `seed`.
    pub fn new(seed: u64) -> Provisional {
        Provisional {
            chance: Xorshift64::new(seed),
        }
    }
}

impl Engine for Provisional {
    fn name(&self) -> &str {
        Provisional::NAME
    }

    fn go(
        &mut self,
        position: &Chess,
        _history: &[Chess],
        limits: &Limits,
    ) -> Option<SearchResult> {
        let mut best: Option<(i32, shakmaty::Move)> = None;
        for m in position.legal_moves() {
            if limits.stop.is_stopped() && best.is_some() {
                break;
            }
            let mut child = position.clone();
            child.play_unchecked(m);
            let score = -negamax(&child, 1) + (self.chance.draw() % JITTER) as i32;
            if best.is_none_or(|(b, _)| score > b) {
                best = Some((score, m));
            }
        }
        best.map(|(score, m)| SearchResult {
            best: m,
            ponder: None,
            score: Some(Score::Centipawns(score)),
        })
    }
}

fn negamax(position: &Chess, depth: u32) -> i32 {
    if position.is_checkmate() {
        return -MATE;
    }
    if position.is_stalemate() || position.is_insufficient_material() {
        return 0;
    }
    if depth == 0 {
        return material(position.board(), position.turn());
    }
    position
        .legal_moves()
        .into_iter()
        .map(|m| {
            let mut child = position.clone();
            child.play_unchecked(m);
            -negamax(&child, depth - 1)
        })
        .max()
        .unwrap_or(0)
}

/// Material balance in centipawns, for `side`.
fn material(board: &Board, side: Color) -> i32 {
    board
        .iter()
        .map(|(_, piece)| {
            let value = match piece.role {
                Role::Pawn => 100,
                Role::Knight | Role::Bishop => 300,
                Role::Rook => 500,
                Role::Queen => 900,
                Role::King => 0,
            };
            if piece.color == side { value } else { -value }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_test_support::position;
    use shakmaty::Square;

    #[test]
    fn default_analysis_reports_the_move_and_score_once() {
        let mut engine = Provisional::new(7);
        let mut reports = Vec::new();
        let answer = engine
            .analyze(&Chess::default(), &[], &Limits::default(), 3, &mut |line| {
                reports.push(line);
            })
            .expect("the initial position has a legal move");
        let [report] = reports.as_slice() else {
            panic!("a single search result should produce one report");
        };
        assert_eq!(report.depth, 0);
        assert_eq!(
            report.lines,
            [crate::Line {
                score: answer.score,
                moves: vec![answer.best],
            }]
        );
    }

    #[test]
    fn takes_a_free_queen_and_mates_in_one() {
        let mut engine = Provisional::new(7);
        let free_queen = position("4k3/8/8/3q4/4P3/8/8/4K3 w - - 0 1");
        let r = engine
            .go(&free_queen, &[], &Limits::default())
            .expect("a move");
        assert_eq!(r.best.to(), Square::D5);

        let mate = position("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1");
        let r = engine.go(&mate, &[], &Limits::default()).expect("a move");
        assert_eq!(r.best.to(), Square::A8);
    }

    #[test]
    fn no_move_when_mated() {
        let mated = position("R5k1/5ppp/8/8/8/8/8/6K1 b - - 0 1");
        assert!(
            Provisional::new(1)
                .analyze(&mated, &[], &Limits::default(), 1, &mut |_| {
                    panic!("there is no line to report in checkmate");
                })
                .is_none()
        );
        assert!(
            Provisional::new(1)
                .go(&mated, &[], &Limits::default())
                .is_none()
        );
    }
}
