//! Settings chosen on the board, as in PicoChess (`dgt/display.py`, `dgt/menu.py`): the starting
//! position with one extra queen, whose square picks the setting, and a few other positions.
//! The position is read in the session's orientation, so a player of the black pieces uses the
//! same squares, seen from White.
//!
//! | Position | Setting |
//! |---|---|
//! | black queen on a3 … h3, a4 … h4 | opening book 1 to 16 of the list (`books.ini`) |
//! | black queen on a5 … h5 | the engine's level, from its weakest to its strongest |
//! | black queen on a6 … h6 | engine 1 to 8 of the list |
//! | white queen on a5 … h5 | mode: normal, PGN replay, analysis, kibitz, observe, ponder, training, remote |
//! | white queen on a6 … h6 | time per move: 1, 3, 5, 10, 15, 30, 60, 90 s |
//! | white queen on a4 … h4 | a game in 1, 3, 5, 10, 15, 30, 60, 90 min |
//! | white queen on a3 … h3 | Fischer: 1+1, 3+2, 5+3, 10+5, 15+10, 30+15, 60+20, 90+30 |
//! | only the two kings on the 4th rank | an increment alone: 0+5 … 0+90 |
//! | a white queen instead of the white king | switch off |
//! | a black queen instead of the black king | restart |
//!
//! And during a game, the two kings in the centre declare its result ([`declared_result`]).

use std::time::Duration;

use shakmaty::{Bitboard, Board, Color, Piece, Rank, Role, Square};

use crate::clock::{Cadence, TimeControl};

/// A setting the board asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardCommand {
    /// The book at this position of the list, 0 to 15.
    Book(usize),
    /// The engine's level, 0 (its weakest) to 7 (its strongest): see [`spread`].
    Level(usize),
    /// The engine at this position of the list, 0 to 7.
    Engine(usize),
    Mode(Mode),
    /// The time control of the games.
    Time(Cadence),
    /// Switch the board off.
    PowerOff,
    Restart,
}

/// PicoChess's modes, in the order of the 5th rank (and Brain, from its menu only).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// A game against the engine.
    #[default]
    Normal,
    PgnReplay,
    Analysis,
    Kibitz,
    Observe,
    Ponder,
    Training,
    Remote,
    /// A game against the engine, which thinks on the player's time too.
    Brain,
}

impl Mode {
    /// The engine watches and the player plays both sides: it analyses every position.
    pub fn watching(self) -> bool {
        matches!(
            self,
            Mode::Analysis | Mode::Kibitz | Mode::Observe | Mode::Ponder
        )
    }
}

/// The modes, a5 to h5.
pub const MODES: [Mode; 8] = [
    Mode::Normal,
    Mode::PgnReplay,
    Mode::Analysis,
    Mode::Kibitz,
    Mode::Observe,
    Mode::Ponder,
    Mode::Training,
    Mode::Remote,
];

/// Time per move in seconds, a6 to h6.
pub const MOVE_TIMES: [u64; 8] = [1, 3, 5, 10, 15, 30, 60, 90];
/// A game in so many minutes, a4 to h4.
pub const BLITZ: [u64; 8] = [1, 3, 5, 10, 15, 30, 60, 90];
/// Fischer, minutes and increment in seconds, a3 to h3.
pub const FISCHER: [(u64, u64); 8] = [
    (1, 1),
    (3, 2),
    (5, 3),
    (10, 5),
    (15, 10),
    (30, 15),
    (60, 20),
    (90, 30),
];
/// The increment alone, in seconds, by where the two kings stand on the 4th rank: the black king,
/// the white king.
pub const INCREMENTS: [(Square, Square, u64); 7] = [
    (Square::A4, Square::C4, 5),
    (Square::B4, Square::D4, 10),
    (Square::C4, Square::E4, 15),
    (Square::D4, Square::F4, 20),
    (Square::E4, Square::G4, 30),
    (Square::F4, Square::H4, 60),
    (Square::A4, Square::D4, 90),
];

/// The level of `index` (0 to 7, a5 to h5) among `count` levels, from 0: PicoChess's
/// `min(floor(count / 7 × index), count − 1)`, so that a5 is the weakest and h5 the strongest.
pub fn spread(index: usize, count: usize) -> usize {
    (count * index / 7).min(count.saturating_sub(1))
}

const fn piece(color: Color, role: Role) -> Piece {
    Piece { color, role }
}

/// The setting `board` asks for, if it is one of the positions of the table.
pub fn recognize(board: &Board) -> Option<BoardCommand> {
    power(board)
        .or_else(|| increment(board))
        .or_else(|| extra_queen(board))
}

/// The starting position with one extra queen.
fn extra_queen(board: &Board) -> Option<BoardCommand> {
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
    if piece.role != Role::Queen {
        return None;
    }
    let file = usize::from(square.file());
    Some(match (piece.color, square.rank()) {
        (Color::Black, Rank::Third) => BoardCommand::Book(file),
        (Color::Black, Rank::Fourth) => BoardCommand::Book(8 + file),
        (Color::Black, Rank::Fifth) => BoardCommand::Level(file),
        (Color::Black, Rank::Sixth) => BoardCommand::Engine(file),
        (Color::White, Rank::Fifth) => BoardCommand::Mode(MODES[file]),
        (Color::White, Rank::Sixth) => {
            BoardCommand::Time(Cadence::MoveTime(Duration::from_secs(MOVE_TIMES[file])))
        }
        (Color::White, Rank::Fourth) => {
            BoardCommand::Time(Cadence::Game(TimeControl::fischer(BLITZ[file], 0)))
        }
        (Color::White, Rank::Third) => {
            let (minutes, increment) = FISCHER[file];
            BoardCommand::Time(Cadence::Game(TimeControl::fischer(minutes, increment)))
        }
        _ => return None,
    })
}

/// Only the two kings, on the 4th rank: an increment alone.
fn increment(board: &Board) -> Option<BoardCommand> {
    if board.occupied().count() != 2 {
        return None;
    }
    INCREMENTS.iter().find_map(|&(black, white, seconds)| {
        (board.piece_at(black) == Some(piece(Color::Black, Role::King))
            && board.piece_at(white) == Some(piece(Color::White, Role::King)))
        .then_some(BoardCommand::Time(Cadence::Game(TimeControl::fischer(
            0, seconds,
        ))))
    })
}

/// A queen instead of a king on the starting position, or two queens of a colour alone on d1
/// and e1; either way round (PicoChess lists both orientations).
fn power(board: &Board) -> Option<BoardCommand> {
    let mut turned = board.clone();
    turned.rotate_180();
    [board, &turned].into_iter().find_map(|b| {
        if is_power(b, Color::White) {
            Some(BoardCommand::PowerOff)
        } else if is_power(b, Color::Black) {
            Some(BoardCommand::Restart)
        } else {
            None
        }
    })
}

fn is_power(board: &Board, color: Color) -> bool {
    let king = match color {
        Color::White => Square::E1,
        Color::Black => Square::E8,
    };
    let mut start = Board::new();
    start.set_piece_at(king, piece(color, Role::Queen));
    let mut two_queens = Board::empty();
    two_queens.set_piece_at(Square::D1, piece(color, Role::Queen));
    two_queens.set_piece_at(Square::E1, piece(color, Role::Queen));
    *board == start || *board == two_queens
}

/// The result the two kings declare, standing alone on the 4th and 5th ranks in the centre
/// (PicoChess's "drawresign", whatever stands on the other ranks): on d5 and e4, White wins; on
/// e5 and d4, Black wins; side by side on d5 and e5, or on d4 and e4, a draw. Either king may
/// stand on either square. `Some(winner)`, `None` inside for a draw. The kings touch each other:
/// no position of a game ever looks like this.
pub fn declared_result(board: &Board) -> Option<Option<Color>> {
    let ranks = Bitboard::from_rank(Rank::Fourth) | Bitboard::from_rank(Rank::Fifth);
    let middle = board.occupied() & ranks;
    let kings = board.kings() & middle;
    if middle != kings || kings.count() != 2 || (board.by_color(Color::White) & kings).count() != 1
    {
        return None;
    }
    let on = |a: Square, b: Square| kings == Bitboard::from(a) | Bitboard::from(b);
    if on(Square::D5, Square::E4) {
        Some(Some(Color::White))
    } else if on(Square::E5, Square::D4) {
        Some(Some(Color::Black))
    } else if on(Square::D5, Square::E5) || on(Square::D4, Square::E4) {
        Some(None)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::fen::Fen;

    fn with(square: Square, piece: Piece) -> Board {
        let mut board = Board::new();
        board.set_piece_at(square, piece);
        board
    }

    fn fen(text: &str) -> Board {
        text.parse::<Fen>().expect("FEN").into_setup().board
    }

    const BLACK_QUEEN: Piece = piece(Color::Black, Role::Queen);
    const WHITE_QUEEN: Piece = piece(Color::White, Role::Queen);

    #[test]
    fn an_extra_black_queen_picks_a_book_a_level_or_an_engine() {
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
        assert_eq!(
            recognize(&with(Square::C5, BLACK_QUEEN)),
            Some(BoardCommand::Level(2))
        );
        assert_eq!(
            recognize(&with(Square::H6, BLACK_QUEEN)),
            Some(BoardCommand::Engine(7))
        );
    }

    /// PicoChess's own positions (`dgt/display.py`, `dgt/menu.py`), as FENs.
    #[test]
    fn picochess_positions() {
        let cases = [
            (
                "rnbqkbnr/pppppppp/8/2Q5/8/8/PPPPPPPP/RNBQKBNR",
                BoardCommand::Mode(Mode::Analysis),
            ),
            (
                "rnbqkbnr/pppppppp/8/7Q/8/8/PPPPPPPP/RNBQKBNR",
                BoardCommand::Mode(Mode::Remote),
            ),
            (
                "rnbqkbnr/pppppppp/3Q4/8/8/8/PPPPPPPP/RNBQKBNR",
                BoardCommand::Time(Cadence::MoveTime(Duration::from_secs(10))),
            ),
            (
                "rnbqkbnr/pppppppp/8/8/5Q2/8/PPPPPPPP/RNBQKBNR",
                BoardCommand::Time(Cadence::Game(TimeControl::fischer(30, 0))),
            ),
            (
                "rnbqkbnr/pppppppp/8/8/8/4Q3/PPPPPPPP/RNBQKBNR",
                BoardCommand::Time(Cadence::Game(TimeControl::fischer(15, 10))),
            ),
            (
                "8/8/8/8/k1K5/8/8/8",
                BoardCommand::Time(Cadence::Game(TimeControl::fischer(0, 5))),
            ),
            (
                "8/8/8/8/k2K4/8/8/8",
                BoardCommand::Time(Cadence::Game(TimeControl::fischer(0, 90))),
            ),
            (
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQQBNR",
                BoardCommand::PowerOff,
            ),
            (
                "RNBQQBNR/PPPPPPPP/8/8/8/8/pppppppp/rnbkqbnr",
                BoardCommand::PowerOff,
            ),
            ("8/8/8/8/8/8/8/3QQ3", BoardCommand::PowerOff),
            ("3QQ3/8/8/8/8/8/8/8", BoardCommand::PowerOff),
            (
                "rnbqqbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR",
                BoardCommand::Restart,
            ),
            (
                "RNBKQBNR/PPPPPPPP/8/8/8/8/pppppppp/rnbqqbnr",
                BoardCommand::Restart,
            ),
            ("8/8/8/8/8/8/8/3qq3", BoardCommand::Restart),
            ("3qq3/8/8/8/8/8/8/8", BoardCommand::Restart),
        ];
        for (position, command) in cases {
            assert_eq!(recognize(&fen(position)), Some(command), "{position}");
        }
    }

    #[test]
    fn anything_else_is_no_command() {
        assert_eq!(recognize(&Board::new()), None);
        // A white queen on the 7th or 8th rank does not fit on the starting position anyway; on
        // the 3rd rank it is a time control, not a book.
        assert_ne!(
            recognize(&with(Square::C3, WHITE_QUEEN)),
            Some(BoardCommand::Book(2))
        );
        // Another piece.
        assert_eq!(
            recognize(&with(Square::C5, piece(Color::Black, Role::Rook))),
            None
        );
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
        // The kings on the 4th rank, the other way round or with a piece more.
        assert_eq!(recognize(&fen("8/8/8/8/K1k5/8/8/8")), None);
        assert_eq!(recognize(&fen("8/8/8/8/k1K5/8/P7/8")), None);
    }

    #[test]
    fn levels_spread_from_weakest_to_strongest() {
        // Maia, 600 to 2600 by 100: 21 levels.
        let elos: Vec<usize> = (0..8).map(|i| 600 + 100 * spread(i, 21)).collect();
        assert_eq!(elos, [600, 900, 1200, 1500, 1800, 2100, 2400, 2600]);
        assert_eq!(
            (0..8).map(|i| spread(i, 3)).collect::<Vec<_>>(),
            [0, 0, 0, 1, 1, 2, 2, 2]
        );
        assert_eq!(spread(7, 1), 0);
        assert_eq!(spread(3, 0), 0);
    }

    #[test]
    fn the_kings_in_the_centre_declare_the_result() {
        let declared = |position: &str| declared_result(&fen(position));
        assert_eq!(declared("8/8/8/3k4/4K3/8/8/8"), Some(Some(Color::White)));
        assert_eq!(declared("8/8/8/3K4/4k3/8/8/8"), Some(Some(Color::White)));
        assert_eq!(declared("8/8/8/4k3/3K4/8/8/8"), Some(Some(Color::Black)));
        assert_eq!(declared("8/8/8/4K3/3k4/8/8/8"), Some(Some(Color::Black)));
        assert_eq!(declared("8/8/8/3kK3/8/8/8/8"), Some(None));
        assert_eq!(declared("8/8/8/8/3Kk3/8/8/8"), Some(None));
        // Whatever stands on the other ranks.
        assert_eq!(
            declared("r6r/pp3ppp/8/3k4/4K3/8/PP3PPP/R6R"),
            Some(Some(Color::White))
        );
        // Not with another piece in the middle, nor elsewhere than the centre.
        assert_eq!(declared("8/8/8/3k4/4KP2/8/8/8"), None);
        assert_eq!(declared("8/8/8/2k5/4K3/8/8/8"), None);
    }
}
