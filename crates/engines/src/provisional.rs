//! A deliberately weak engine to bring up the board and the screens before Maia-3: material
//! only, two plies, a little randomness.

use shakmaty::{Board, Chess, Color, Position, Role};

use crate::{Engine, Limits, Score, SearchResult};

const MATE: i32 = 100_000;
/// Random spread between moves of equal material, in centipawns.
const JITTER: u64 = 30;

/// The provisional engine.
#[derive(Clone, Debug)]
pub struct Provisional {
    rng: u64,
}

impl Provisional {
    /// Its name.
    pub const NAME: &str = "Provisional";

    /// An engine whose choices among equal moves follow `seed`.
    pub fn new(seed: u64) -> Provisional {
        Provisional { rng: seed | 1 }
    }

    /// xorshift64: enough randomness to vary the games.
    fn next_random(&mut self) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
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
            let score = -negamax(&child, 1) + (self.next_random() % JITTER) as i32;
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
    use shakmaty::fen::Fen;
    use shakmaty::{CastlingMode, Square};

    fn position(fen: &str) -> Chess {
        fen.parse::<Fen>()
            .expect("fen")
            .into_position(CastlingMode::Standard)
            .expect("legal")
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
                .go(&mated, &[], &Limits::default())
                .is_none()
        );
    }
}
