//! Gaia as FemtoChess's strong opponent: Jean-François Romang and David Rabel's engine
//! (github.com/jromang/gaiachess, GPL-3.0-or-later), in the same process as the rest, at full
//! strength. The human-like opponent is Maia's job; Gaia's openings vary with FemtoChess's
//! Polyglot book, as the other engines'.
//!
//! Its network is GaiaNet P4-B, the one sized for the board ([`NETWORK`]), on the PC as on the
//! board. Gaia keeps its network and its stop flag process-wide: one Gaia at a time.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use femtochess_engines::uci::InfoReader;
use femtochess_engines::{Analysis, Engine, Limits, SearchResult};
use gaiachess::movegen::generate_legal_moves;
use gaiachess::position::Position as GaiaPosition;
use gaiachess::threads::{STOP, ThreadPool};
use gaiachess::timeman::SearchLimits;
use gaiachess::types::{ArrayBuf, MAX_MOVES, Move as GaiaMove};
use shakmaty::fen::Fen;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, EnPassantMode, Position};

/// Where the network is on the card: GaiaNet P4-B, the network sized for the board (3.2 MB).
pub const NETWORK: &str = "engines/gaia/gaianet-p4b-n800.bin";
/// The transposition table, in MB.
const HASH_MB: usize = 16;

/// Whether the file at `path` is a network Gaia can load: a P4-B network's size, and its
/// footer's architecture. Only 16 bytes are read; the weights' checksum is checked when they
/// are loaded ([`Gaia::new`]).
pub fn is_network(path: &Path) -> bool {
    use gaiachess::net::integrity::{ARCH_HASH, FOOTER_SIZE, MAGIC};
    use gaiachess::net::network::NNUE_FILE_SIZE;
    use std::io::{Read, Seek, SeekFrom};

    let read = || -> std::io::Result<Option<[u8; FOOTER_SIZE]>> {
        let mut file = std::fs::File::open(path)?;
        if file.metadata()?.len() != (NNUE_FILE_SIZE + FOOTER_SIZE) as u64 {
            return Ok(None);
        }
        let mut footer = [0u8; FOOTER_SIZE];
        file.seek(SeekFrom::End(-(FOOTER_SIZE as i64)))?;
        file.read_exact(&mut footer)?;
        Ok(Some(footer))
    };
    // `[arch_hash: u32][content_hash: u64][magic: u32]`, little-endian.
    let word = |bytes: &[u8]| bytes.try_into().map(u32::from_le_bytes).ok();
    match read() {
        Ok(Some(footer)) => {
            word(&footer[..4]) == Some(ARCH_HASH) && word(&footer[FOOTER_SIZE - 4..]) == Some(MAGIC)
        }
        _ => false,
    }
}

/// Gaia, playing the side to move at full strength.
pub struct Gaia {
    pool: ThreadPool,
}

impl std::fmt::Debug for Gaia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gaia").finish_non_exhaustive()
    }
}

impl Gaia {
    /// Gaia with the network at `network`, a P4-B network (checked by its footer: another
    /// architecture's file is refused). The network is read once in the process, before anything
    /// else of Gaia's is built.
    pub fn new(network: &Path) -> Result<Gaia, String> {
        let path = network.to_str().ok_or("the network's path is not UTF-8")?;
        gaiachess::init_cpu_dispatch();
        if !gaiachess::net::network::is_loaded_from(path) {
            gaiachess::net::network::load_from_file(path)?;
        }
        // Full strength, whatever was set before in the process.
        gaiachess::skill::set(gaiachess::skill::FULL_STRENGTH, 0);
        // Its protocol lines (`info`, `bestmove`) are not wanted: the move comes back from the
        // search itself. Without a sink they are dropped.
        gaiachess::out::set_sink(None);
        Ok(Gaia {
            pool: ThreadPool::new(1, HASH_MB),
        })
    }
}

/// The game in Gaia's terms: its first position, then its moves, so that Gaia sees the
/// repetitions; the position alone if `history` does not lead to it.
fn gaia_position(position: &Chess, history: &[Chess]) -> Option<GaiaPosition> {
    let fen = |p: &Chess| Fen::from_position(p, EnPassantMode::Legal).to_string();
    let game = history.last().is_some_and(|last| last == position);
    let Some(first) = history.first().filter(|_| game) else {
        return GaiaPosition::from_fen(&fen(position)).ok();
    };
    let mut gaia = GaiaPosition::from_fen(&fen(first)).ok()?;
    for pair in history.windows(2) {
        let m = pair[0].legal_moves().into_iter().find(|&m| {
            let mut after = pair[0].clone();
            after.play_unchecked(m);
            after == pair[1]
        })?;
        let uci = UciMove::from_standard(m).to_string();
        gaia.make_move(gaia_move(&gaia, &uci)?);
        gaia.rebase_history();
    }
    Some(gaia)
}

/// Gaia's legal move written `uci`.
fn gaia_move(position: &GaiaPosition, uci: &str) -> Option<GaiaMove> {
    let mut moves = ArrayBuf::<GaiaMove, MAX_MOVES>::new();
    let count = generate_legal_moves(position, &mut moves);
    (0..count).map(|i| moves[i]).find(|m| m.to_uci() == uci)
}

/// FemtoChess's limits in Gaia's terms.
fn search_limits(position: &Chess, limits: &Limits) -> SearchLimits {
    let ms = |d: Duration| d.as_millis() as u64;
    if limits.infinite {
        return SearchLimits {
            infinite: true,
            ..SearchLimits::default()
        };
    }
    let mut gaia = SearchLimits {
        depth: limits.depth.map(|d| d as i32),
        nodes: limits.nodes,
        movetime: limits.movetime.map(ms),
        ..SearchLimits::default()
    };
    if let Some(clock) = limits.clock {
        let own = match position.turn() {
            Color::White => clock.white,
            Color::Black => clock.black,
        };
        gaia.time = Some(ms(own));
        gaia.inc = ms(clock.increment);
        gaia.movestogo = clock.moves_to_go.map(u64::from);
    }
    if gaia.depth.is_none()
        && gaia.nodes.is_none()
        && gaia.movetime.is_none()
        && gaia.time.is_none()
    {
        // Nothing to go by: a few seconds, as a player would take.
        gaia.movetime = Some(3000);
    }
    gaia
}

impl Engine for Gaia {
    fn name(&self) -> &str {
        "Gaia"
    }

    /// Gaia's own lines, as it goes deeper: its protocol's `info` lines, read as it writes them.
    fn analyze(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        lines: usize,
        report: &mut dyn FnMut(Analysis),
    ) -> Option<SearchResult> {
        let gaia = gaia_position(position, history)?;
        let gaia_limits = search_limits(position, limits);
        let (tx, rx) = mpsc::channel::<String>();
        gaiachess::out::set_sink(Some(Box::new(move |line: &str| {
            let _ = tx.send(line.to_string());
        })));
        self.pool.multi_pv = lines.max(1);
        let pool = &mut self.pool;
        let (best, ponder) = std::thread::scope(|scope| {
            let search = scope.spawn(|| pool.start_search(&gaia, gaia_limits));
            let mut seen = InfoReader::default();
            let mut read = |text: String| {
                if let Some(analysis) = seen.read(&text, position) {
                    report(analysis.clone());
                }
            };
            loop {
                if limits.stop.is_stopped() {
                    STOP.store(true, Ordering::Relaxed);
                }
                match rx.recv_timeout(Duration::from_millis(5)) {
                    Ok(text) => read(text),
                    Err(_) if search.is_finished() => break,
                    Err(_) => {}
                }
            }
            while let Ok(text) = rx.try_recv() {
                read(text);
            }
            search
                .join()
                .unwrap_or_else(|e| std::panic::resume_unwind(e))
        });
        gaiachess::out::set_sink(None);
        self.pool.multi_pv = 1;
        let to_move = |m: GaiaMove| {
            UciMove::from_ascii(m.to_uci().as_bytes())
                .ok()?
                .to_move(position)
                .ok()
        };
        let best = to_move(best)?;
        let after = position.clone().play(best).ok();
        let ponder = after.zip(ponder).and_then(|(p, m)| {
            UciMove::from_ascii(m.to_uci().as_bytes())
                .ok()?
                .to_move(&p)
                .ok()
        });
        Some(SearchResult {
            best,
            ponder,
            score: None,
        })
    }

    /// None: Gaia plays at full strength.
    fn set_option(&mut self, _name: &str, _value: &str) {}

    fn new_game(&mut self) {
        self.pool.clear();
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        let gaia = gaia_position(position, history)?;
        let gaia_limits = search_limits(position, limits);
        // The search blocks; a watcher turns FemtoChess's stop into Gaia's.
        let done = AtomicBool::new(false);
        let (best, _ponder) = std::thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    if limits.stop.is_stopped() {
                        STOP.store(true, Ordering::Relaxed);
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            });
            let result = self.pool.start_search(&gaia, gaia_limits);
            done.store(true, Ordering::Relaxed);
            result
        });
        let best = UciMove::from_ascii(best.to_uci().as_bytes())
            .ok()?
            .to_move(position)
            .ok()?;
        Some(SearchResult {
            best,
            ponder: None,
            score: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game with every kind of move FemtoChess and Gaia must agree on: castling, en passant,
    /// a promotion.
    #[test]
    fn the_game_is_the_same_on_gaias_side() {
        let moves = [
            "e2e4", "d7d5", "e4e5", "f7f5", "e5f6", "g8f6", "g1f3", "e7e6", "f1e2", "f8e7", "e1g1",
            "e8g8", "d2d4", "b8c6", "b1c3", "a7a5", "c1f4", "a5a4", "b2b4", "a4b3", "a2a4", "b3b2",
            "e2d3", "b2a1q",
        ];
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        for uci in moves {
            let m = UciMove::from_ascii(uci.as_bytes())
                .expect("UCI")
                .to_move(&position)
                .unwrap_or_else(|e| panic!("{uci}: {e}"));
            position.play_unchecked(m);
            history.push(position.clone());
            let gaia = gaia_position(&position, &history).expect("Gaia's position");
            let ours = Fen::from_position(&position, EnPassantMode::Legal).to_string();
            assert_eq!(gaia.to_fen(), ours, "after {uci}");
        }
        // A position alone, when the history does not lead to it.
        let alone = gaia_position(&position, &history[..3]).expect("the position alone");
        assert_eq!(
            alone.to_fen(),
            Fen::from_position(&position, EnPassantMode::Legal).to_string()
        );
    }

    /// A P4-B network is told by its size and its footer; another network, a file cut short or
    /// none is not one.
    #[test]
    fn a_network_is_told_by_its_size_and_footer() {
        use gaiachess::net::integrity::{ARCH_HASH, FOOTER_SIZE, MAGIC};
        use gaiachess::net::network::NNUE_FILE_SIZE;

        let dir = std::env::temp_dir().join(format!("femtochess-gaia-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let file = |name: &str, size: usize, arch: u32| {
            let mut bytes = vec![0u8; size];
            let end = size - FOOTER_SIZE;
            bytes[end..end + 4].copy_from_slice(&arch.to_le_bytes());
            bytes[size - 4..].copy_from_slice(&MAGIC.to_le_bytes());
            let path = dir.join(name);
            std::fs::write(&path, bytes).expect("written");
            path
        };
        let size = NNUE_FILE_SIZE + FOOTER_SIZE;
        assert!(is_network(&file("p4b.bin", size, ARCH_HASH)));
        assert!(!is_network(&file("other.bin", size, ARCH_HASH ^ 1)));
        assert!(!is_network(&file("short.bin", size - 1, ARCH_HASH)));
        assert!(!is_network(&dir.join("none.bin")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
