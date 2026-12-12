/// A square in the board's own numbering: 0 = a8, 7 = h8, 56 = a1, 63 = h1, for a board in its
/// normal orientation (the side with the cable or the logo at White's side, depending on the model).
///
/// Whether White actually sits on ranks 1–2 is decided by the host, from the pieces it sees.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Field(u8);

impl Field {
    /// Number of fields on the board.
    pub const COUNT: usize = 64;

    /// The field with this index, if it is below 64.
    pub const fn new(index: u8) -> Option<Field> {
        if index < 64 { Some(Field(index)) } else { None }
    }

    /// The field at `file` (0 = a) and `rank` (0 = 1), if both are below 8.
    pub const fn from_file_rank(file: u8, rank: u8) -> Option<Field> {
        if file < 8 && rank < 8 {
            Some(Field((7 - rank) * 8 + file))
        } else {
            None
        }
    }

    /// Index in the board's numbering, 0 to 63.
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// The raw byte sent on the wire.
    pub const fn byte(self) -> u8 {
        self.0
    }

    /// File, 0 (a) to 7 (h), in the board's normal orientation.
    pub const fn file(self) -> u8 {
        self.0 % 8
    }

    /// Rank, 0 (rank 1) to 7 (rank 8), in the board's normal orientation.
    pub const fn rank(self) -> u8 {
        7 - self.0 / 8
    }

    /// All 64 fields, in the board's numbering.
    pub fn all() -> impl Iterator<Item = Field> {
        (0..64).map(Field)
    }
}

/// A piece code as the board reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum PieceCode {
    #[default]
    Empty,
    WhitePawn,
    WhiteRook,
    WhiteKnight,
    WhiteBishop,
    WhiteKing,
    WhiteQueen,
    BlackPawn,
    BlackRook,
    BlackKnight,
    BlackBishop,
    BlackKing,
    BlackQueen,
    /// A code outside 0–12 (special pieces of some models, or line noise).
    Other(u8),
}

impl PieceCode {
    /// Decodes a byte from the wire.
    pub const fn from_byte(byte: u8) -> PieceCode {
        match byte {
            0 => PieceCode::Empty,
            1 => PieceCode::WhitePawn,
            2 => PieceCode::WhiteRook,
            3 => PieceCode::WhiteKnight,
            4 => PieceCode::WhiteBishop,
            5 => PieceCode::WhiteKing,
            6 => PieceCode::WhiteQueen,
            7 => PieceCode::BlackPawn,
            8 => PieceCode::BlackRook,
            9 => PieceCode::BlackKnight,
            10 => PieceCode::BlackBishop,
            11 => PieceCode::BlackKing,
            12 => PieceCode::BlackQueen,
            other => PieceCode::Other(other),
        }
    }

    /// Encodes the code for the wire.
    pub const fn byte(self) -> u8 {
        match self {
            PieceCode::Empty => 0,
            PieceCode::WhitePawn => 1,
            PieceCode::WhiteRook => 2,
            PieceCode::WhiteKnight => 3,
            PieceCode::WhiteBishop => 4,
            PieceCode::WhiteKing => 5,
            PieceCode::WhiteQueen => 6,
            PieceCode::BlackPawn => 7,
            PieceCode::BlackRook => 8,
            PieceCode::BlackKnight => 9,
            PieceCode::BlackBishop => 10,
            PieceCode::BlackKing => 11,
            PieceCode::BlackQueen => 12,
            PieceCode::Other(byte) => byte,
        }
    }

    /// The FEN letter of the piece (uppercase for White), or `None` for an empty field or an
    /// unknown code.
    pub const fn fen_char(self) -> Option<char> {
        match self {
            PieceCode::WhitePawn => Some('P'),
            PieceCode::WhiteRook => Some('R'),
            PieceCode::WhiteKnight => Some('N'),
            PieceCode::WhiteBishop => Some('B'),
            PieceCode::WhiteKing => Some('K'),
            PieceCode::WhiteQueen => Some('Q'),
            PieceCode::BlackPawn => Some('p'),
            PieceCode::BlackRook => Some('r'),
            PieceCode::BlackKnight => Some('n'),
            PieceCode::BlackBishop => Some('b'),
            PieceCode::BlackKing => Some('k'),
            PieceCode::BlackQueen => Some('q'),
            PieceCode::Empty | PieceCode::Other(_) => None,
        }
    }

    /// The code for a FEN letter, or `None` if the letter is not a piece.
    pub const fn from_fen_char(c: char) -> Option<PieceCode> {
        match c {
            'P' => Some(PieceCode::WhitePawn),
            'R' => Some(PieceCode::WhiteRook),
            'N' => Some(PieceCode::WhiteKnight),
            'B' => Some(PieceCode::WhiteBishop),
            'K' => Some(PieceCode::WhiteKing),
            'Q' => Some(PieceCode::WhiteQueen),
            'p' => Some(PieceCode::BlackPawn),
            'r' => Some(PieceCode::BlackRook),
            'n' => Some(PieceCode::BlackKnight),
            'b' => Some(PieceCode::BlackBishop),
            'k' => Some(PieceCode::BlackKing),
            'q' => Some(PieceCode::BlackQueen),
            _ => None,
        }
    }

    /// Whether the field holds nothing.
    pub const fn is_empty(self) -> bool {
        matches!(self, PieceCode::Empty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_numbering_matches_the_protocol() {
        assert_eq!(Field::from_file_rank(0, 7).map(Field::index), Some(0)); // a8
        assert_eq!(Field::from_file_rank(7, 7).map(Field::index), Some(7)); // h8
        assert_eq!(Field::from_file_rank(0, 0).map(Field::index), Some(56)); // a1
        assert_eq!(Field::from_file_rank(7, 0).map(Field::index), Some(63)); // h1
        let e2 = Field::from_file_rank(4, 1).expect("e2");
        assert_eq!((e2.file(), e2.rank()), (4, 1));
        assert_eq!(Field::new(64), None);
    }

    #[test]
    fn piece_codes_round_trip() {
        for byte in 0..=20u8 {
            assert_eq!(PieceCode::from_byte(byte).byte(), byte);
        }
        for c in "PRNBKQprnbkq".chars() {
            assert_eq!(
                PieceCode::from_fen_char(c).and_then(PieceCode::fen_char),
                Some(c)
            );
        }
        assert_eq!(PieceCode::from_byte(6), PieceCode::WhiteQueen);
        assert_eq!(PieceCode::from_byte(9), PieceCode::BlackKnight);
    }
}
