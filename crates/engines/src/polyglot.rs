//! Polyglot opening books, read straight from the file.
//!
//! A book is a sequence of 16-byte big-endian entries — key (u64), move (u16), weight (u16),
//! learn (u32) — sorted by the position's Polyglot Zobrist key. A lookup bisects the file, so
//! a book of any size costs no memory (on the board it stays on the SD card).

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex};

use shakmaty::zobrist::Zobrist64;
use shakmaty::{Chess, EnPassantMode, Move, Position, Role, Square};

use crate::{Engine, EngineError, Limits, SearchResult};

const ENTRY: u64 = 16;
/// The most entries read for a position: more than it has moves, even said several times.
const MOST: u64 = 1024;

/// One entry of a book.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub key: u64,
    pub raw_move: u16,
    pub weight: u16,
    pub learn: u32,
}

impl Entry {
    fn parse(bytes: &[u8; 16]) -> Entry {
        let [
            k0,
            k1,
            k2,
            k3,
            k4,
            k5,
            k6,
            k7,
            m0,
            m1,
            w0,
            w1,
            l0,
            l1,
            l2,
            l3,
        ] = *bytes;
        Entry {
            key: u64::from_be_bytes([k0, k1, k2, k3, k4, k5, k6, k7]),
            raw_move: u16::from_be_bytes([m0, m1]),
            weight: u16::from_be_bytes([w0, w1]),
            learn: u32::from_be_bytes([l0, l1, l2, l3]),
        }
    }

    /// The entry as stored in a book.
    pub fn to_bytes(self) -> [u8; 16] {
        let mut out = [0u8; 16];
        out[..8].copy_from_slice(&self.key.to_be_bytes());
        out[8..10].copy_from_slice(&self.raw_move.to_be_bytes());
        out[10..12].copy_from_slice(&self.weight.to_be_bytes());
        out[12..].copy_from_slice(&self.learn.to_be_bytes());
        out
    }
}

/// The Polyglot key of a position.
pub fn key(position: &Chess) -> u64 {
    // Polyglot hashes the en passant file when a pawn could take, legal or not.
    position
        .zobrist_hash::<Zobrist64>(EnPassantMode::PseudoLegal)
        .0
}

/// The Polyglot encoding of a move: to square, from square, promotion; castling is the king
/// taking its own rook.
pub fn encode(m: Move) -> u16 {
    let from = m.from().map_or(0, |s| s.to_u32() as u16);
    let to = m.to().to_u32() as u16;
    let promotion = match m.promotion() {
        Some(Role::Knight) => 1,
        Some(Role::Bishop) => 2,
        Some(Role::Rook) => 3,
        Some(Role::Queen) => 4,
        _ => 0,
    };
    to | (from << 6) | (promotion << 12)
}

/// The legal move a book entry stands for in `position`, if any.
pub fn decode(raw: u16, position: &Chess) -> Option<Move> {
    let to = Square::new(u32::from(raw & 63));
    let from = Square::new(u32::from((raw >> 6) & 63));
    let promotion = match (raw >> 12) & 7 {
        1 => Some(Role::Knight),
        2 => Some(Role::Bishop),
        3 => Some(Role::Rook),
        4 => Some(Role::Queen),
        _ => None,
    };
    // A castling move's destination in shakmaty is also its rook's square.
    position
        .legal_moves()
        .into_iter()
        .find(|m| m.from() == Some(from) && m.to() == to && m.promotion() == promotion)
}

/// A book on any seekable source.
#[derive(Debug)]
pub struct Book<R> {
    source: R,
    entries: u64,
}

impl<R: Read + Seek> Book<R> {
    pub fn new(mut source: R) -> io::Result<Book<R>> {
        let len = source.seek(SeekFrom::End(0))?;
        if len % ENTRY != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "not a Polyglot book: the size is not a multiple of 16",
            ));
        }
        Ok(Book {
            source,
            entries: len / ENTRY,
        })
    }

    /// Number of entries.
    pub fn len(&self) -> u64 {
        self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries == 0
    }

    fn entry(&mut self, index: u64) -> io::Result<Entry> {
        self.source.seek(SeekFrom::Start(index * ENTRY))?;
        let mut bytes = [0u8; 16];
        self.source.read_exact(&mut bytes)?;
        Ok(Entry::parse(&bytes))
    }

    /// The book's legal moves for `position`, with their weights.
    pub fn moves(&mut self, position: &Chess) -> io::Result<Vec<(Move, u16)>> {
        let key = key(position);
        let (mut low, mut high) = (0, self.entries);
        while low < high {
            let mid = low + (high - low) / 2;
            if self.entry(mid)?.key < key {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        let mut moves = Vec::new();
        for index in low..self.entries.min(low.saturating_add(MOST)) {
            let entry = self.entry(index)?;
            if entry.key != key {
                break;
            }
            if let Some(m) = decode(entry.raw_move, position) {
                moves.push((m, entry.weight));
            }
        }
        Ok(moves)
    }

    /// A book move picked with probability proportional to its weight; `random` is any number.
    pub fn pick(&mut self, position: &Chess, random: u64) -> io::Result<Option<Move>> {
        let moves = self.moves(position)?;
        let total: u64 = moves.iter().map(|&(_, w)| u64::from(w)).sum();
        if moves.is_empty() {
            return Ok(None);
        }
        if total == 0 {
            return Ok(Some(moves[(random % moves.len() as u64) as usize].0));
        }
        let mut target = random % total;
        for &(m, w) in &moves {
            if target < u64::from(w) {
                return Ok(Some(m));
            }
            target -= u64::from(w);
        }
        Ok(moves.last().map(|&(m, _)| m))
    }
}

/// The book a [`WithBook`] plays from, which its owner can change or remove between moves (the
/// engine itself runs on its own thread).
pub type SharedBook<R> = Arc<Mutex<Option<Book<R>>>>;

/// An engine that plays from a book while the position is in it.
#[derive(Debug)]
pub struct WithBook<E, R> {
    engine: E,
    book: SharedBook<R>,
    rng: u64,
}

impl<E, R> WithBook<E, R> {
    pub fn new(engine: E, book: Book<R>, seed: u64) -> WithBook<E, R> {
        WithBook::shared(engine, Arc::new(Mutex::new(Some(book))), seed)
    }

    /// With a book that can change: none, while the slot is empty.
    pub fn shared(engine: E, book: SharedBook<R>, seed: u64) -> WithBook<E, R> {
        WithBook {
            engine,
            book,
            rng: seed | 1,
        }
    }
}

impl<E, R: Read + Seek> WithBook<E, R> {
    /// The book's move in `position`, drawn by its weights; none out of the book (or when it
    /// cannot be read: the engine plays).
    fn book_move(&mut self, position: &Chess) -> Option<Move> {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        let mut book = self.book.lock().ok()?;
        book.as_mut()?.pick(position, self.rng).ok()?
    }
}

impl<E: Engine, R: Read + Seek + Send> Engine for WithBook<E, R> {
    fn name(&self) -> &str {
        self.engine.name()
    }

    fn set_option(&mut self, name: &str, value: &str) {
        self.engine.set_option(name, value);
    }

    fn new_game(&mut self) {
        self.engine.new_game();
    }

    fn idle(&mut self) -> Option<std::time::Duration> {
        self.engine.idle()
    }

    fn hurried_by(&mut self, hurry: &crate::StopFlag) -> bool {
        self.engine.hurried_by(hurry)
    }

    fn failure(&self) -> Option<EngineError> {
        self.engine.failure()
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        match self.book_move(position) {
            Some(best) => Some(SearchResult {
                best,
                ponder: None,
                score: None,
            }),
            None => self.engine.go(position, history, limits),
        }
    }

    /// As [`Engine::go`]: the book's move, which tells nothing, else the engine's search.
    fn go_reporting(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        report: &mut (dyn FnMut(crate::Analysis) + Send),
    ) -> Option<SearchResult> {
        match self.book_move(position) {
            Some(best) => Some(SearchResult {
                best,
                ponder: None,
                score: None,
            }),
            None => self.engine.go_reporting(position, history, limits, report),
        }
    }

    fn policy(
        &mut self,
        position: &Chess,
        history: &[Chess],
        rating: u32,
        opponent: u32,
        stop: &crate::StopFlag,
    ) -> Option<Vec<(Move, f32)>> {
        self.engine
            .policy(position, history, rating, opponent, stop)
    }

    /// The engine's own analysis: the book plays, it does not analyse.
    fn analyze(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        lines: usize,
        report: &mut (dyn FnMut(crate::Analysis) + Send),
    ) -> Option<SearchResult> {
        self.engine
            .analyze(position, history, limits, lines, report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::CastlingMode;
    use shakmaty::fen::Fen;
    use shakmaty::uci::UciMove;
    use std::io::Cursor;

    fn play(moves: &[&str]) -> Chess {
        let mut pos = Chess::default();
        for uci in moves {
            let m = uci
                .parse::<UciMove>()
                .expect("uci")
                .to_move(&pos)
                .expect("legal");
            pos.play_unchecked(m);
        }
        pos
    }

    #[test]
    fn keys_match_the_format_test_positions() {
        // From the Polyglot book format description.
        let cases: [(&[&str], u64); 9] = [
            (&[], 0x463b96181691fc9c),
            (&["e2e4"], 0x823c9b50fd114196),
            (&["e2e4", "d7d5"], 0x0756b94461c50fb0),
            (&["e2e4", "d7d5", "e4e5"], 0x662fafb965db29d4),
            (&["e2e4", "d7d5", "e4e5", "f7f5"], 0x22a48b5a8e47ff78),
            (
                &["e2e4", "d7d5", "e4e5", "f7f5", "e1e2"],
                0x652a607ca3f242c1,
            ),
            (
                &["e2e4", "d7d5", "e4e5", "f7f5", "e1e2", "e8f7"],
                0x00fdd303c946bdd9,
            ),
            (
                &["a2a4", "b7b5", "h2h4", "b5b4", "c2c4"],
                0x3c8123ea7b067637,
            ),
            (
                &["a2a4", "b7b5", "h2h4", "b5b4", "c2c4", "b4c3", "a1a3"],
                0x5c3f9b829b279560,
            ),
        ];
        for (moves, expected) in cases {
            assert_eq!(key(&play(moves)), expected, "after {moves:?}");
        }
    }

    fn book(entries: &mut [Entry]) -> Book<Cursor<Vec<u8>>> {
        entries.sort_by_key(|e| e.key);
        let bytes: Vec<u8> = entries.iter().flat_map(|e| e.to_bytes()).collect();
        Book::new(Cursor::new(bytes)).expect("a book")
    }

    fn entry(position: &Chess, uci: &str, weight: u16) -> Entry {
        let m = uci
            .parse::<UciMove>()
            .expect("uci")
            .to_move(position)
            .expect("legal");
        Entry {
            key: key(position),
            raw_move: encode(m),
            weight,
            learn: 0,
        }
    }

    #[test]
    fn finds_moves_castling_and_promotions_and_picks_by_weight() {
        let start = Chess::default();
        let castle: Chess = "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1"
            .parse::<Fen>()
            .expect("fen")
            .into_position(CastlingMode::Standard)
            .expect("legal");
        let promo: Chess = "8/2P5/8/8/8/8/k7/4K3 w - - 0 1"
            .parse::<Fen>()
            .expect("fen")
            .into_position(CastlingMode::Standard)
            .expect("legal");
        let mut entries = vec![
            entry(&start, "e2e4", 3),
            entry(&start, "d2d4", 1),
            entry(&play(&["e2e4"]), "c7c5", 1),
            entry(&castle, "e1g1", 1),
            entry(&promo, "c7c8n", 1),
        ];
        // Castling is stored as the king taking its rook.
        assert_eq!(entries[3].raw_move & 63, Square::H1.to_u32() as u16);
        let mut b = book(&mut entries);
        assert_eq!(b.len(), 5);

        let moves = b.moves(&start).expect("read");
        assert_eq!(moves.len(), 2);
        assert!(matches!(
            b.moves(&castle).expect("read")[0].0,
            Move::Castle { .. }
        ));
        assert_eq!(
            b.moves(&promo).expect("read")[0].0.promotion(),
            Some(Role::Knight)
        );
        assert!(b.moves(&play(&["g1f3"])).expect("read").is_empty());

        // Weights 3 and 1: e2e4 for picks 0-2, d2d4 for 3.
        let picks: Vec<String> = (0..4)
            .map(|r| {
                let m = b.pick(&start, r).expect("read").expect("a move");
                UciMove::from_standard(m).to_string()
            })
            .collect();
        let e4 = picks.iter().filter(|m| *m == "e2e4").count();
        assert_eq!((e4, picks.len() - e4), (3, 1));
    }

    #[test]
    fn the_book_can_change_between_moves() {
        /// Always a2a3, from the starting position.
        struct A3;
        impl Engine for A3 {
            fn name(&self) -> &'static str {
                "a3"
            }
            fn go(&mut self, pos: &Chess, _: &[Chess], _: &Limits) -> Option<SearchResult> {
                let best = "a2a3".parse::<UciMove>().ok()?.to_move(pos).ok()?;
                Some(SearchResult {
                    best,
                    ponder: None,
                    score: None,
                })
            }
        }
        let start = Chess::default();
        let slot: SharedBook<Cursor<Vec<u8>>> = Arc::new(Mutex::new(None));
        let mut engine = WithBook::shared(A3, slot.clone(), 7);
        let mut first = || {
            let result = engine.go(&start, &[], &Limits::default()).expect("a move");
            UciMove::from_standard(result.best).to_string()
        };
        assert_eq!(first(), "a2a3", "no book yet");
        *slot.lock().expect("lock") = Some(book(&mut [entry(&start, "e2e4", 1)]));
        assert_eq!(first(), "e2e4");
        *slot.lock().expect("lock") = Some(Book::new(Cursor::new(Vec::new())).expect("empty"));
        assert_eq!(first(), "a2a3", "PicoChess's empty file: no book");
    }

    /// A book of one position said over and over is not read to its end.
    #[test]
    fn a_position_said_without_end() {
        let start = Chess::default();
        let moves = book(&mut vec![entry(&start, "e2e4", 1); 5000]).moves(&start);
        assert_eq!(moves.expect("read").len() as u64, MOST);
    }

    #[test]
    fn a_file_of_the_wrong_size_is_not_a_book() {
        assert!(Book::new(Cursor::new(vec![0u8; 17])).is_err());
    }
}
