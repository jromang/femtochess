//! What a snapshot of the pieces means for the game.
//!
//! Detection always compares whole positions, never sequences of lifts and placements: castling
//! in any order, en passant and promotion (the board sees the new piece) need no special case.

use shakmaty::{Board, Chess, Move, Piece, Position, Square};

/// One change that brings the board back to the expected position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Correction {
    /// Put this piece on this square (replacing whatever is there).
    Put { square: Square, piece: Piece },
    /// Take the piece off this square.
    Clear { square: Square },
}

/// The changes from `actual` to `expected`: pieces to put first, then squares to clear.
pub fn corrections(expected: &Board, actual: &Board) -> Vec<Correction> {
    let mut puts = Vec::new();
    let mut clears = Vec::new();
    for square in Square::ALL {
        match (expected.piece_at(square), actual.piece_at(square)) {
            (Some(want), have) if have != Some(want) => puts.push(Correction::Put {
                square,
                piece: want,
            }),
            (None, Some(_)) => clears.push(Correction::Clear { square }),
            _ => {}
        }
    }
    puts.extend(clears);
    puts
}

/// What the board shows, relative to the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Detection {
    /// The current position.
    Unchanged,
    /// The current position after this legal move.
    Move(Move),
    /// The position this many plies ago: the player took moves back.
    Takeback(usize),
    /// The current position with pieces lifted and nothing misplaced: a move in progress.
    InProgress,
    /// Anything else, with the changes that restore the current position.
    Mismatch(Vec<Correction>),
}

/// Compares the board with the game's positions (oldest first, the current one last).
pub fn detect(positions: &[Chess], actual: &Board) -> Detection {
    let Some(current) = positions.last() else {
        return Detection::Mismatch(Vec::new());
    };
    if current.board() == actual {
        return Detection::Unchanged;
    }
    if let Some(m) = move_to(current, actual) {
        return Detection::Move(m);
    }
    if let Some(back) = positions
        .iter()
        .rev()
        .skip(1)
        .position(|p| p.board() == actual)
    {
        return Detection::Takeback(back + 1);
    }
    if is_lifted_from(current.board(), actual) {
        return Detection::InProgress;
    }
    Detection::Mismatch(corrections(current.board(), actual))
}

/// The legal move from `position` that leads to `actual`, if there is one.
pub fn move_to(position: &Chess, actual: &Board) -> Option<Move> {
    position.legal_moves().into_iter().find(|&m| {
        let mut after = position.clone();
        after.play_unchecked(m);
        after.board() == actual
    })
}

/// Whether every piece on `actual` stands where it stands on `expected`.
fn is_lifted_from(expected: &Board, actual: &Board) -> bool {
    actual
        .iter()
        .all(|(square, piece)| expected.piece_at(square) == Some(piece))
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::fen::Fen;
    use shakmaty::{CastlingMode, Role, Square};

    fn position(fen: &str) -> Chess {
        fen.parse::<Fen>()
            .expect("valid FEN")
            .into_position(CastlingMode::Standard)
            .expect("legal position")
    }

    fn after(pos: &Chess, uci: &str) -> Chess {
        let m = uci
            .parse::<shakmaty::uci::UciMove>()
            .expect("valid UCI")
            .to_move(pos)
            .expect("legal move");
        pos.clone().play(m).expect("legal move")
    }

    #[test]
    fn simple_move_capture_and_unchanged() {
        let start = Chess::default();
        let e4 = after(&start, "e2e4");
        assert_eq!(
            detect(std::slice::from_ref(&start), start.board()),
            Detection::Unchanged
        );
        assert!(
            matches!(detect(std::slice::from_ref(&start), e4.board()), Detection::Move(m) if m.to() == Square::E4)
        );

        let pos = position("rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2");
        let exd5 = after(&pos, "e4d5");
        assert!(matches!(detect(&[pos], exd5.board()), Detection::Move(m) if m.is_capture()));
    }

    #[test]
    fn castling_en_passant_and_promotion_are_whole_position_moves() {
        let pos = position("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
        let castled = after(&pos, "e1g1");
        assert!(matches!(
            detect(&[pos], castled.board()),
            Detection::Move(Move::Castle { .. })
        ));

        let pos = position("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2");
        let ep = after(&pos, "e5d6");
        assert!(matches!(
            detect(&[pos], ep.board()),
            Detection::Move(Move::EnPassant { .. })
        ));

        let pos = position("4k3/1P6/8/8/8/8/8/4K3 w - - 0 1");
        let knight = after(&pos, "b7b8n");
        assert!(
            matches!(detect(&[pos], knight.board()), Detection::Move(m) if m.promotion() == Some(Role::Knight))
        );
    }

    #[test]
    fn lifted_pieces_are_a_move_in_progress() {
        let start = Chess::default();
        let mut lifted = start.board().clone();
        assert!(lifted.remove_piece_at(Square::G1).is_some());
        assert_eq!(detect(&[start], &lifted), Detection::InProgress);
    }

    #[test]
    fn an_earlier_position_is_a_takeback() {
        let p0 = Chess::default();
        let p1 = after(&p0, "e2e4");
        let p2 = after(&p1, "e7e5");
        let history = [p0.clone(), p1.clone(), p2];
        assert_eq!(detect(&history, p1.board()), Detection::Takeback(1));
        assert_eq!(detect(&history, p0.board()), Detection::Takeback(2));
    }

    #[test]
    fn a_misplaced_piece_gives_corrections() {
        let start = Chess::default();
        let mut wrong = start.board().clone();
        let knight = wrong.remove_piece_at(Square::G8).expect("knight on g8");
        wrong.set_piece_at(Square::D5, knight);
        let Detection::Mismatch(fixes) = detect(&[start], &wrong) else {
            panic!("expected a mismatch");
        };
        assert_eq!(
            fixes,
            vec![
                Correction::Put {
                    square: Square::G8,
                    piece: knight
                },
                Correction::Clear { square: Square::D5 }
            ]
        );
    }
}
