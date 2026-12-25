//! The opening tree: from each position of the openings, the moves players played, with each
//! move's wins, draws and losses for the player who made it, by rating band, and its players'
//! mean rating: "what 1500 players play here, and how it goes for them".
//!
//! Built from PGN games by the simulator's `femtochess-otree` tool ([`Builder`], exact in two
//! passes with a [`Sketch`]), read on the
//! card a position at a time ([`Tree`]): with a fence of the index in memory (a key every
//! [`STRIDE`] positions), a position takes two reads, one in the index and one in the moves.
//!
//! The file (`.otree`), little-endian:
//! - header: `FCOTREE\0`, version (u16), bands (their count, u8, then each one's lowest rating,
//!   u16), plies counted (u16), fewest games of a move (u32), games counted (u64), positions
//!   (u32), source (its length, u16, then UTF-8);
//! - fence: the key of every [`STRIDE`]-th position of the index (u64);
//! - index: each position's Polyglot key (u64) and the offset of its moves (u32), by key;
//! - moves: for each position, their count (varint), then for each move, the most played
//!   first, its Polyglot encoding (u16), its players' mean rating (u16), the bands where it was
//!   played (u16, a bit per band), and in each of them its wins, draws and losses (varints).

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::io::{Read, Seek, Write};

use femtochess_bounded::{Bytes, Source};
use femtochess_polyglot as polyglot;
use shakmaty::{Chess, Color, Move, Position};

/// Where the tree is on the card.
pub const PATH: &str = "books/tree/lichess.otree";

const MAGIC: &[u8; 8] = b"FCOTREE\0";

/// The format's version.
pub const VERSION: u16 = 1;

/// Positions of the index between two keys of the fence.
pub const STRIDE: usize = 256;

/// Bytes of an index entry: a key and an offset.
const ENTRY: usize = 12;

/// The most rating bands: a move's are the bits of a u16.
const MOST_BANDS: usize = 16;
/// The most bytes of a position's moves: their count, then for 256 of them, more than any position
/// has, the encoding, rating and bands, and three numbers of up to five bytes in each band.
const LONGEST: usize = 5 + 256 * (6 + MOST_BANDS * 3 * 5);

/// The rating bands of the trees built here, those of Lichess's opening explorer: each from
/// its value to the next.
pub const BANDS: [u16; 9] = [0, 1000, 1200, 1400, 1600, 1800, 2000, 2200, 2500];

/// A move's games, for the player who made it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Results {
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
}

impl Results {
    pub fn games(&self) -> u64 {
        u64::from(self.wins) + u64::from(self.draws) + u64::from(self.losses)
    }

    fn add(&mut self, other: Results) {
        self.wins = self.wins.saturating_add(other.wins);
        self.draws = self.draws.saturating_add(other.draws);
        self.losses = self.losses.saturating_add(other.losses);
    }
}

/// A move of the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeMove {
    pub mv: Move,
    /// Its players' mean rating.
    pub mean_rating: u16,
    /// Its games in each band of the tree.
    pub bands: Vec<Results>,
}

impl TreeMove {
    /// Its games in all bands.
    pub fn total(&self) -> Results {
        let mut total = Results::default();
        for r in &self.bands {
            total.add(*r);
        }
        total
    }
}

/// What a tree holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    /// Each band's lowest rating.
    pub bands: Vec<u16>,
    /// Moves counted from the start of each game.
    pub plies: u16,
    /// Moves played fewer times were left out.
    pub min_games: u32,
    /// Games counted.
    pub games: u64,
    /// Positions in the tree.
    pub positions: u32,
    /// Where the games came from.
    pub source: String,
}

impl Header {
    /// The band of `rating`.
    pub fn band(&self, rating: u32) -> usize {
        band_of(&self.bands, rating)
    }

    /// Band `i`'s ratings: its lowest, and its highest (none for the last).
    pub fn band_range(&self, i: usize) -> (u16, Option<u16>) {
        (
            self.bands.get(i).copied().unwrap_or(0),
            self.bands.get(i + 1).map(|b| b - 1),
        )
    }
}

fn band_of(bands: &[u16], rating: u32) -> usize {
    bands
        .iter()
        .rposition(|&b| u32::from(b) <= rating)
        .unwrap_or(0)
}

/// Why a file is not a tree this build reads, or could not be written as one.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("opening tree: {0}")]
    Read(#[from] femtochess_bounded::Error),
    #[error("not an opening tree")]
    Foreign,
    #[error("opening tree of version {0}, this one reads {VERSION}")]
    Version(u16),
    /// None, too many, or not from the lowest to the highest.
    #[error("opening tree: its rating bands")]
    Bands,
    /// A position's moves end before they start, or beyond the file.
    #[error("opening tree: its offsets")]
    Offsets,
    /// Too many games for the format's offsets.
    #[error("opening tree: over 4 GB of moves")]
    TooManyMoves,
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Read(e.into())
    }
}

impl Error {
    /// Whether the card has no tree.
    pub fn is_missing(&self) -> bool {
        matches!(self, Error::Read(e) if e.is_missing())
    }
}

fn put_varint(out: &mut Vec<u8>, mut value: u32) {
    while value >= 0x80 {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// A tree on any seekable source: the card's file.
pub struct Tree<R> {
    source: Source<R>,
    header: Header,
    fence: Vec<u64>,
    index_start: u64,
    data_start: u64,
    data_len: u64,
}

impl<R> std::fmt::Debug for Tree<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tree")
            .field("header", &self.header)
            .finish_non_exhaustive()
    }
}

impl<R: Read + Seek> Tree<R> {
    /// Reads the header and the fence of the index.
    pub fn open(source: R) -> Result<Tree<R>, Error> {
        let mut source = Source::new(source)?;
        if &source.array::<8>()? != MAGIC {
            return Err(Error::Foreign);
        }
        let version = source.u16()?;
        if version != VERSION {
            return Err(Error::Version(version));
        }
        let count = usize::from(source.u8()?);
        if !(1..=MOST_BANDS).contains(&count) {
            return Err(Error::Bands);
        }
        let bands = (0..count)
            .map(|_| source.u16())
            .collect::<Result<Vec<u16>, _>>()?;
        if !bands.is_sorted_by(|a, b| a < b) {
            return Err(Error::Bands);
        }
        let plies = source.u16()?;
        let min_games = source.u32()?;
        let games = source.u64()?;
        let positions = source.u32()?;
        let name = source.u16()?;
        let name = source.bytes("its source", name.into(), usize::from(u16::MAX))?;
        // The index is there before the fence, 1/384 of it, is read into memory.
        let index = source.section(positions.into(), ENTRY as u64)?;
        let keys = u64::from(positions).div_ceil(STRIDE as u64);
        let fence = source.bytes("its fence", source.section(keys, 8)?, usize::MAX)?;
        let index_start = source.at();
        source.skip(index)?;
        Ok(Tree {
            header: Header {
                bands,
                plies,
                min_games,
                games,
                positions,
                source: String::from_utf8_lossy(&name).into_owned(),
            },
            fence: fence
                .as_chunks::<8>()
                .0
                .iter()
                .map(|k| u64::from_le_bytes(*k))
                .collect(),
            index_start,
            data_start: source.at(),
            data_len: source.left(),
            source,
        })
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    /// The moves played from `position`, the most played first; none if it is not in the tree.
    pub fn moves(&mut self, position: &Chess) -> Result<Vec<TreeMove>, Error> {
        let Some(bytes) = self.find(polyglot::key(position))? else {
            return Ok(Vec::new());
        };
        let mut bytes = Bytes::new(&bytes);
        let count = bytes.varint()?;
        let mut moves = Vec::new();
        for _ in 0..count {
            let raw = bytes.u16()?;
            let mean_rating = bytes.u16()?;
            let present = bytes.u16()?;
            let mut bands = vec![Results::default(); self.header.bands.len()];
            for (i, results) in bands.iter_mut().enumerate() {
                if present & (1 << i) != 0 {
                    *results = Results {
                        wins: bytes.varint()?,
                        draws: bytes.varint()?,
                        losses: bytes.varint()?,
                    };
                }
            }
            // Not legal here: another position with the same key.
            if let Some(mv) = polyglot::decode(raw, position) {
                moves.push(TreeMove {
                    mv,
                    mean_rating,
                    bands,
                });
            }
        }
        Ok(moves)
    }

    /// The bytes of the moves of the position with `key`, if it is in the tree.
    fn find(&mut self, key: u64) -> Result<Option<Vec<u8>>, Error> {
        let block = self.fence.partition_point(|&k| k <= key);
        if block == 0 {
            return Ok(None);
        }
        let first = (block as u64 - 1) * STRIDE as u64;
        // The block's entries, and the next block's first for the end of the last one.
        let count = (u64::from(self.header.positions) - first).min(STRIDE as u64 + 1);
        self.source.seek(self.index_start + first * ENTRY as u64)?;
        let bytes = self.source.bytes(
            "a block of its index",
            count * ENTRY as u64,
            (STRIDE + 1) * ENTRY,
        )?;
        let mut entries = Vec::with_capacity(STRIDE + 1);
        for entry in bytes.as_chunks::<ENTRY>().0 {
            let mut entry = Bytes::new(entry);
            entries.push((entry.u64()?, u64::from(entry.u32()?)));
        }
        let block = &entries[..entries.len().min(STRIDE)];
        let Ok(i) = block.binary_search_by_key(&key, |e| e.0) else {
            return Ok(None);
        };
        let start = entries[i].1;
        let end = entries.get(i + 1).map_or(self.data_len, |e| e.1);
        if start > end || end > self.data_len {
            return Err(Error::Offsets);
        }
        self.source.seek(self.data_start + start)?;
        let moves = self
            .source
            .bytes("a position's moves", end - start, LONGEST)?;
        Ok(Some(moves))
    }
}

/// Hashes a Polyglot key and a move: the key is random already.
#[derive(Default)]
struct KeyHasher(u64);

impl KeyHasher {
    fn mix(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl Hasher for KeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.mix(u64::from(b));
        }
    }

    fn write_u16(&mut self, n: u16) {
        self.mix(u64::from(n));
    }

    fn write_u64(&mut self, n: u64) {
        self.mix(n);
    }
}

#[derive(Clone, Default)]
struct Counts {
    bands: [Results; BANDS.len()],
    rating_sum: u64,
}

impl Counts {
    fn games(&self) -> u64 {
        self.bands.iter().map(Results::games).sum()
    }
}

/// Plays the first `plies` moves of a game, as long as they are legal, showing `each` every
/// position and the move played from it.
fn walk(moves: &[Move], plies: u16, mut each: impl FnMut(&Chess, Move)) {
    let mut position = Chess::default();
    for &m in moves.iter().take(usize::from(plies)) {
        if !position.is_legal(m) {
            break;
        }
        each(&position, m);
        position.play_unchecked(m);
    }
}

fn splitmix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

const SKETCH_ROWS: usize = 4;

/// A first pass over the games, in fixed room: how often each move was played, never less
/// than the truth (a count-min sketch, conservative update). A second pass then counts in full
/// only the moves it says may have been played often enough ([`Builder::exact`]).
pub struct Sketch {
    plies: u16,
    counters: Vec<u16>,
    width_bits: u32,
}

impl std::fmt::Debug for Sketch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sketch")
            .field("plies", &self.plies)
            .field("counters", &self.counters.len())
            .finish_non_exhaustive()
    }
}

impl Sketch {
    /// A sketch of about `bytes` (at most), for the first `plies` moves of each game.
    pub fn new(plies: u16, bytes: usize) -> Sketch {
        let per_row = (bytes / 2 / SKETCH_ROWS).max(64);
        let width_bits = usize::BITS - 1 - per_row.leading_zeros();
        Sketch {
            plies,
            counters: vec![0; SKETCH_ROWS << width_bits],
            width_bits,
        }
    }

    fn slots(&self, key: u64, raw: u16) -> [usize; SKETCH_ROWS] {
        let seed = key ^ u64::from(raw).wrapping_mul(0x2545_f491_4f6c_dd1d);
        std::array::from_fn(|row| {
            let h = splitmix(seed ^ (row as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
            (row << self.width_bits) | (h >> (64 - self.width_bits)) as usize
        })
    }

    fn add(&mut self, key: u64, raw: u16) {
        let slots = self.slots(key, raw);
        let least = slots.iter().map(|&s| self.counters[s]).min().unwrap_or(0);
        if least == u16::MAX {
            return;
        }
        // Conservative update: only the counters at the least grow.
        for s in slots {
            if self.counters[s] == least {
                self.counters[s] = least + 1;
            }
        }
    }

    /// How often the move from the position with `key` was played: no less, sometimes more.
    pub fn estimate(&self, key: u64, raw: u16) -> u16 {
        self.slots(key, raw)
            .iter()
            .map(|&s| self.counters[s])
            .min()
            .unwrap_or(0)
    }

    /// One game's moves from the starting position (its first `plies` are counted).
    pub fn add_game(&mut self, moves: &[Move]) {
        walk(moves, self.plies, |position, m| {
            self.add(polyglot::key(position), polyglot::encode(m));
        });
    }
}

/// What [`Builder::write`] wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Written {
    pub positions: usize,
    pub moves: usize,
    pub bytes: usize,
}

/// Counts the moves of games, then writes the tree. In one pass ([`Builder::new`]) its room is
/// bounded: past `max_entries` moves (a position and a move each), the least played are
/// dropped, so that moves played that rarely may be counted short ([`Builder::dropped`]). In a
/// second pass after a [`Sketch`] ([`Builder::exact`]), it counts only the moves that may be
/// kept, and every count is exact.
pub struct Builder {
    plies: u16,
    max_entries: usize,
    counts: HashMap<(u64, u16), Counts, BuildHasherDefault<KeyHasher>>,
    games: u64,
    dropped: u64,
    /// The first pass, and the fewest games of a move worth counting.
    sketch: Option<(Sketch, u32)>,
}

impl std::fmt::Debug for Builder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Builder")
            .field("plies", &self.plies)
            .field("games", &self.games)
            .field("entries", &self.counts.len())
            .finish_non_exhaustive()
    }
}

impl Builder {
    /// A tree of the first `plies` moves of each game, holding about `max_entries` moves at
    /// most while it counts.
    pub fn new(plies: u16, max_entries: usize) -> Builder {
        Builder {
            plies,
            max_entries: max_entries.max(16),
            counts: HashMap::default(),
            games: 0,
            dropped: 0,
            sketch: None,
        }
    }

    /// The second pass after `sketch`, over the same games: only the moves it says were played
    /// `min_games` times or more are counted, in full.
    pub fn exact(sketch: Sketch, min_games: u32) -> Builder {
        Builder {
            plies: sketch.plies,
            max_entries: usize::MAX,
            counts: HashMap::default(),
            games: 0,
            dropped: 0,
            sketch: Some((sketch, min_games)),
        }
    }

    /// One game: its moves from the starting position (its first `plies` are counted), its
    /// players' ratings, and its winner (none: a draw).
    pub fn add_game(&mut self, moves: &[Move], white: u32, black: u32, winner: Option<Color>) {
        let (counts, sketch) = (&mut self.counts, &self.sketch);
        walk(moves, self.plies, |position, m| {
            let entry = (polyglot::key(position), polyglot::encode(m));
            if let Some((sketch, min_games)) = sketch
                && u32::from(sketch.estimate(entry.0, entry.1)) < *min_games
            {
                return;
            }
            let mover = position.turn();
            let rating = mover.fold_wb(white, black);
            let one = match winner {
                None => Results {
                    draws: 1,
                    ..Results::default()
                },
                Some(w) if w == mover => Results {
                    wins: 1,
                    ..Results::default()
                },
                Some(_) => Results {
                    losses: 1,
                    ..Results::default()
                },
            };
            let counts = counts.entry(entry).or_default();
            counts.bands[band_of(&BANDS, rating)].add(one);
            counts.rating_sum += u64::from(rating);
        });
        self.games += 1;
        if self.counts.len() > self.max_entries {
            self.prune();
        }
    }

    /// Games counted.
    pub fn games(&self) -> u64 {
        self.games
    }

    /// The most games of a move dropped for room: moves played that many times or fewer may
    /// be counted short. 0: every move counted.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Drops the moves played least, until half the room is free.
    fn prune(&mut self) {
        let mut histogram = [0usize; 65];
        for c in self.counts.values() {
            histogram[c.games().min(64) as usize] += 1;
        }
        let target = self.counts.len() / 2;
        let (mut dropped, mut floor) = (0, 0);
        for (games, n) in histogram.iter().enumerate().skip(1) {
            dropped += n;
            floor = games as u64;
            if dropped >= target {
                break;
            }
        }
        self.counts.retain(|_, c| c.games() > floor);
        self.dropped = self.dropped.max(floor);
    }

    /// Writes the tree: the moves played at least `min_games` times. `source` says where the
    /// games came from.
    pub fn write(
        self,
        out: &mut impl Write,
        min_games: u32,
        source: &str,
    ) -> Result<Written, Error> {
        let mut kept: Vec<((u64, u16), Counts)> = self
            .counts
            .into_iter()
            .filter(|(_, c)| c.games() >= u64::from(min_games.max(1)))
            .collect();
        kept.sort_unstable_by(|(a, ca), (b, cb)| {
            a.0.cmp(&b.0)
                .then(cb.games().cmp(&ca.games()))
                .then(a.1.cmp(&b.1))
        });
        let mut index = Vec::new();
        let mut data = Vec::new();
        for group in kept.chunk_by(|a, b| a.0.0 == b.0.0) {
            let offset = u32::try_from(data.len()).map_err(|_| Error::TooManyMoves)?;
            index.push((group[0].0.0, offset));
            put_varint(&mut data, group.len() as u32);
            for ((_, raw), counts) in group {
                let mean = counts.rating_sum / counts.games().max(1);
                data.extend(raw.to_le_bytes());
                data.extend(u16::try_from(mean).unwrap_or(u16::MAX).to_le_bytes());
                let present = (0..BANDS.len())
                    .filter(|&i| counts.bands[i].games() > 0)
                    .fold(0u16, |mask, i| mask | 1 << i);
                data.extend(present.to_le_bytes());
                for results in counts.bands.iter().filter(|r| r.games() > 0) {
                    put_varint(&mut data, results.wins);
                    put_varint(&mut data, results.draws);
                    put_varint(&mut data, results.losses);
                }
            }
        }
        let positions = u32::try_from(index.len()).map_err(|_| Error::TooManyMoves)?;
        let mut name: String = source.chars().take(1000).collect();
        while name.len() > usize::from(u16::MAX) {
            name.pop();
        }
        let mut head = Vec::new();
        head.extend(MAGIC);
        head.extend(VERSION.to_le_bytes());
        head.push(BANDS.len() as u8);
        for band in BANDS {
            head.extend(band.to_le_bytes());
        }
        head.extend(self.plies.to_le_bytes());
        head.extend(min_games.to_le_bytes());
        head.extend(self.games.to_le_bytes());
        head.extend(positions.to_le_bytes());
        head.extend((name.len() as u16).to_le_bytes());
        head.extend(name.as_bytes());
        for chunk in index.chunks(STRIDE) {
            head.extend(chunk[0].0.to_le_bytes());
        }
        for (key, offset) in &index {
            head.extend(key.to_le_bytes());
            head.extend(offset.to_le_bytes());
        }
        out.write_all(&head)?;
        out.write_all(&data)?;
        Ok(Written {
            positions: index.len(),
            moves: kept.len(),
            bytes: head.len() + data.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::san::{San, SanPlus};
    use std::io::Cursor;

    /// The moves of a game in SAN, from the start.
    fn moves(sans: &str) -> Vec<Move> {
        let mut position = Chess::default();
        sans.split_whitespace()
            .map(|s| {
                let m = s
                    .parse::<San>()
                    .expect("SAN")
                    .to_move(&position)
                    .expect("legal");
                position.play_unchecked(m);
                m
            })
            .collect()
    }

    fn after(sans: &str) -> Chess {
        let mut position = Chess::default();
        for m in moves(sans) {
            position.play_unchecked(m);
        }
        position
    }

    fn san(position: &Chess, m: Move) -> String {
        SanPlus::from_move(position.clone(), m).to_string()
    }

    fn tree(builder: Builder, min_games: u32) -> Tree<Cursor<Vec<u8>>> {
        let mut file = Vec::new();
        let written = builder
            .write(&mut file, min_games, "tests")
            .expect("written");
        assert_eq!(written.bytes, file.len());
        Tree::open(Cursor::new(file)).expect("a tree")
    }

    /// Each move's games by band, for the player who made it, and their mean rating.
    #[test]
    fn counts_moves_by_band_and_result() {
        let mut builder = Builder::new(4, 1000);
        builder.add_game(&moves("e4 e5 Nf3 Nc6 Bb5"), 1500, 1450, Some(Color::White));
        builder.add_game(&moves("e4 c5"), 1550, 2100, Some(Color::Black));
        builder.add_game(&moves("e4 e5"), 900, 950, None);
        builder.add_game(&moves("d4 d5"), 1500, 1500, None);
        let mut tree = tree(builder, 1);
        let header = tree.header().clone();
        assert_eq!(
            (header.games, header.plies, header.source.as_str()),
            (4, 4, "tests")
        );
        let start = Chess::default();
        let first = tree.moves(&start).expect("read");
        assert_eq!(first.len(), 2);
        // The most played first.
        assert_eq!(san(&start, first[0].mv), "e4");
        let e4 = &first[0];
        assert_eq!(
            e4.total(),
            Results {
                wins: 1,
                draws: 1,
                losses: 1
            }
        );
        assert_eq!(
            e4.bands[header.band(1500)],
            Results {
                wins: 1,
                draws: 0,
                losses: 1
            }
        );
        assert_eq!(e4.bands[header.band(900)].draws, 1);
        assert_eq!(e4.mean_rating, (1500 + 1550 + 900) / 3);
        // Black's results after 1.e4: e5 lost once and drew once.
        let position = after("e4");
        let replies = tree.moves(&position).expect("read");
        let e5 = replies
            .iter()
            .find(|m| san(&position, m.mv) == "e5")
            .expect("e5");
        assert_eq!(
            e5.total(),
            Results {
                wins: 0,
                draws: 1,
                losses: 1
            }
        );
        assert_eq!(e5.mean_rating, u16::midpoint(1450, 950));
        // Bb5 is the fifth move: not counted. 1.c4 was never played.
        assert!(
            tree.moves(&after("e4 e5 Nf3 Nc6"))
                .expect("read")
                .is_empty()
        );
        assert!(tree.moves(&after("c4")).expect("read").is_empty());
        assert_eq!(header.band_range(header.band(1500)), (1400, Some(1599)));
        assert_eq!(header.band_range(header.band(2600)), (2500, None));
    }

    /// A position reached by two move orders is one position.
    #[test]
    fn transpositions_meet() {
        let mut builder = Builder::new(4, 1000);
        builder.add_game(&moves("Nf3 Nf6 d4 e6"), 1500, 1500, None);
        builder.add_game(&moves("d4 Nf6 Nf3 e6"), 1500, 1500, None);
        let mut tree = tree(builder, 1);
        let position = after("Nf3 Nf6 d4");
        let replies = tree.moves(&position).expect("read");
        assert_eq!(replies.len(), 1);
        assert_eq!(replies[0].total().games(), 2);
    }

    #[test]
    fn rare_moves_are_left_out() {
        let mut builder = Builder::new(2, 1000);
        for _ in 0..3 {
            builder.add_game(&moves("e4 e5"), 1500, 1500, None);
        }
        builder.add_game(&moves("e4 c5"), 1500, 1500, None);
        builder.add_game(&moves("d4 d5"), 1500, 1500, None);
        let mut tree = tree(builder, 2);
        let first = tree.moves(&Chess::default()).expect("read");
        assert_eq!(first.len(), 1, "1.d4 once only");
        let replies = tree.moves(&after("e4")).expect("read");
        assert_eq!(replies.len(), 1, "1...c5 once only");
        assert_eq!(tree.header().positions, 2);
    }

    /// More positions than a block of the fence: each one is found.
    #[test]
    fn many_positions_through_the_fence() {
        let mut builder = Builder::new(3, 1_000_000);
        let start = Chess::default();
        let mut games = Vec::new();
        for m1 in start.legal_moves() {
            let mut p1 = start.clone();
            p1.play_unchecked(m1);
            for m2 in p1.legal_moves() {
                let mut p2 = p1.clone();
                p2.play_unchecked(m2);
                games.push((p2.clone(), vec![m1, m2, p2.legal_moves()[0]]));
            }
        }
        for (_, game) in &games {
            builder.add_game(game, 1500, 1500, None);
        }
        let mut tree = tree(builder, 1);
        assert!(tree.header().positions as usize > STRIDE);
        for (position, game) in &games {
            let found = tree.moves(position).expect("read");
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].mv, game[2]);
        }
        assert_eq!(tree.moves(&start).expect("read").len(), 20);
    }

    /// Room is bounded: the moves played most stay, the rarest go.
    #[test]
    fn room_is_bounded() {
        let mut builder = Builder::new(2, 40);
        let start = Chess::default();
        let mut i = 0;
        for m1 in start.legal_moves() {
            let mut p1 = start.clone();
            p1.play_unchecked(m1);
            for m2 in p1.legal_moves() {
                builder.add_game(&[m1, m2], 1500, 1500, None);
                if i % 3 == 0 {
                    builder.add_game(&moves("e4 e5"), 1500, 1500, None);
                }
                i += 1;
            }
        }
        assert!(builder.dropped() > 0);
        let mut tree = tree(builder, 1);
        let first = tree.moves(&start).expect("read");
        assert_eq!(san(&start, first[0].mv), "e4");
        assert!(first[0].total().games() >= 134, "{:?}", first[0]);
    }

    /// The sketch never counts a move short, and in ample room counts it right.
    #[test]
    fn the_sketch_never_counts_short() {
        let games = [
            "e4 e5 Nf3",
            "e4 e5 Nf3",
            "e4 c5 Nf3",
            "d4 d5 c4",
            "e4 e5 Bc4",
        ];
        let mut tight = Sketch::new(3, 256);
        let mut ample = Sketch::new(3, 1 << 20);
        for game in games {
            tight.add_game(&moves(game));
            ample.add_game(&moves(game));
        }
        let start = Chess::default();
        let e4 = (polyglot::key(&start), polyglot::encode(moves("e4")[0]));
        let after_e4 = after("e4");
        let c5 = (
            polyglot::key(&after_e4),
            polyglot::encode(moves("e4 c5")[1]),
        );
        assert_eq!(ample.estimate(e4.0, e4.1), 4);
        assert_eq!(ample.estimate(c5.0, c5.1), 1);
        assert!(tight.estimate(e4.0, e4.1) >= 4);
        assert!(tight.estimate(c5.0, c5.1) >= 1);
    }

    /// Two passes in little room write the same tree as one pass in ample room.
    #[test]
    fn two_passes_are_exact() {
        let start = Chess::default();
        let mut games = Vec::new();
        for m1 in start.legal_moves() {
            let mut p1 = start.clone();
            p1.play_unchecked(m1);
            for m2 in p1.legal_moves().into_iter().take(5) {
                games.push(vec![m1, m2]);
            }
        }
        for _ in 0..7 {
            games.push(moves("e4 e5"));
            games.push(moves("d4 Nf6"));
        }
        let tree = |builder: Builder| {
            let mut file = Vec::new();
            builder.write(&mut file, 3, "tests").expect("written");
            file
        };
        let mut one = Builder::new(2, usize::MAX);
        let mut sketch = Sketch::new(2, 512);
        for game in &games {
            one.add_game(game, 1500, 1500, None);
            sketch.add_game(game);
        }
        let mut two = Builder::exact(sketch, 3);
        for game in &games {
            two.add_game(game, 1500, 1500, None);
        }
        assert!(
            two.counts.len() < one.counts.len(),
            "only the moves that may be kept"
        );
        assert_eq!(tree(one), tree(two));
    }

    #[test]
    fn other_files_are_refused() {
        assert!(Tree::open(Cursor::new(b"not a tree, a text file".to_vec())).is_err());
        let mut file = Vec::new();
        Builder::new(2, 100)
            .write(&mut file, 1, "")
            .expect("written");
        file[8] = 2;
        assert!(Tree::open(Cursor::new(file.clone())).is_err(), "version 2");
        file[8] = 1;
        let empty = Tree::open(Cursor::new(file)).expect("an empty tree");
        assert_eq!(empty.header().positions, 0);
    }

    /// A small tree, whose header's fields are then at: the bands' count at 10, the bands to 29,
    /// the plies 29, the fewest games 31, the games 35, the positions 43, the name's length 47,
    /// the name 49, the fence 54, the index 62.
    fn small() -> Vec<u8> {
        let mut file = Vec::new();
        let mut builder = Builder::new(2, 100);
        builder.add_game(&moves("e4 e5"), 1500, 1500, None);
        builder.write(&mut file, 1, "tests").expect("written");
        file
    }

    fn first_moves(file: Vec<u8>) -> Result<Vec<TreeMove>, Error> {
        Tree::open(Cursor::new(file))?.moves(&Chess::default())
    }

    #[test]
    fn a_header_that_claims_too_much() {
        assert_eq!(first_moves(small()).expect("a tree").len(), 1);
        for (at, what) in [(43, "positions"), (47, "the source's length")] {
            let mut file = small();
            file[at..at + 2].fill(0xff);
            let opened = Tree::open(Cursor::new(file));
            assert!(
                matches!(
                    opened,
                    Err(Error::Read(femtochess_bounded::Error::CutShort))
                ),
                "{what}"
            );
        }
        // Read into memory up to its last byte, the fence of 2^32 positions would take 134 MB.
        let mut file = small();
        file[43..47].fill(0xff);
        assert!(Tree::open(Cursor::new(file)).is_err());
    }

    #[test]
    fn bands_out_of_order() {
        let mut file = small();
        // The second band at 0, as the first: the first would end at -1.
        file[13..15].fill(0);
        assert!(matches!(first_moves(file), Err(Error::Bands)));
        for count in [0, 17, 255] {
            let mut file = small();
            file[10] = count;
            assert!(matches!(first_moves(file), Err(Error::Bands)), "{count}");
        }
    }

    #[test]
    fn a_position_whose_moves_are_not_there() {
        // Both positions' offsets beyond the file: neither has moves.
        let mut file = small();
        for entry in [62, 74] {
            file[entry + 8..entry + 12].fill(0xff);
        }
        assert!(matches!(first_moves(file), Err(Error::Offsets)));
        // More bytes than a position's moves take.
        let mut file = small();
        for entry in [62, 74] {
            file[entry + 8..entry + 12].fill(0);
        }
        file.resize(200_000, 0);
        file[74 + 8..74 + 12].copy_from_slice(&100_000u32.to_le_bytes());
        assert!(matches!(
            first_moves(file),
            Err(Error::Read(femtochess_bounded::Error::TooLong { .. }))
        ));
    }
}
