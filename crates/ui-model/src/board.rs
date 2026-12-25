//! A board as the screens draw it: its squares from a player's side, the pieces' figures, what is
//! marked on it, and what has to change on it in words.

use femtochess_core::movedetect::Correction;
use femtochess_core::shakmaty::{Board, Color, File, Piece, Rank, Role, Square};

use crate::{Language, text};

/// A board drawn from the player's side: `squares` holds 64 squares, top-left first.
#[derive(Clone, PartialEq)]
pub struct BoardView {
    pub squares: Vec<SquareView>,
    /// From and to, in square units from the top-left corner (centres at .5).
    pub arrow: Option<((f32, f32), (f32, f32))>,
}

/// The board drawn, a line a row, a missing piece between brackets; then what is marked.
impl std::fmt::Debug for BoardView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let square = |square: &SquareView| match square.piece {
            Some(piece) if piece.ghost => format!("({})", piece.outline.unwrap_or(piece.solid)),
            Some(piece) => format!(" {} ", piece.outline.unwrap_or(piece.solid)),
            None => if square.dark { " : " } else { " . " }.into(),
        };
        let rows: Vec<String> = self
            .squares
            .chunks(8)
            .map(|row| row.iter().map(square).collect())
            .collect();
        let marked: Vec<_> = self
            .squares
            .iter()
            .filter(|square| square.mark != Mark::default())
            .map(|square| (square.col, square.row, square.mark))
            .collect();
        f.debug_struct("BoardView")
            .field("rows", &rows)
            .field("marked", &format_args!("{marked:?}"))
            .field("arrow", &format_args!("{:?}", self.arrow))
            .finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SquareView {
    pub col: u8,
    pub row: u8,
    pub dark: bool,
    pub piece: Option<PieceView>,
    pub mark: Mark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PieceView {
    pub white: bool,
    /// The filled figure (♚…♟).
    pub solid: char,
    /// The outline drawn over a white piece (♔…♙).
    pub outline: Option<char>,
    /// A piece that should be there and is not.
    pub ghost: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mark {
    #[default]
    None,
    /// The last move.
    Last,
    /// The squares of the move to play.
    Target,
    /// A square to fix.
    Wrong,
}

/// One change to make on the board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorrectionLine {
    pub verb: String,
    pub target: String,
}

/// Corrections in words, with the squares to mark and the pieces that miss.
#[expect(clippy::type_complexity, reason = "a table of cases")]
pub(crate) fn correction_lines(
    lang: Language,
    corrections: &[Correction],
) -> (
    Vec<CorrectionLine>,
    Vec<(Square, Mark)>,
    Vec<(Square, Piece)>,
) {
    let mut marks = Vec::new();
    let mut ghosts = Vec::new();
    let mut lines = Vec::new();
    for correction in corrections {
        match *correction {
            Correction::Put { square, piece } => {
                marks.push((square, Mark::Wrong));
                ghosts.push((square, piece));
                lines.push(CorrectionLine {
                    verb: text::put(lang),
                    target: format!("{}{square}", figure(piece)),
                });
            }
            Correction::Clear { square } => {
                marks.push((square, Mark::Wrong));
                lines.push(CorrectionLine {
                    verb: text::clear(lang),
                    target: square.to_string(),
                });
            }
        }
    }
    (lines, marks, ghosts)
}

pub(crate) fn squares_of(uci: &str) -> (Option<Square>, Option<Square>) {
    let square =
        |range: std::ops::Range<usize>| uci.get(range).and_then(|s| s.parse::<Square>().ok());
    (square(0..2), square(2..4))
}

/// A board seen from `human`'s side.
pub(crate) fn board_view(
    board: &Board,
    human: Color,
    marks: &[(Square, Mark)],
    ghosts: &[(Square, Piece)],
    arrow: Option<(Square, Square)>,
) -> BoardView {
    let mut squares = Vec::with_capacity(64);
    for row in 0..8u8 {
        for col in 0..8u8 {
            let square = square_at(col, row, human);
            let ghost = ghosts.iter().find(|(s, _)| *s == square).map(|&(_, p)| p);
            let piece = match ghost {
                Some(p) => Some(piece_view(p, true)),
                None => board.piece_at(square).map(|p| piece_view(p, false)),
            };
            let mark = marks
                .iter()
                .find(|(s, _)| *s == square)
                .map_or(Mark::None, |&(_, m)| m);
            squares.push(SquareView {
                col,
                row,
                dark: (square.file().to_u32() + square.rank().to_u32()).is_multiple_of(2),
                piece,
                mark,
            });
        }
    }
    let centre = |square: Square| {
        let (col, row) = cell_of(square, human);
        (f32::from(col) + 0.5, f32::from(row) + 0.5)
    };
    BoardView {
        squares,
        arrow: arrow.map(|(from, to)| (centre(from), centre(to))),
    }
}

fn square_at(col: u8, row: u8, human: Color) -> Square {
    let (file, rank) = match human {
        Color::White => (u32::from(col), 7 - u32::from(row)),
        Color::Black => (7 - u32::from(col), u32::from(row)),
    };
    Square::from_coords(File::new(file), Rank::new(rank))
}

fn cell_of(square: Square, human: Color) -> (u8, u8) {
    let (file, rank) = (square.file().to_u32() as u8, square.rank().to_u32() as u8);
    match human {
        Color::White => (file, 7 - rank),
        Color::Black => (7 - file, rank),
    }
}

fn piece_view(piece: Piece, ghost: bool) -> PieceView {
    let white = piece.color == Color::White;
    PieceView {
        white,
        solid: solid_figure(piece.role),
        outline: white.then(|| outline_figure(piece.role)),
        ghost,
    }
}

fn solid_figure(role: Role) -> char {
    match role {
        Role::King => '♚',
        Role::Queen => '♛',
        Role::Rook => '♜',
        Role::Bishop => '♝',
        Role::Knight => '♞',
        Role::Pawn => '♟',
    }
}

fn outline_figure(role: Role) -> char {
    match role {
        Role::King => '♔',
        Role::Queen => '♕',
        Role::Rook => '♖',
        Role::Bishop => '♗',
        Role::Knight => '♘',
        Role::Pawn => '♙',
    }
}

/// The figure of a piece in text: outline for White, filled for Black.
pub(crate) fn figure(piece: Piece) -> char {
    match piece.color {
        Color::White => outline_figure(piece.role),
        Color::Black => solid_figure(piece.role),
    }
}

/// SAN with figurines for the pieces of `mover` ("Nf3" → "♘f3").
pub fn figurine(san: &str, mover: Color) -> String {
    san.chars()
        .map(|c| match Role::from_char(c.to_ascii_lowercase()) {
            Some(role) if c.is_ascii_uppercase() && role != Role::Pawn => {
                figure(Piece { color: mover, role })
            }
            _ => c,
        })
        .collect()
}
