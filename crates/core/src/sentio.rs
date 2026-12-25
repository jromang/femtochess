//! Boards that sense occupancy only, not which piece stands where (Tabutronic's Sentio, which
//! speaks Certabo's protocol): their game is followed from the occupied fields and the legal
//! moves, as PicoChess does, and reported as whole positions, so that the session needs nothing
//! else. The fields that differ from the position followed are lit.
//!
//! Ported from PicoChess's `eboard/certabo/sentio.py` (GPL-3.0-or-later), its names kept. Its
//! limits are PicoChess's: the board is taken with White on its ranks 1 and 2 (the starting
//! position's occupancy is the same either way round); castling is played king first; and where
//! PicoChess asks for the promotion's piece on its display, the pawn becomes a queen.

use femtochess_eboard_proto::{Field, PieceCode};
use shakmaty::uci::UciMove;
use shakmaty::{Bitboard, Board, Chess, Color, Move, Piece, Position, Role, Square};

use crate::board::{Orientation, codes_from_board};

/// The fields as a set of squares, White on the board's ranks 1 and 2 (`_occupied_to_squares`).
fn squares(occupied: &[bool; Field::COUNT]) -> Bitboard {
    Field::all()
        .filter(|f| occupied[f.index()])
        .map(|f| Orientation::WhiteBottom.square(f))
        .collect()
}

/// A capture's piece and squares, between its two lifts (`CapturePiece`).
#[derive(Clone, Copy, Debug)]
struct CapturePiece {
    piece: Piece,
    from: Square,
    to: Square,
}

/// What the board's occupancy meant.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Followed {
    /// The positions to report, in turn (`board_update`).
    pub positions: Vec<[PieceCode; Field::COUNT]>,
    /// Differences from the tracked position. An empty list clears the lights.
    /// `None` leaves them unchanged.
    pub lights: Option<Vec<Field>>,
}

/// A game followed from the occupied fields (`Sentio`).
#[derive(Clone, Debug, Default)]
pub struct Sentio {
    last: Option<[bool; Field::COUNT]>,
    board: Chess,
    /// Do not interpret partial placement of a diagram as legal moves.
    placing: bool,
    /// The positions before each move, for the takebacks and the slides (`board.pop()`).
    history: Vec<(Chess, Move)>,
    capture: Option<CapturePiece>,
}

impl Sentio {
    /// A game from the starting position.
    pub fn new() -> Sentio {
        Sentio::default()
    }

    /// A game from this position (PicoChess's tests set `sentio.board`).
    pub fn from_position(board: Chess) -> Sentio {
        Sentio {
            board,
            ..Sentio::default()
        }
    }

    /// Follow a confirmed diagram. Reuse the last reading even if the new
    /// position has the same occupancy and the sensors won't send it again.
    pub(crate) fn setup(&mut self, position: Chess) -> Followed {
        let last = self.last;
        *self = Self::from_position(position);
        self.placing = true;
        last.map_or_else(Followed::default, |seen| self.occupied(&seen))
    }

    /// The occupied fields changed (`occupied_squares`).
    pub fn occupied(&mut self, occupied: &[bool; Field::COUNT]) -> Followed {
        let mut out = Followed::default();
        if self.last.as_ref() == Some(occupied) {
            return out;
        }
        let first = self.last.is_none();
        self.last = Some(*occupied);
        let expected = self.board.board().occupied();
        let occupied = squares(occupied);
        if expected == occupied {
            self.placing = false;
            self.board_update(&mut out);
        } else if !(self.placing && first) && occupied == Board::new().occupied() {
            // The old layout at diagram selection may be the starting array.
            // Returning to it later still starts a fresh game.
            self.placing = false;
            self.board = Chess::default();
            self.history.clear();
            self.board_update(&mut out);
        } else if !self.placing && !self.take_back_move(occupied, &mut out) {
            self.check_valid_move(expected, occupied, &mut out);
        }
        // Compare after accepting a move or takeback. During castling the
        // rook may still need to move even after the king is in place.
        let differ = self.board.board().occupied() ^ occupied;
        out.lights = Some(
            differ
                .into_iter()
                .map(|s| Orientation::WhiteBottom.field(s))
                .collect(),
        );
        out
    }

    fn board_update(&self, out: &mut Followed) {
        out.positions.push(codes_from_board(
            self.board.board(),
            Orientation::WhiteBottom,
        ));
    }

    /// One piece gone, one come: a move; else a capture, lift by lift (`_check_valid_move`).
    fn check_valid_move(&mut self, expected: Bitboard, occupied: Bitboard, out: &mut Followed) {
        let missing: Vec<Square> = (expected & !occupied).into_iter().collect();
        let extra: Vec<Square> = (occupied & !expected).into_iter().collect();
        if !self.non_capture_move(&missing, &extra, out) {
            self.capture_move(&missing, &extra, out);
        }
    }

    fn non_capture_move(
        &mut self,
        missing: &[Square],
        extra: &[Square],
        out: &mut Followed,
    ) -> bool {
        if let ([from], [to]) = (missing, extra) {
            if !self.make_move(*from, *to, None, out) {
                // A promotion: to a queen (PicoChess asks which piece).
                self.make_move(*from, *to, Some(Role::Queen), out);
            }
            return true;
        }
        false
    }

    /// Both pieces lifted: the one whose turn it is captures the other; then put down on the
    /// other's square, or beside it for en passant (`_capture_move`).
    fn capture_move(&mut self, missing: &[Square], extra: &[Square], out: &mut Followed) {
        let board = self.board.board();
        match (missing, extra, self.capture) {
            ([a, b], [], _) => {
                self.capture = match (board.piece_at(*a), board.piece_at(*b)) {
                    (Some(pa), Some(pb)) if pa.color != pb.color => {
                        Some(if pa.color == self.board.turn() {
                            CapturePiece {
                                piece: pa,
                                from: *a,
                                to: *b,
                            }
                        } else {
                            CapturePiece {
                                piece: pb,
                                from: *b,
                                to: *a,
                            }
                        })
                    }
                    _ => None,
                };
            }
            ([_], [], Some(capture)) => {
                if !self.make_move(capture.from, capture.to, None, out) {
                    self.make_move(capture.from, capture.to, Some(Role::Queen), out);
                }
                self.capture = None;
            }
            ([_, _], [to], Some(capture)) if capture.piece.role == Role::Pawn => {
                self.capture = None;
                self.make_move(capture.from, *to, None, out);
            }
            _ => {}
        }
    }

    /// The legal move from `from` to `to`; else the last move's piece slid on to `to`
    /// (`_make_move`).
    fn make_move(
        &mut self,
        from: Square,
        to: Square,
        promotion: Option<Role>,
        out: &mut Followed,
    ) -> bool {
        if let Some(m) = legal(&self.board, from, to, promotion) {
            self.do_board_move(m, out);
            return true;
        }
        if let Some((before, last)) = self.history.pop() {
            if let Some(from) = last.from()
                && let Some(m) = legal(&before, from, to, promotion)
            {
                self.board = before;
                self.do_board_move(m, out);
                return true;
            }
            self.history.push((before, last));
        }
        false
    }

    /// Plays the move; castling is reported with the king moved first, as on the board
    /// (`_do_board_move`).
    fn do_board_move(&mut self, m: Move, out: &mut Followed) {
        if let Move::Castle { king, .. } = m {
            let mut board = self.board.board().clone();
            if let Some(piece) = board.remove_piece_at(king) {
                let to = Square::from_coords(
                    m.castling_side()
                        .map_or(king.file(), shakmaty::CastlingSide::king_to_file),
                    king.rank(),
                );
                board.set_piece_at(to, piece);
            }
            out.positions
                .push(codes_from_board(&board, Orientation::WhiteBottom));
            self.push(m);
        } else {
            self.push(m);
            self.board_update(out);
        }
    }

    fn push(&mut self, m: Move) {
        let before = self.board.clone();
        self.board.play_unchecked(m);
        self.history.push((before, m));
    }

    /// The board shows the position before the last move: taken back (`_take_back_move`).
    fn take_back_move(&mut self, occupied: Bitboard, out: &mut Followed) -> bool {
        match self.history.last() {
            Some((before, _)) if before.board().occupied() == occupied => {
                if let Some((before, _)) = self.history.pop() {
                    self.board = before;
                }
                self.board_update(out);
                true
            }
            _ => false,
        }
    }

    /// The side to move, for the tests.
    pub fn turn(&self) -> Color {
        self.board.turn()
    }
}

/// The legal move from `from` to `to` (the king's two squares for castling).
fn legal(position: &Chess, from: Square, to: Square, promotion: Option<Role>) -> Option<Move> {
    UciMove::Normal {
        from,
        to,
        promotion,
    }
    .to_move(position)
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::CastlingMode;
    use shakmaty::fen::Fen;

    fn position(fen: &str) -> Chess {
        fen.parse::<Fen>()
            .expect("a FEN")
            .into_position(CastlingMode::Standard)
            .expect("a legal position")
    }

    /// The occupancy a board shows for a placement (`_fen_to_occupied`).
    fn occupied(placement: &str) -> [bool; Field::COUNT] {
        let board: Board = placement.parse().expect("a placement");
        std::array::from_fn(|i| {
            Field::new(i as u8)
                .is_some_and(|f| board.piece_at(Orientation::WhiteBottom.square(f)).is_some())
        })
    }

    fn placements(out: &Followed) -> Vec<String> {
        out.positions
            .iter()
            .map(|codes| {
                crate::board::board_from_codes(codes, Orientation::WhiteBottom)
                    .board_fen()
                    .to_string()
            })
            .collect()
    }

    /// Feeds placements, collecting the positions reported (a position repeated at once is
    /// collected once: it changes nothing for the session) and the last lights.
    fn feed(sentio: &mut Sentio, steps: &[&str]) -> (Vec<String>, Option<Vec<Field>>) {
        let mut positions: Vec<String> = Vec::new();
        let mut lights = None;
        for step in steps {
            let out = sentio.occupied(&occupied(step));
            for p in placements(&out) {
                if positions.last() != Some(&p) {
                    positions.push(p);
                }
            }
            if out.lights.is_some() {
                lights = out.lights;
            }
        }
        (positions, lights)
    }

    fn fields(names: &[&str]) -> Vec<Field> {
        let mut fields: Vec<Field> = names
            .iter()
            .map(|n| {
                let square: Square = n.parse().expect("a square");
                Orientation::WhiteBottom.field(square)
            })
            .collect();
        fields.sort();
        fields
    }

    fn sorted(mut lights: Vec<Field>) -> Vec<Field> {
        lights.sort();
        lights
    }

    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR";

    // PicoChess's `tests/test_certabo_sentio.py`.

    #[test]
    fn returning_to_start_can_abandon_an_unfinished_diagram() {
        let start = occupied("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR");
        let mut board = Sentio::new();
        board.occupied(&start);
        let placement = board.setup(position("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1"));
        assert!(placement.positions.is_empty());
        assert!(board.occupied(&[false; Field::COUNT]).positions.is_empty());
        let reset = board.occupied(&start);
        assert_eq!(
            reset.positions,
            [codes_from_board(&Board::new(), Orientation::WhiteBottom)]
        );
        assert!(!board.placing);
    }

    #[test]
    fn leds_missing_all_pieces() {
        let (_, lights) = feed(&mut Sentio::new(), &["8/8/8/8/8/8/8/8"]);
        let all: Vec<Field> = (0..16).chain(48..64).filter_map(Field::new).collect();
        assert_eq!(lights.map(sorted), Some(all));
    }

    #[test]
    fn leds_missing_rook_a1_and_pawn_h2() {
        let (_, lights) = feed(
            &mut Sentio::new(),
            &["rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/1NBQKBNR"],
        );
        assert_eq!(lights, Some(fields(&["a1"])));
        let (_, lights) = feed(
            &mut Sentio::new(),
            &["rnbqkbnr/pppppppp/8/8/8/8/PPPPPPP1/RNBQKBNR"],
        );
        assert_eq!(lights, Some(fields(&["h2"])));
    }

    /// The lifted pawn lit (the reader adds the engine's move to it); put back, nothing differs.
    #[test]
    fn leds_for_a_piece_lifted_and_put_back() {
        let mut sentio = Sentio::new();
        let (_, lights) = feed(
            &mut sentio,
            &[START, "rnbqkbnr/pppppppp/8/8/8/8/PPPP1PPP/RNBQKBNR"],
        );
        assert_eq!(lights, Some(fields(&["e2"])));
        let (_, lights) = feed(&mut sentio, &[START]);
        assert_eq!(lights, Some(Vec::new()));
    }

    #[test]
    fn non_capture_move() {
        let (positions, lights) = feed(
            &mut Sentio::new(),
            &[
                START,
                "rnbqkbnr/pppppppp/8/8/8/8/PPPP1PPP/RNBQKBNR",
                "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR",
            ],
        );
        assert_eq!(
            positions,
            [START, "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR"]
        );
        assert_eq!(lights, Some(Vec::new()));
    }

    #[test]
    fn capture_move() {
        let mut sentio = Sentio::from_position(position(
            "rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq d6 0 2",
        ));
        let (positions, lights) = feed(
            &mut sentio,
            &[
                "rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR",
                "rnbqkbnr/ppp1pppp/8/3p4/8/8/PPPP1PPP/RNBQKBNR",
                "rnbqkbnr/ppp1pppp/8/8/8/8/PPPP1PPP/RNBQKBNR",
                "rnbqkbnr/ppp1pppp/8/3p4/8/8/PPPP1PPP/RNBQKBNR",
            ],
        );
        assert_eq!(
            positions,
            [
                "rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR",
                "rnbqkbnr/ppp1pppp/8/3P4/8/8/PPPP1PPP/RNBQKBNR",
            ]
        );
        assert_eq!(lights, Some(Vec::new()));
    }

    /// d5xc6 en passant, its three lifts and drops in any of PicoChess's orders.
    #[test]
    fn en_passant_moves() {
        let start = "rnbqkbnr/pp2pppp/8/2pP4/8/8/PPPP1PPP/RNBQKBNR";
        let done = "rnbqkbnr/pp2pppp/2P5/8/8/8/PPPP1PPP/RNBQKBNR";
        for steps in [
            [
                "rnbqkbnr/pp2pppp/8/2p5/8/8/PPPP1PPP/RNBQKBNR",
                "rnbqkbnr/pp2pppp/2P5/2p5/8/8/PPPP1PPP/RNBQKBNR",
                done,
            ],
            [
                "rnbqkbnr/pp2pppp/8/3P4/8/8/PPPP1PPP/RNBQKBNR",
                "rnbqkbnr/pp2pppp/8/8/8/8/PPPP1PPP/RNBQKBNR",
                done,
            ],
            [
                "rnbqkbnr/pp2pppp/8/2p5/8/8/PPPP1PPP/RNBQKBNR",
                "rnbqkbnr/pp2pppp/8/8/8/8/PPPP1PPP/RNBQKBNR",
                done,
            ],
        ] {
            let mut sentio = Sentio::from_position(position(&format!("{start} w KQkq c6 0 3")));
            let mut all = vec![start];
            all.extend(steps);
            let (positions, _) = feed(&mut sentio, &all);
            assert_eq!(positions, [start, done], "{steps:?}");
        }
    }

    /// Where PicoChess asks for the piece, the pawn becomes a queen.
    #[test]
    fn promotion_to_a_queen() {
        let mut sentio = Sentio::from_position(position("4k3/P7/8/8/8/8/8/4K3 w - - 0 1"));
        let (positions, _) = feed(
            &mut sentio,
            &[
                "4k3/P7/8/8/8/8/8/4K3",
                "4k3/8/8/8/8/8/8/4K3",
                "Q3k3/8/8/8/8/8/8/4K3",
            ],
        );
        assert_eq!(positions, ["4k3/P7/8/8/8/8/8/4K3", "Q3k3/8/8/8/8/8/8/4K3"]);
        let mut sentio = Sentio::from_position(position("1n2k3/P7/8/8/8/8/8/4K3 w - - 0 1"));
        let (positions, _) = feed(
            &mut sentio,
            &[
                "1n2k3/P7/8/8/8/8/8/4K3",
                "4k3/P7/8/8/8/8/8/4K3",
                "4k3/8/8/8/8/8/8/4K3",
                "1Q2k3/8/8/8/8/8/8/4K3",
            ],
        );
        assert_eq!(
            positions,
            ["1n2k3/P7/8/8/8/8/8/4K3", "1Q2k3/8/8/8/8/8/8/4K3"]
        );
    }

    #[test]
    fn detect_new_game() {
        let mut sentio = Sentio::from_position(position("4k3/P7/8/8/8/8/8/4K3 w - - 0 1"));
        let (positions, lights) = feed(&mut sentio, &[START]);
        assert_eq!(positions, [START]);
        assert_eq!(lights, Some(Vec::new()));
    }

    /// e2 to e3, then on to e4: the move is the slide's.
    #[test]
    fn sliding_piece() {
        let (positions, _) = feed(
            &mut Sentio::new(),
            &[
                START,
                "rnbqkbnr/pppppppp/8/8/8/4P3/PPPP1PPP/RNBQKBNR",
                "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR",
            ],
        );
        assert_eq!(
            positions,
            [
                START,
                "rnbqkbnr/pppppppp/8/8/8/4P3/PPPP1PPP/RNBQKBNR",
                "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR",
            ]
        );
    }

    #[test]
    fn castle() {
        let mut sentio = Sentio::from_position(position(
            "rnbqk2r/pppp1ppp/5n2/2b1p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4",
        ));
        let (mut positions, lights) = feed(
            &mut sentio,
            &[
                "rnbqk2r/pppp1ppp/5n2/2b1p3/2B1P3/5N2/PPPP1PPP/RNBQK2R",
                "rnbqk2r/pppp1ppp/5n2/2b1p3/2B1P3/5N2/PPPP1PPP/RNBQ3R",
                "rnbqk2r/pppp1ppp/5n2/2b1p3/2B1P3/5N2/PPPP1PPP/RNBQ2KR",
            ],
        );
        assert_eq!(lights.map(sorted), Some(fields(&["h1", "f1"])));
        let (rest, lights) = feed(
            &mut sentio,
            &[
                "rnbqk2r/pppp1ppp/5n2/2b1p3/2B1P3/5N2/PPPP1PPP/RNBQ2K1",
                "rnbqk2r/pppp1ppp/5n2/2b1p3/2B1P3/5N2/PPPP1PPP/RNBQ1RK1",
            ],
        );
        positions.extend(rest);
        assert_eq!(lights, Some(Vec::new()));
        assert_eq!(
            positions,
            [
                "rnbqk2r/pppp1ppp/5n2/2b1p3/2B1P3/5N2/PPPP1PPP/RNBQK2R",
                "rnbqk2r/pppp1ppp/5n2/2b1p3/2B1P3/5N2/PPPP1PPP/RNBQ2KR",
                "rnbqk2r/pppp1ppp/5n2/2b1p3/2B1P3/5N2/PPPP1PPP/RNBQ1RK1",
            ]
        );
        assert_eq!(sentio.turn(), Color::Black);
    }

    #[test]
    fn take_back() {
        let moves = [
            "e2e4", "c7c5", "g1f3", "d7d6", "f1b5", "c8d7", "b5d7", "b8d7",
        ];
        let mut board = Chess::default();
        let mut sentio = Sentio::new();
        for uci in moves {
            let m = uci
                .parse::<UciMove>()
                .expect("UCI")
                .to_move(&board)
                .expect("legal");
            sentio.history.push((board.clone(), m));
            board.play_unchecked(m);
        }
        sentio.board = board;
        let (positions, lights) = feed(
            &mut sentio,
            &[
                "r2qkbnr/pp1npppp/3p4/2p5/4P3/5N2/PPPP1PPP/RNBQK2R",
                // Takes back b8d7.
                "r2qkbnr/pp2pppp/3p4/2p5/4P3/5N2/PPPP1PPP/RNBQK2R",
                "rn1qkbnr/pp2pppp/3p4/2p5/4P3/5N2/PPPP1PPP/RNBQK2R",
                "rn1qkbnr/pp1Bpppp/3p4/2p5/4P3/5N2/PPPP1PPP/RNBQK2R",
                // Takes back b5d7.
                "rn1qkbnr/pp2pppp/3p4/2p5/4P3/5N2/PPPP1PPP/RNBQK2R",
                "rn1qkbnr/pp2pppp/3p4/1Bp5/4P3/5N2/PPPP1PPP/RNBQK2R",
                "rn1qkbnr/pp1bpppp/3p4/1Bp5/4P3/5N2/PPPP1PPP/RNBQK2R",
            ],
        );
        assert_eq!(
            positions,
            [
                "r2qkbnr/pp1npppp/3p4/2p5/4P3/5N2/PPPP1PPP/RNBQK2R",
                "rn1qkbnr/pp1Bpppp/3p4/2p5/4P3/5N2/PPPP1PPP/RNBQK2R",
                "rn1qkbnr/pp1bpppp/3p4/1Bp5/4P3/5N2/PPPP1PPP/RNBQK2R",
            ]
        );
        assert_eq!(lights, Some(Vec::new()));
    }
}
