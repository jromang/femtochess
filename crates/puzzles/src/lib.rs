//! The puzzles (#100): a selection of Lichess's puzzle database (CC0), read from the card a few
//! thousand at a time.
//!
//! Setting up a position takes longer than many puzzles take to solve: some 20 pieces to handle
//! between two taken at random. The next one is therefore the closest to the pieces already on
//! the board, among those of the right rating and theme ([`Puzzles::pick`]): some 7 pieces among
//! two thousand.
//!
//! The file (`.puzzles`), little-endian, built by the `femtochess-puzzles` tool
//! ([`Builder`]):
//! - header: `FCPUZZLE`, version (u16), puzzles (u32), source (its length, u16, then UTF-8);
//! - fence: where each [`STEP`] points of rating start among the records, and the last ones end
//!   ([`STEPS`] + 1 offsets, u32), then the themes found in each step (u64 of bits);
//! - records, by step of rating: their length after this byte (u8), rating (u16), themes (a bit
//!   per [`THEMES`], 40 bits), Lichess's id (5 bytes), the side to move and the castling rights
//!   (u8: bit 0 Black to move, then White's king's and queen's sides, Black's), the en passant
//!   file (u8, 255 for none), the occupied squares (u64, a1 first), their pieces (4 bits each,
//!   in the squares' order, the low half first: 1 pawn to 6 king, 8 more for Black), then the
//!   moves (Polyglot's encoding, u16): the opponent's, which leads to the puzzle, then the
//!   solution's, the opponent's replies among them.

// Outside data: an index is one that was checked, and a number keeps its value.
#![cfg_attr(
    not(test),
    warn(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
        clippy::indexing_slicing,
        clippy::string_slice
    )
)]

#[cfg(feature = "builder")]
mod builder;
pub mod training;

use std::io::{self, Read, Seek};

use femtochess_bounded::Source;
use femtochess_polyglot as polyglot;
use femtochess_random::Xorshift64;
use shakmaty::{
    Bitboard, Board, CastlingMode, Chess, Color, File, FromSetup, Move, Piece, Position,
    PositionError, Rank, Role, Setup, Square,
};

#[cfg(feature = "builder")]
pub use builder::Builder;

/// Where the puzzles are on the card.
pub const PATH: &str = "puzzles/lichess.puzzles";

const MAGIC: &[u8; 8] = b"FCPUZZLE";
/// The format's version.
pub const VERSION: u16 = 1;
/// The rating points of a step of the fence.
pub const STEP: u16 = 10;
/// The steps: ratings up to 3500.
pub const STEPS: usize = 350;

/// The themes kept, by Lichess's names: a puzzle's are bits, in this order.
pub const THEMES: [&str; 35] = [
    "mateIn1",
    "mateIn2",
    "mateIn3",
    "mateIn4",
    "mateIn5",
    "backRankMate",
    "smotheredMate",
    "fork",
    "pin",
    "skewer",
    "discoveredAttack",
    "doubleCheck",
    "deflection",
    "attraction",
    "sacrifice",
    "hangingPiece",
    "trappedPiece",
    "capturingDefender",
    "clearance",
    "intermezzo",
    "xRayAttack",
    "advancedPawn",
    "promotion",
    "kingsideAttack",
    "quietMove",
    "defensiveMove",
    "zugzwang",
    "opening",
    "middlegame",
    "endgame",
    "pawnEndgame",
    "knightEndgame",
    "bishopEndgame",
    "rookEndgame",
    "queenEndgame",
];

/// The bits of these themes; the unknown ones are left out.
pub fn themes<'a>(names: impl IntoIterator<Item = &'a str>) -> u64 {
    names
        .into_iter()
        .filter_map(|name| THEMES.iter().position(|t| *t == name))
        .fold(0, |bits, i| bits | 1 << i)
}

/// A puzzle.
#[derive(Clone, Debug)]
pub struct Puzzle {
    /// Lichess's: `lichess.org/training/<id>`.
    pub id: String,
    pub rating: u16,
    /// A bit per [`THEMES`].
    pub themes: u64,
    /// The position before the opponent's move.
    pub start: Chess,
    /// The opponent's move, then the solution's: the player's, the replies between them.
    pub moves: Vec<Move>,
}

/// The puzzles wanted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub rating: u16,
    /// Any of these themes; 0 for all puzzles.
    pub themes: u64,
    /// The most pieces on the board.
    pub pieces: Option<u32>,
}

/// A puzzle asked for: what [`Puzzles::answer`] picks it by.
#[derive(Clone, Debug)]
pub struct Request {
    pub wanted: Wanted,
    /// The pieces now on the board.
    pub board: Board,
    /// The ids of those proposed last.
    pub seen: Vec<String>,
    pub random: Xorshift64,
}

/// Why a file is not one of puzzles this build reads.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("puzzles: {0}")]
    Read(#[from] femtochess_bounded::Error),
    #[error("not a file of puzzles")]
    Foreign,
    #[error("puzzles of version {0}, this one reads {VERSION}")]
    Version(u16),
    /// More puzzles than the records have room for.
    #[error("{0} puzzles, more than the file holds")]
    Count(u32),
    /// A step of rating ends before it starts.
    #[error("puzzles: its steps of rating")]
    Fence,
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Error {
        Error::Read(e.into())
    }
}

impl Error {
    /// Whether the card has no puzzles.
    pub fn is_missing(&self) -> bool {
        matches!(self, Error::Read(e) if e.is_missing())
    }
}

/// How many pieces a hand takes to go from one board to the other: those to put down (from
/// another square or the box), and those only to take off.
pub fn handled(from: &Board, to: &Board) -> u32 {
    let mut put = 0;
    let mut spare = 0;
    for color in Color::ALL {
        for role in Role::ALL {
            let pieces = |b: &Board| b.by_color(color) & b.by_role(role);
            let (from, to) = (pieces(from), pieces(to));
            put += (to & !from).count();
            spare += from.count().saturating_sub(to.count());
        }
    }
    u32::try_from(put + spare).unwrap_or(u32::MAX)
}

/// The step of a rating.
fn step(rating: u16) -> usize {
    usize::from(rating / STEP).min(STEPS - 1)
}

/// The fixed part of a record: rating, themes, id, side and castling, en passant, occupied.
const FIXED: usize = 2 + 5 + 5 + 1 + 1 + 8;
/// The shortest record: its length, the fixed part, two kings and two moves.
const SHORTEST: u64 = 1 + FIXED as u64 + 1 + 4;

/// The squares of the rooks that castle, in the bits' order.
const ROOKS: [Square; 4] = [Square::H1, Square::A1, Square::H8, Square::A8];

/// A record's bytes, after its length.
#[derive(Clone, Copy)]
struct Raw<'a> {
    fixed: &'a [u8; FIXED],
    /// Four bits each, in the squares' order.
    pieces: &'a [u8],
    moves: &'a [u8],
}

impl<'a> Raw<'a> {
    /// The record, when its length holds what it must.
    fn new(bytes: &'a [u8]) -> Option<Raw<'a>> {
        let (fixed, rest) = bytes.split_first_chunk()?;
        let raw = Raw {
            fixed,
            pieces: &[],
            moves: rest,
        };
        let (pieces, moves) = rest.split_at_checked(raw.occupied().count().div_ceil(2))?;
        (moves.len() >= 4).then_some(Raw {
            pieces,
            moves,
            ..raw
        })
    }

    fn rating(self) -> u16 {
        u16::from_le_bytes([self.fixed[0], self.fixed[1]])
    }

    fn themes(self) -> u64 {
        let mut bytes = [0; 8];
        bytes[..5].copy_from_slice(&self.fixed[2..7]);
        u64::from_le_bytes(bytes)
    }

    fn id(self) -> &'a [u8] {
        &self.fixed[7..12]
    }

    fn occupied(self) -> Bitboard {
        let mut bytes = [0; 8];
        bytes.copy_from_slice(&self.fixed[14..22]);
        Bitboard(u64::from_le_bytes(bytes))
    }

    fn count(self) -> u32 {
        u32::try_from(self.occupied().count()).unwrap_or(u32::MAX)
    }

    /// The pieces before the opponent's move.
    fn board(self) -> Option<Board> {
        let mut board = Board::empty();
        for (i, square) in self.occupied().into_iter().enumerate() {
            let byte = self.pieces.get(i / 2)?;
            let code = if i % 2 == 0 { byte & 15 } else { byte >> 4 };
            let role = Role::try_from(code & 7).ok()?;
            let color = Color::from_white(code & 8 == 0);
            board.set_piece_at(square, Piece { color, role });
        }
        Some(board)
    }

    fn moves(self) -> impl Iterator<Item = u16> + 'a {
        let (moves, _) = self.moves.as_chunks::<2>();
        moves.iter().map(|m| u16::from_le_bytes(*m))
    }

    /// The pieces to set up: after the opponent's move, which is only carried out here, not
    /// checked.
    fn puzzle_board(self) -> Option<Board> {
        let mut board = self.board()?;
        let m = self.moves().next()?;
        let to = Square::new(u32::from(m & 63));
        let from = Square::new(u32::from((m >> 6) & 63));
        let piece = board.remove_piece_at(from)?;
        let taken = board.remove_piece_at(to);
        // Castling is written as the king taking its rook.
        if piece.role == Role::King && taken == Some(piece.color.rook()) {
            let (king, rook) = if to > from {
                (File::G, File::F)
            } else {
                (File::C, File::D)
            };
            board.set_piece_at(Square::from_coords(king, to.rank()), piece);
            board.set_piece_at(Square::from_coords(rook, to.rank()), piece.color.rook());
            return Some(board);
        }
        // En passant: a pawn to an empty square of another file.
        if piece.role == Role::Pawn && taken.is_none() && from.file() != to.file() {
            board.discard_piece_at(Square::from_coords(to.file(), from.rank()));
        }
        let role = match (m >> 12) & 7 {
            1 => Role::Knight,
            2 => Role::Bishop,
            3 => Role::Rook,
            4 => Role::Queen,
            _ => piece.role,
        };
        board.set_piece_at(to, Piece { role, ..piece });
        Some(board)
    }

    fn puzzle(self) -> Option<Puzzle> {
        let flags = self.fixed[12];
        let turn = Color::from_white(flags & 1 == 0);
        let mut castling_rights = Bitboard::EMPTY;
        for (i, rook) in ROOKS.into_iter().enumerate() {
            if flags & (2 << i) != 0 {
                castling_rights.add(rook);
            }
        }
        let ep_square = (self.fixed[13] < 8).then(|| {
            let rank = turn.fold_wb(Rank::Sixth, Rank::Third);
            Square::from_coords(File::new(u32::from(self.fixed[13])), rank)
        });
        let setup = Setup {
            board: self.board()?,
            turn,
            castling_rights,
            ep_square,
            ..Setup::empty()
        };
        let start = Chess::from_setup(setup, CastlingMode::Standard)
            .or_else(PositionError::ignore_too_much_material)
            .ok()?;
        let mut position = start.clone();
        let mut moves = Vec::new();
        for raw in self.moves() {
            let m = polyglot::decode(raw, &position)?;
            position.play_unchecked(m);
            moves.push(m);
        }
        Some(Puzzle {
            id: String::from_utf8_lossy(self.id()).into_owned(),
            rating: self.rating(),
            themes: self.themes(),
            start,
            moves,
        })
    }
}

/// The card's puzzles.
pub struct Puzzles<R> {
    file: Source<R>,
    count: u32,
    source: String,
    fence: Vec<u32>,
    /// The themes found in each step.
    themes: Vec<u64>,
    data: u64,
}

impl<R> std::fmt::Debug for Puzzles<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Puzzles")
            .field("count", &self.count)
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

/// Candidates enough to choose the closest of.
const ENOUGH: usize = 2000;
/// With fewer than these within some rating points, puzzles further away count too.
const FEW: usize = 20;
/// The bytes read for a puzzle, unless none is found in them: some 0.3 s from the CoreP4X's card
/// at 20 MHz (1 to 2 MB/s).
const BUDGET: usize = 400 * 1024;
/// The bytes read before giving up.
const LAST: usize = 4 * BUDGET;
/// The bytes of a step of rating held in memory at once, a record cut short among them.
const CHUNK: usize = 64 * 1024;
/// The rating points around the one wanted, wider while there are few puzzles.
const AROUND: [u16; 4] = [50, 150, 400, 3500];

impl<R: Read + Seek> Puzzles<R> {
    pub fn open(file: R) -> Result<Puzzles<R>, Error> {
        let mut file = Source::new(file)?;
        if &file.array::<8>()? != MAGIC {
            return Err(Error::Foreign);
        }
        let version = file.u16()?;
        if version != VERSION {
            return Err(Error::Version(version));
        }
        let count = file.u32()?;
        let source = file.u16()?;
        let source = file.bytes("their source", source.into(), usize::from(u16::MAX))?;
        let fence = (0..=STEPS)
            .map(|_| file.u32())
            .collect::<Result<Vec<u32>, _>>()?;
        if !fence.is_sorted() {
            return Err(Error::Fence);
        }
        let themes = (0..STEPS)
            .map(|_| file.u64())
            .collect::<Result<Vec<u64>, _>>()?;
        let end = fence.last().copied().unwrap_or_default();
        let records = file.section(end.into(), 1)?;
        if u64::from(count) * SHORTEST > records {
            return Err(Error::Count(count));
        }
        Ok(Puzzles {
            count,
            source: String::from_utf8_lossy(&source).into_owned(),
            fence,
            themes,
            data: file.at(),
            file,
        })
    }

    pub fn len(&self) -> u32 {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Where the puzzles come from.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The puzzle of a [`Request`], as [`Puzzles::pick`] picks it.
    pub fn answer(&mut self, mut request: Request) -> Result<Option<Puzzle>, Error> {
        let seen = |id: &[u8]| request.seen.iter().any(|seen| seen.as_bytes() == id);
        self.pick(&request.wanted, &request.board, &seen, &mut request.random)
    }

    /// The puzzle wanted that takes the fewest pieces to set up from `board`, among some
    /// thousands taken around its rating; not one of those `seen` (by id) while there are
    /// others. The steps of rating are read in an order `random` gives, as many as a player waits
    /// for. `None` when there is none in them.
    pub fn pick(
        &mut self,
        wanted: &Wanted,
        board: &Board,
        seen: &dyn Fn(&[u8]) -> bool,
        random: &mut Xorshift64,
    ) -> Result<Option<Puzzle>, Error> {
        let mut read = Vec::new();
        // The closest: seen last, the pieces to handle; its record.
        let mut best: Option<((bool, u32), Vec<u8>)> = None;
        let mut candidates = 0;
        let mut bytes_read = 0;
        let mut chunk = Vec::new();
        for around in AROUND {
            let low = step(wanted.rating.saturating_sub(around));
            let high = step(wanted.rating.saturating_add(around));
            let mut steps: Vec<usize> = (low..=high)
                .filter(|s| !read.contains(s))
                .filter(|&s| self.extent(s).is_some_and(|(from, to)| from < to))
                .filter(|&s| {
                    let themes = self.themes.get(s).copied().unwrap_or_default();
                    wanted.themes == 0 || themes & wanted.themes != 0
                })
                .collect();
            while !steps.is_empty()
                && candidates < ENOUGH
                && bytes_read < if candidates == 0 { LAST } else { BUDGET }
            {
                let drawn = random.draw() % steps.len() as u64;
                let step = steps.swap_remove(usize::try_from(drawn).unwrap_or_default());
                read.push(step);
                bytes_read += self.each_record(step, &mut chunk, |bytes| {
                    let Some(raw) = Raw::new(bytes) else {
                        return;
                    };
                    if (wanted.themes != 0 && raw.themes() & wanted.themes == 0)
                        || wanted.pieces.is_some_and(|most| raw.count() > most)
                    {
                        return;
                    }
                    let Some(after) = raw.puzzle_board() else {
                        return;
                    };
                    candidates += 1;
                    let place = (seen(raw.id()), handled(board, &after));
                    if best.as_ref().is_none_or(|(b, _)| place < *b) {
                        best = Some((place, bytes.to_vec()));
                    }
                })?;
            }
            if candidates >= FEW {
                break;
            }
        }
        Ok(best.and_then(|(_, bytes)| Raw::new(&bytes)?.puzzle()))
    }

    /// Where the records of a step start and end.
    fn extent(&self, step: usize) -> Option<(u32, u32)> {
        Some((*self.fence.get(step)?, *self.fence.get(step + 1)?))
    }

    /// Shows `each` the records of a step, up to [`LAST`] bytes of them: how many bytes were
    /// read. `chunk` is where they are read, [`CHUNK`] at a time.
    fn each_record(
        &mut self,
        step: usize,
        chunk: &mut Vec<u8>,
        mut each: impl FnMut(&[u8]),
    ) -> Result<usize, Error> {
        let (from, to) = self.extent(step).ok_or(Error::Fence)?;
        self.file.seek(self.data + u64::from(from))?;
        let size = ((to - from) as usize).min(LAST);
        let mut left = size;
        chunk.clear();
        while left > 0 {
            // What a record cut short left is at the front.
            let held = chunk.len();
            let more = left.min(CHUNK - held);
            chunk.resize(held + more, 0);
            self.file.read(chunk.split_at_mut(held).1)?;
            left -= more;
            let mut rest = chunk.as_slice();
            while let Some((&length, after)) = rest.split_first() {
                let Some((bytes, next)) = after.split_at_checked(usize::from(length)) else {
                    break;
                };
                each(bytes);
                rest = next;
            }
            let shown = chunk.len() - rest.len();
            chunk.drain(..shown);
        }
        Ok(size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::uci::UciMove;
    use std::io::Cursor;

    /// Lichess's: id, position, moves, rating, themes.
    const SOME: [(&str, &str, &str, u16, &str); 5] = [
        (
            "00008",
            "r6k/pp2r2p/4Rp1Q/3p4/8/1N1P2R1/PqP2bPP/7K b - - 0 24",
            "f2g3 e6e7 b2b1 b3c1 b1c1 h6c1",
            1866,
            "crushing hangingPiece long middlegame",
        ),
        (
            "0000D",
            "5rk1/1p3ppp/pq3b2/8/8/1P1Q1N2/P4PPP/3R2K1 w - - 2 27",
            "d3d6 f8d8 d6d8 f6d8",
            1460,
            "advantage endgame short",
        ),
        (
            "0000H",
            "r4rk1/pp3ppp/8/2bqp2b/3N4/P2Bn2P/1PPN1P2/R1BQ1RK1 w - - 1 15",
            "d1h5 d5g2",
            916,
            "mate mateIn1 middlegame oneMove",
        ),
        (
            "CC65K",
            "R7/6P1/4r2P/1k6/8/8/p4PP1/6K1 b - - 7 44",
            "a2a1q a8a1 e6e1 a1e1",
            1510,
            "advancedPawn endgame promotion",
        ),
        // Castling, castling rights and en passant (made for the test).
        (
            "castl",
            "r3k2r/ppp1qppp/8/3pP3/8/8/PPP2PPP/R3K2R w KQkq d6 0 12",
            "e1g1 e8c8 e5e6 e7e6",
            1500,
            "opening",
        ),
    ];

    fn file() -> Puzzles<Cursor<Vec<u8>>> {
        let mut builder = Builder::new();
        for (id, fen, moves, rating, names) in SOME {
            builder
                .add(id, fen, moves, rating, themes(names.split(' ')))
                .unwrap_or_else(|| panic!("{id}"));
        }
        let mut bytes = Vec::new();
        builder.write("Lichess", &mut bytes).expect("written");
        Puzzles::open(Cursor::new(bytes)).expect("opened")
    }

    fn pick(wanted: Wanted, board: &Board) -> Option<Puzzle> {
        file()
            .pick(&wanted, board, &|_| false, &mut Xorshift64::new(7))
            .expect("read")
    }

    #[test]
    fn puzzles_are_read_back() {
        assert_eq!((file().len(), file().source()), (5, "Lichess"));
        for (id, fen, moves, rating, names) in SOME {
            let start = femtochess_test_support::position(fen);
            // The one whose position is on the board already.
            let mut after = start.clone();
            let first = moves.split(' ').next().expect("a move");
            let first = first.parse::<UciMove>().expect("uci");
            after.play_unchecked(first.to_move(&start).expect("legal"));
            let wanted = Wanted {
                rating,
                ..Wanted::default()
            };
            let puzzle = pick(wanted, after.board()).expect("a puzzle");
            assert_eq!((puzzle.id.as_str(), puzzle.rating), (id, rating));
            assert_eq!(puzzle.start, start);
            assert_eq!(puzzle.themes, themes(names.split(' ')));
            assert_eq!(puzzle.moves.len(), moves.split(' ').count());
        }
    }

    /// En passant, the opponent's own first move: the pawn taken goes.
    #[test]
    fn en_passant_first() {
        let mut builder = Builder::new();
        let fen = "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2";
        assert!(builder.add("epepe", fen, "e5d6 e8d7", 1000, 0).is_some());
        // Not what a puzzle is: one move, an illegal one, an id of another length.
        assert!(builder.add("short", fen, "e5d6", 1000, 0).is_none());
        assert!(builder.add("wrong", fen, "e5d6 e8e6", 1000, 0).is_none());
        assert!(builder.add("id", fen, "e5d6 e8d7", 1000, 0).is_none());
        assert_eq!(builder.len(), 1);
    }

    /// Theme and pieces are kept to, the rating as far as there are puzzles; a puzzle seen comes
    /// only when there is no other.
    #[test]
    fn the_puzzle_wanted() {
        let wanted = |rating, names: &str, pieces| Wanted {
            rating,
            themes: themes(names.split(' ')),
            pieces,
        };
        let id = |w| pick(w, &Board::new()).map(|p| p.id);
        assert_eq!(id(wanted(1500, "mateIn1", None)).as_deref(), Some("0000H"));
        assert_eq!(id(wanted(600, "promotion", None)).as_deref(), Some("CC65K"));
        assert_eq!(id(wanted(1500, "", Some(9))).as_deref(), Some("CC65K"));
        assert_eq!(id(wanted(1500, "zugzwang", None)), None);

        let any = Wanted {
            rating: 1500,
            ..Wanted::default()
        };
        let first = pick(any, &Board::new()).expect("a puzzle").id;
        let seen = |id: &[u8]| id == first.as_bytes();
        let other = file()
            .pick(&any, &Board::new(), &seen, &mut Xorshift64::new(7))
            .expect("read")
            .expect("a puzzle");
        assert_ne!(other.id, first);
        let all = file().pick(&any, &Board::new(), &|_| true, &mut Xorshift64::new(7));
        assert!(all.expect("read").is_some());
    }

    #[test]
    fn pieces_handled() {
        let start = Board::new();
        let mut e4 = start.clone();
        let pawn = e4.remove_piece_at(Square::E2).expect("a pawn");
        assert_eq!(handled(&start, &e4), 1, "taken off");
        assert_eq!(handled(&e4, &start), 1, "put back");
        e4.set_piece_at(Square::E4, pawn);
        assert_eq!(handled(&start, &e4), 1, "moved");
        assert_eq!(handled(&start, &Board::empty()), 32);
    }

    #[test]
    fn another_file_is_refused() {
        assert!(Puzzles::open(Cursor::new(b"FCOTREE\0".to_vec())).is_err());
        let mut bytes = Vec::new();
        let mut builder = Builder::new();
        let (id, fen, moves, rating, _) = SOME[0];
        builder.add(id, fen, moves, rating, 0).expect("added");
        builder.write("", &mut bytes).expect("written");
        bytes.pop();
        assert!(Puzzles::open(Cursor::new(bytes)).is_err());
    }

    /// The five puzzles written, and where the fence starts: after the magic number, the version,
    /// the count, and the source with its length.
    fn written() -> (Vec<u8>, usize) {
        let mut builder = Builder::new();
        for (id, fen, moves, rating, _) in SOME {
            builder.add(id, fen, moves, rating, 0).expect("added");
        }
        let mut bytes = Vec::new();
        builder.write("Lichess", &mut bytes).expect("written");
        (bytes, 8 + 2 + 4 + 2 + 7)
    }

    #[test]
    fn a_header_that_claims_too_much() {
        let (good, fence) = written();
        let with = |at: usize, field: &[u8]| {
            let mut bytes = good.clone();
            bytes[at..at + field.len()].copy_from_slice(field);
            Puzzles::open(Cursor::new(bytes))
        };
        let most = u32::MAX.to_le_bytes();
        let last = fence + STEPS * 4;
        assert!(matches!(
            with(last, &most),
            Err(Error::Read(femtochess_bounded::Error::CutShort))
        ));
        assert!(matches!(with(fence + 4, &most), Err(Error::Fence)));
        assert!(with(14, &[0xff; 2]).is_err(), "the source's length");
        assert!(matches!(with(10, &most), Err(Error::Count(u32::MAX))));
    }

    /// A step longer than what is read at once: every record of it is seen, whole, those across
    /// two reads too.
    #[test]
    fn a_long_step_is_read_in_parts() {
        let (id, fen, moves, rating, _) = SOME[1];
        let mut builder = Builder::new();
        for n in 0..4000 {
            let id = format!("{n:05}");
            builder.add(&id, fen, moves, rating, 0).expect("added");
        }
        builder.add(id, fen, moves, rating, 0).expect("added");
        let mut bytes = Vec::new();
        builder.write("", &mut bytes).expect("written");
        assert!(bytes.len() > 2 * CHUNK);
        let mut puzzles = Puzzles::open(Cursor::new(bytes)).expect("opened");
        let wanted = Wanted {
            rating,
            ..Wanted::default()
        };
        let ids = std::cell::RefCell::new(std::collections::BTreeSet::new());
        let seen = |id: &[u8]| !ids.borrow_mut().insert(id.to_vec());
        let picked = puzzles.pick(&wanted, &Board::new(), &seen, &mut Xorshift64::new(7));
        assert!(picked.expect("read").is_some());
        assert_eq!(ids.borrow().len(), 4001);
    }
}
