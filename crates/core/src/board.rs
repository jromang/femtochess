//! The chessboard's fields as chess squares.

use femtochess_eboard_proto::{Field, PieceCode};
use shakmaty::{Board, File, Piece, Rank, Square};

/// How the physical board is turned relative to its own numbering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Orientation {
    /// White plays from the board's rank 1 (its normal orientation).
    #[default]
    WhiteBottom,
    /// The board is turned round: White plays from the board's rank 8.
    BlackBottom,
}

impl Orientation {
    /// The chess square under a field.
    pub fn square(self, field: Field) -> Square {
        let square = Square::from_coords(
            File::new(u32::from(field.file())),
            Rank::new(u32::from(field.rank())),
        );
        match self {
            Orientation::WhiteBottom => square,
            Orientation::BlackBottom => square.rotate_180(),
        }
    }

    /// The field under a chess square.
    pub fn field(self, square: Square) -> Field {
        let square = match self {
            Orientation::WhiteBottom => square,
            Orientation::BlackBottom => square.rotate_180(),
        };
        // Both coordinates are below 8, so the field always exists.
        Field::from_file_rank(square.file().to_u32() as u8, square.rank().to_u32() as u8)
            .unwrap_or_else(|| unreachable!("square coordinates are below 8"))
    }
}

/// The chess piece for a piece code; empty fields and unknown codes give `None`.
pub fn piece(code: PieceCode) -> Option<Piece> {
    code.fen_char().and_then(Piece::from_char)
}

/// The piece code for a chess piece, or an empty field.
pub fn code(piece: Option<Piece>) -> PieceCode {
    piece
        .and_then(|p| PieceCode::from_fen_char(p.char()))
        .unwrap_or_default()
}

/// The pieces of a board snapshot as a chess board. Unknown codes count as empty fields.
pub fn board_from_codes(codes: &[PieceCode; Field::COUNT], orientation: Orientation) -> Board {
    let mut board = Board::empty();
    for field in Field::all() {
        if let Some(p) = piece(codes[field.index()]) {
            board.set_piece_at(orientation.square(field), p);
        }
    }
    board
}

/// The piece codes a board would report for a chess board.
pub fn codes_from_board(board: &Board, orientation: Orientation) -> [PieceCode; Field::COUNT] {
    let mut codes = [PieceCode::Empty; Field::COUNT];
    for field in Field::all() {
        codes[field.index()] = code(board.piece_at(orientation.square(field)));
    }
    codes
}

/// If the snapshot shows the starting position, the orientation it was set up in.
pub fn start_orientation(codes: &[PieceCode; Field::COUNT]) -> Option<Orientation> {
    [Orientation::WhiteBottom, Orientation::BlackBottom]
        .into_iter()
        .find(|&o| board_from_codes(codes, o) == Board::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_map_to_squares_both_ways() {
        let a8 = Field::new(0).expect("a8");
        assert_eq!(Orientation::WhiteBottom.square(a8), Square::A8);
        assert_eq!(Orientation::BlackBottom.square(a8), Square::H1);
        for o in [Orientation::WhiteBottom, Orientation::BlackBottom] {
            for field in Field::all() {
                assert_eq!(o.field(o.square(field)), field);
            }
        }
    }

    #[test]
    fn start_position_is_found_in_both_orientations() {
        for o in [Orientation::WhiteBottom, Orientation::BlackBottom] {
            let codes = codes_from_board(&Board::new(), o);
            assert_eq!(start_orientation(&codes), Some(o));
        }
        assert_eq!(start_orientation(&[PieceCode::Empty; 64]), None);
    }
}
