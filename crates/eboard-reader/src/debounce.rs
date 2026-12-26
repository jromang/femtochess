//! When the reader reports a position the board showed: at once, once the pieces have settled,
//! or, for a move whose piece could have gone further, a moment later (PicoChess's move
//! debouncer), so that a piece slid across the board is not taken for a shorter move.
//!
//! The move debouncer is ported from PicoChess's `eboard/move_debouncer.py`
//! (GPL-3.0-or-later). PicoChess reasons on the position turned the right way round; the reader
//! does not know which way the board is, so a move counts in either orientation.

use std::time::Duration;

use femtochess_eboard_proto::{Debounce, Field, PieceCode};
use shakmaty::{
    Board, CastlingMode, Chess, Color, FromSetup, Move, Position, PositionError, Role, Setup,
};

use femtochess_core::board::{Orientation, board_from_codes};

type Codes = [PieceCode; Field::COUNT];

/// Holds back the positions as the board's protocol asks ([`Debounce`]).
#[derive(Clone, Debug)]
pub(crate) struct Debouncer {
    how: Debounce,
    /// The position held back, and when it is due.
    pending: Option<(Codes, Duration)>,
    /// The latest positions, two at most (`previous_fens`).
    previous: Vec<Codes>,
}

impl Debouncer {
    pub(crate) fn new(how: Debounce) -> Debouncer {
        Debouncer {
            how,
            pending: None,
            previous: Vec::new(),
        }
    }

    /// A position the board shows at `now`: returned if it is to be reported at once; else it
    /// waits for [`Debouncer::due`], unless a newer one replaces it first (`update`).
    pub(crate) fn update(&mut self, codes: Codes, now: Duration) -> Option<Codes> {
        match self.how {
            Debounce::None => Some(codes),
            Debounce::Settle(wait) => {
                self.pending = Some((codes, now + wait));
                None
            }
            Debounce::Moves(wait) => {
                self.pending = None;
                let start = self.previous.len().saturating_sub(2);
                self.previous.drain(..start);
                let extendable = self.previous.iter().any(|p| is_move_extendable(p, &codes));
                let out = if extendable {
                    self.previous.clear();
                    self.pending = Some((codes, now + wait));
                    None
                } else {
                    Some(codes)
                };
                self.previous.push(codes);
                out
            }
        }
    }

    /// The position held back, once its time has come.
    pub(crate) fn due(&mut self, now: Duration) -> Option<Codes> {
        match self.pending {
            Some((codes, at)) if now >= at => {
                self.pending = None;
                Some(codes)
            }
            _ => None,
        }
    }
}

/// Whether `codes` is a move from `previous` whose piece could have gone elsewhere: Black's
/// moves tried first, then White's; either way round (`_is_move_extendable`).
fn is_move_extendable(previous: &Codes, codes: &Codes) -> bool {
    for orientation in [Orientation::WhiteBottom, Orientation::BlackBottom] {
        let before = board_from_codes(previous, orientation);
        let after = board_from_codes(codes, orientation);
        for turn in [Color::Black, Color::White] {
            if let Some(extendable) = extendable_move(&before, turn, &after) {
                return extendable;
            }
        }
    }
    false
}

/// If `turn` has a move from `before` to `after`, whether it is extendable (`_is_extendable`):
/// not a knight's, and its piece has another destination. No castling nor en passant: the board
/// tells neither.
fn extendable_move(before: &Board, turn: Color, after: &Board) -> Option<bool> {
    let setup = Setup {
        board: before.clone(),
        turn,
        ..Setup::empty()
    };
    let position = Chess::from_setup(setup, CastlingMode::Standard)
        .or_else(PositionError::ignore_too_much_material)
        .or_else(PositionError::ignore_impossible_check)
        .ok()?;
    let moves = position.legal_moves();
    let found: &Move = moves.iter().find(|&&m| {
        let mut next = position.clone();
        next.play_unchecked(m);
        next.board() == after
    })?;
    if found.role() == Role::Knight {
        return Some(false);
    }
    Some(
        moves
            .iter()
            .any(|m| m.from() == found.from() && m.to() != found.to()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_core::board::codes_from_board;

    fn codes(placement: &str) -> Codes {
        let board: Board = placement.parse().expect("a placement");
        codes_from_board(&board, Orientation::WhiteBottom)
    }

    const MS: fn(u64) -> Duration = Duration::from_millis;
    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR";
    const E2_UP: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPP1PPP/RNBQKBNR";
    const E3: &str = "rnbqkbnr/pppppppp/8/8/8/4P3/PPPP1PPP/RNBQKBNR";
    const E4: &str = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR";

    // PicoChess's `tests/test_move_debouncer.py`.

    /// e2-e3 could have gone to e4: held back; e2 lifted was not a move: at once.
    #[test]
    fn an_extendable_move_waits() {
        let mut d = Debouncer::new(Debounce::Moves(MS(1000)));
        assert_eq!(d.update(codes(START), MS(0)), Some(codes(START)));
        assert_eq!(d.update(codes(E2_UP), MS(10)), Some(codes(E2_UP)));
        assert_eq!(d.update(codes(E3), MS(20)), None);
        assert_eq!(d.due(MS(1019)), None);
        assert_eq!(d.due(MS(1020)), Some(codes(E3)));
        assert_eq!(d.due(MS(2000)), None);
    }

    /// e3 held back, then e4, which cannot go further: e3 is dropped, e4 reported at once.
    #[test]
    fn a_move_that_cannot_go_further_replaces_the_held_one() {
        let mut d = Debouncer::new(Debounce::Moves(MS(1000)));
        d.update(codes(START), MS(0));
        d.update(codes(E2_UP), MS(10));
        assert_eq!(d.update(codes(E3), MS(20)), None);
        assert_eq!(d.update(codes(E4), MS(30)), Some(codes(E4)));
        assert_eq!(d.due(MS(5000)), None);
    }

    /// h1 to h2 and on to h3: both held back.
    #[test]
    fn a_rook_move_is_extendable() {
        let mut d = Debouncer::new(Debounce::Moves(MS(1000)));
        let positions = [
            "rn1qk2r/pp2ppbp/2p2np1/3p1b1P/3P4/4PN2/PPP1BPP1/RNBQK2R",
            "rn1qk2r/pp2ppbp/2p2np1/3p1b1P/3P4/4PN2/PPP1BPP1/RNBQK3",
            "rn1qk2r/pp2ppbp/2p2np1/3p1b1P/3P4/4PN2/PPP1BPPR/RNBQK3",
            "rn1qk2r/pp2ppbp/2p2np1/3p1b1P/3P4/4PN1R/PPP1BPP1/RNBQK3",
        ];
        let held = positions
            .iter()
            .enumerate()
            .filter(|&(i, p)| d.update(codes(p), MS(i as u64)).is_none())
            .count();
        assert_eq!(held, 2);
    }

    #[test]
    fn a_knight_move_is_not_held() {
        let mut d = Debouncer::new(Debounce::Moves(MS(1000)));
        d.update(codes(START), MS(0));
        d.update(codes("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKB1R"), MS(1));
        let f3 = codes("rnbqkbnr/pppppppp/8/8/8/5N2/PPPPPPPP/RNBQKB1R");
        assert_eq!(d.update(f3, MS(2)), Some(f3));
    }

    /// A board turned round: Black's pawn from its seventh rank, at the board's bottom.
    #[test]
    fn a_move_counts_either_way_round() {
        let turned =
            |p: &str| codes_from_board(&p.parse().expect("a placement"), Orientation::BlackBottom);
        let mut d = Debouncer::new(Debounce::Moves(MS(1000)));
        d.update(turned(START), MS(0));
        assert_eq!(d.update(turned(E3), MS(1)), None);
    }

    /// The e-board's way: each position waits until the pieces settle.
    #[test]
    fn settling_waits_for_the_last_change() {
        let mut d = Debouncer::new(Debounce::Settle(MS(200)));
        assert_eq!(d.update(codes(START), MS(0)), None);
        assert_eq!(d.update(codes(E2_UP), MS(100)), None);
        assert_eq!(d.due(MS(250)), None);
        assert_eq!(d.due(MS(300)), Some(codes(E2_UP)));
        let mut none = Debouncer::new(Debounce::None);
        assert_eq!(none.update(codes(E3), MS(0)), Some(codes(E3)));
    }
}
