//! Polyglot opening books, read straight from the file.
//!
//! A book is a sequence of 16-byte big-endian entries — key (u64), move (u16), weight (u16),
//! learn (u32) — sorted by the position's Polyglot Zobrist key. A lookup bisects the file, so
//! a book of any size costs no memory (on the board it stays on the SD card).

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex, PoisonError};

use femtochess_polyglot::{BookPlay, Selection, decode, encode, key};
use femtochess_random::Xorshift64;
use log::warn;
use shakmaty::{Chess, Move, Position};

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

/// A book on any seekable source.
#[derive(Debug)]
pub struct Book<R> {
    source: R,
    entries: u64,
    play: BookPlay,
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
            play: BookPlay::default(),
        })
    }

    /// Only the engine's choice changes. The explorer still sees all legal moves.
    pub fn configure(&mut self, play: BookPlay) {
        self.play = play;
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

    /// A book move for this turn. Counting from the position also covers a takeback, a
    /// transposition into the book and a resumed game without keeping a second move counter.
    pub fn pick(&mut self, position: &Chess, random: u64) -> io::Result<Option<Move>> {
        if self
            .play
            .moves
            .is_some_and(|last| position.fullmoves().get() > u32::from(last.get()))
        {
            return Ok(None);
        }
        let mut moves = self.moves(position)?;
        let minimum = u64::from(self.play.minimum.percent());
        if minimum > 0 || self.play.selection == Selection::Highest {
            // Count duplicates together, but retain file order for reproducible draws.
            // Even the largest legal sum is bounded by MOST times u16::MAX.
            let mut weights = std::collections::BTreeMap::<u16, u64>::new();
            for &(m, w) in &moves {
                *weights.entry(encode(m)).or_default() += u64::from(w);
            }
            let weight = |m| weights.get(&encode(m)).copied().unwrap_or_default();
            if minimum > 0 {
                let total: u64 = weights.values().sum();
                moves.retain(|&(m, _)| total > 0 && weight(m) * 100 >= minimum * total);
            }
            if self.play.selection == Selection::Highest {
                // max_by_key keeps the last maximum. Reverse to prefer the first on disk.
                return Ok(moves
                    .iter()
                    .rev()
                    .max_by_key(|(m, _)| weight(*m))
                    .map(|&(m, _)| m));
            }
        }
        if moves.is_empty() {
            return Ok(None);
        }
        let total: u64 = moves.iter().map(|&(_, w)| u64::from(w)).sum();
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
    chance: Xorshift64,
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
            chance: Xorshift64::new(seed),
        }
    }
}

impl<E, R: Read + Seek> WithBook<E, R> {
    /// The book's move in `position`, drawn by its weights; none out of the book (or when it
    /// cannot be read: the engine plays).
    fn book_move(&mut self, position: &Chess) -> Option<Move> {
        let random = self.chance.draw();
        // A book is only read: whole even after a panic.
        let mut book = self.book.lock().unwrap_or_else(PoisonError::into_inner);
        book.as_mut()?
            .pick(position, random)
            .inspect_err(|e| warn!("the opening book is not read, the engine plays: {e}"))
            .unwrap_or_default()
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

    fn take_up(
        &mut self,
        history: &[Chess],
        side: shakmaty::Color,
        limits: &Limits,
    ) -> Result<(), EngineError> {
        self.engine.take_up(history, side, limits)
    }

    fn idle(&mut self) -> Option<std::time::Duration> {
        self.engine.idle()
    }

    fn open_panel(
        &mut self,
        position: &Chess,
    ) -> Result<Box<dyn crate::panel::Panel>, crate::panel::Failure> {
        self.engine.open_panel(position)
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
    use femtochess_test_support::position;
    use shakmaty::uci::UciMove;
    use shakmaty::{Position, Role, Square};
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
        let castle = position("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
        let promo = position("8/2P5/8/8/8/8/k7/4K3 w - - 0 1");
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
    fn shares_use_the_original_legal_weights_and_only_limit_play() {
        let start = Chess::default();
        let mut b = book(&mut [
            entry(&start, "e2e4", 60),
            entry(&start, "d2d4", 30),
            entry(&start, "c2c4", 10),
            Entry {
                raw_move: 0,
                ..entry(&start, "g1f3", u16::MAX)
            },
        ]);
        let moves = b.moves(&start).expect("legal entries");
        assert_eq!(moves.len(), 3);
        let draw = |book: &mut Book<_>, seed| book.pick(&start, seed).expect("readable book");
        for random in 0..100 {
            let i = match random {
                0..60 => 0,
                60..90 => 1,
                _ => 2,
            };
            assert_eq!(draw(&mut b, random), Some(moves[i].0));
        }
        let mut chance = Xorshift64::new(342);
        let mut counts = [0; 3];
        for _ in 0..1000 {
            let m = draw(&mut b, chance.draw()).expect("a book move");
            let index = moves
                .iter()
                .position(|&(candidate, _)| candidate == m)
                .expect("a legal entry");
            counts[index] += 1;
        }
        assert_eq!(counts, [591, 308, 101]);
        let mut play = BookPlay {
            minimum: 20.try_into().expect("a percentage"),
            ..BookPlay::default()
        };
        b.configure(play);
        for random in 0..180 {
            let i = usize::from(random % 90 >= 60);
            assert_eq!(draw(&mut b, random), Some(moves[i].0));
        }
        play.minimum = 30.try_into().expect("a percentage");
        b.configure(play);
        assert_eq!(draw(&mut b, 60), Some(moves[1].0));
        play.selection = Selection::Highest;
        b.configure(play);
        assert_eq!(draw(&mut b, 60), Some(moves[0].0));
        play.minimum = 61.try_into().expect("a percentage");
        b.configure(play);
        assert_eq!(draw(&mut b, 0), None);
        assert_eq!(b.moves(&start).expect("all legal entries"), moves);
    }

    #[test]
    fn duplicate_entries_count_together_for_selection_without_changing_the_default_draw() {
        let start = Chess::default();
        let mut b = book(&mut [
            entry(&start, "e2e4", 28),
            entry(&start, "d2d4", 45),
            entry(&start, "e2e4", 27),
        ]);
        let moves = b.moves(&start).expect("a legal book");
        assert_eq!(
            b.pick(&start, 28).expect("the original draw"),
            Some(moves[1].0)
        );
        b.configure(BookPlay {
            selection: Selection::Highest,
            ..BookPlay::default()
        });
        assert_eq!(b.pick(&start, 28).expect("highest total"), Some(moves[0].0));
        b.configure(BookPlay {
            minimum: 55.try_into().expect("a percentage"),
            ..BookPlay::default()
        });
        assert_eq!(
            b.pick(&start, 28).expect("combined share"),
            Some(moves[0].0)
        );
    }

    #[test]
    fn tied_weights_favour_file_order_and_zeroes_have_no_positive_share() {
        let start = Chess::default();
        for weight in [0, 42] {
            let mut b = book(&mut [entry(&start, "g1f3", weight), entry(&start, "e2e4", weight)]);
            let moves = b.moves(&start).expect("two moves");
            let pick = |book: &mut Book<_>| book.pick(&start, 43).expect("readable book");
            assert_eq!(pick(&mut b), Some(moves[1].0));
            let mut play = BookPlay {
                selection: Selection::Highest,
                ..BookPlay::default()
            };
            b.configure(play);
            assert_eq!(pick(&mut b), Some(moves[0].0));
            play.minimum = 1.try_into().expect("a percentage");
            b.configure(play);
            assert_eq!(pick(&mut b), (weight > 0).then_some(moves[0].0));
        }
    }

    #[test]
    fn a_full_move_includes_black_and_taking_back_restores_the_book() {
        let start = Chess::default();
        let black = play(&["g1f3"]);
        let second = play(&["g1f3", "g8f6"]);
        let again = play(&["g1f3", "g8f6", "f3g1", "f6g8"]);
        assert_eq!(key(&start), key(&again));
        let mut b = book(&mut [
            entry(&start, "g1f3", 1),
            entry(&black, "g8f6", 1),
            entry(&second, "f3g1", 1),
        ]);
        b.configure(BookPlay {
            moves: std::num::NonZeroU8::new(1),
            ..BookPlay::default()
        });
        for (position, in_book) in [
            (&start, true),
            (&black, true),
            (&second, false),
            (&again, false),
            (&black, true),
        ] {
            assert_eq!(
                b.pick(position, 0).expect("a valid book").is_some(),
                in_book
            );
        }
        b.configure(BookPlay::default());
        assert!(b.pick(&again, 0).expect("a valid book").is_some());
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
