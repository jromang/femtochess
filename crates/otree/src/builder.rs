//! Making the tree from games: for the PC's tools and the tests, never the boards' (the `builder`
//! feature).

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::io::Write;

use femtochess_polyglot as polyglot;
use shakmaty::{Chess, Color, Move, Position};

use super::{BANDS, Error, MAGIC, Results, STRIDE, VERSION, band_of};

fn put_varint(out: &mut Vec<u8>, mut value: u32) {
    while value >= 0x80 {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    let [last, ..] = value.to_le_bytes();
    out.push(last);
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
            // The highest bits, as many as a row's index has.
            let column = usize::try_from(h >> (64 - self.width_bits)).unwrap_or_default();
            (row << self.width_bits) | column
        })
    }

    fn add(&mut self, key: u64, raw: u16) {
        let least = self.estimate(key, raw);
        if least == u16::MAX {
            return;
        }
        // Conservative update: only the counters at the least grow.
        for slot in self.slots(key, raw) {
            if let Some(counter) = self.counters.get_mut(slot).filter(|n| **n == least) {
                *counter = least + 1;
            }
        }
    }

    /// How often the move from the position with `key` was played: no less, sometimes more.
    pub fn estimate(&self, key: u64, raw: u16) -> u16 {
        self.slots(key, raw)
            .iter()
            .filter_map(|&slot| self.counters.get(slot).copied())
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
    /// How many moves it holds.
    #[cfg(test)]
    pub(crate) fn held(&self) -> usize {
        self.counts.len()
    }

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
            if let Some(band) = counts.bands.get_mut(band_of(&BANDS, rating)) {
                band.add(one);
            }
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
            let games = usize::try_from(c.games()).unwrap_or(usize::MAX);
            if let Some(moves) = histogram.get_mut(games.min(64)) {
                *moves += 1;
            }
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
        let small = |size: usize| u32::try_from(size).map_err(|_| Error::TooManyMoves);
        for group in kept.chunk_by(|a, b| a.0.0 == b.0.0) {
            let Some(((key, _), _)) = group.first() else {
                continue;
            };
            index.push((*key, small(data.len())?));
            put_varint(&mut data, small(group.len())?);
            for ((_, raw), counts) in group {
                let mean = counts.rating_sum / counts.games().max(1);
                data.extend(raw.to_le_bytes());
                data.extend(u16::try_from(mean).unwrap_or(u16::MAX).to_le_bytes());
                let bands = counts.bands.iter().enumerate();
                let present = bands
                    .filter(|(_, results)| results.games() > 0)
                    .fold(0u16, |mask, (i, _)| mask | 1 << i);
                data.extend(present.to_le_bytes());
                for results in counts.bands.iter().filter(|r| r.games() > 0) {
                    put_varint(&mut data, results.wins);
                    put_varint(&mut data, results.draws);
                    put_varint(&mut data, results.losses);
                }
            }
        }
        let positions = small(index.len())?;
        // A character takes four bytes at most.
        let name: String = source.chars().take(1000).collect();
        let named = u16::try_from(name.len()).unwrap_or(u16::MAX);
        let mut head = Vec::new();
        head.extend(MAGIC);
        head.extend(VERSION.to_le_bytes());
        head.push(u8::try_from(BANDS.len()).map_err(|_| Error::Bands)?);
        for band in BANDS {
            head.extend(band.to_le_bytes());
        }
        head.extend(self.plies.to_le_bytes());
        head.extend(min_games.to_le_bytes());
        head.extend(self.games.to_le_bytes());
        head.extend(positions.to_le_bytes());
        head.extend(named.to_le_bytes());
        head.extend(name.as_bytes());
        for (key, _) in index.iter().step_by(STRIDE) {
            head.extend(key.to_le_bytes());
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
