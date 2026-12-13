//! Settings chosen on the board, as in PicoChess: the starting position with one extra piece,
//! whose square picks the setting (PicoChess's `dgt/display.py`). The position is read in the
//! session's orientation, so a player of the black pieces uses the same squares, seen from White.
//!
//! Only the opening book for now: an extra black queen on a3 … h3 picks the first eight books of
//! the list (`books.ini`), on a4 … h4 the next eight.

use shakmaty::{Board, Color, Piece, Rank, Role, Square};

/// A setting the board asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardCommand {
    /// The book at this position of the list, 0 to 15.
    Book(usize),
}

/// The setting `board` asks for, if it is the starting position with one extra piece on a
/// square that means something.
pub fn recognize(board: &Board) -> Option<BoardCommand> {
    let start = Board::new();
    let mut extra = None;
    for square in Square::ALL {
        let (now, before) = (board.piece_at(square), start.piece_at(square));
        if now == before {
            continue;
        }
        if before.is_some() || extra.is_some() {
            return None;
        }
        extra = now.map(|piece| (square, piece));
    }
    let (square, piece) = extra?;
    let black_queen = Piece {
        color: Color::Black,
        role: Role::Queen,
    };
    match (piece == black_queen, square.rank()) {
        (true, Rank::Third) => Some(BoardCommand::Book(usize::from(square.file()))),
        (true, Rank::Fourth) => Some(BoardCommand::Book(8 + usize::from(square.file()))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::Square;

    fn with(square: Square, piece: Piece) -> Board {
        let mut board = Board::new();
        board.set_piece_at(square, piece);
        board
    }

    const BLACK_QUEEN: Piece = Piece {
        color: Color::Black,
        role: Role::Queen,
    };

    #[test]
    fn an_extra_black_queen_on_the_third_or_fourth_rank_picks_a_book() {
        assert_eq!(
            recognize(&with(Square::A3, BLACK_QUEEN)),
            Some(BoardCommand::Book(0))
        );
        assert_eq!(
            recognize(&with(Square::H3, BLACK_QUEEN)),
            Some(BoardCommand::Book(7))
        );
        assert_eq!(
            recognize(&with(Square::A4, BLACK_QUEEN)),
            Some(BoardCommand::Book(8))
        );
        assert_eq!(
            recognize(&with(Square::H4, BLACK_QUEEN)),
            Some(BoardCommand::Book(15))
        );
    }

    #[test]
    fn anything_else_is_no_command() {
        assert_eq!(recognize(&Board::new()), None);
        // Another piece, or another rank (the engine's level and engine in PicoChess).
        let white_queen = Piece {
            color: Color::White,
            role: Role::Queen,
        };
        assert_eq!(recognize(&with(Square::C3, white_queen)), None);
        assert_eq!(recognize(&with(Square::C5, BLACK_QUEEN)), None);
        // A move played, then the queen.
        let mut board = with(Square::C3, BLACK_QUEEN);
        let pawn = board.remove_piece_at(Square::E2).expect("a pawn on e2");
        board.set_piece_at(Square::E4, pawn);
        assert_eq!(recognize(&board), None);
        // Two extra queens.
        let mut board = with(Square::C3, BLACK_QUEEN);
        board.set_piece_at(Square::D4, BLACK_QUEEN);
        assert_eq!(recognize(&board), None);
        // The queen replaces a piece of the starting position.
        assert_eq!(recognize(&with(Square::C2, BLACK_QUEEN)), None);
    }
}
