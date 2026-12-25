//! Gaia as FemtoChess's strong opponent: Jean-François Romang and David Rabel's engine
//! (github.com/jromang/gaiachess, GPL-3.0-or-later), in the same process as the rest, at full
//! strength. The human-like opponent is Maia's job; Gaia's openings vary with FemtoChess's
//! Polyglot book, as the other engines'.
//!
//! Its network is GaiaNet P4-B, the one sized for the board ([`NETWORK`]), on the PC as on the
//! board. Gaia keeps its network and its stop flag process-wide: one Gaia at a time.
//!
//! Its threads, for a board that sizes them:
//! - **the caller's**: [`Gaia::new`] builds Gaia's per-thread data on the stack, and every search
//!   runs there too (one search thread, no worker of gaiachess's): a large stack, see
//!   [`STACK`];
//! - **a helper** for each search, started by the search with [`HELPER_STACK`]: it turns
//!   FemtoChess's stop into Gaia's and, in an analysis, reads Gaia's lines and reports them;
//! - **gaiachess's reporter** (`uci-currline`), started by [`Gaia::new`] with 64 KB of stack
//!   (`embedded`): it waits for the whole of Gaia's life and is only woken by UCI's
//!   `UCI_ShowCurrLine`, which FemtoChess never sets.
//!
//! The last two are started by std from the caller's thread without a board's say: a board
//! that places the caller's stack (the ESP32-P4's PSRAM, its second core) has them inherit
//! its settings.
//!
//! Its network's kernels are gaiachess's plain Rust, unless a board installs its own through
//! [`kernels`] (#83: the ESP32-P4's PIE), which give the same integers to the bit.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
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
pub const NETWORK: &str = "engines/gaia/gaianet-p4b-n3200.bin";
/// Default size of the transposition table, in MiB.
pub const HASH_MB: usize = 8;

static HASH_LIMIT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

/// Set the device's memory budget once, before creating any search pool.
/// Keep the same size across games so the allocator can reuse the block.
pub fn limit_hash(mib: usize) {
    HASH_LIMIT
        .set(mib.clamp(1, HASH_MB))
        .expect("set Gaia hash budget once");
}

/// The stack Gaia's work needs on the caller's thread, with a margin: [`Gaia::new`] (its
/// per-thread data built on the stack) and its searches. Measured on the PC (x86-64) with the
/// firmware's optimisation (`opt-level = "s"`, fat LTO, gaiachess at 3), whose stack frames are
/// those of the firmware's RV32 code within a few per cent (the search's 4.9 KB a ply on both):
/// [`Gaia::new`] 375 KB; a search about 220 KB, then 4.9 KB a ply, 230 to 320 KB at depths 18 to
/// 22; an analysis 180 to 200 KB at depth 18. The deepest a search may go (128 plies) would take
/// about 735 KB. The PC's own builds differ: its release build 353 KB for [`Gaia::new`], a debug
/// build 842 KB, and 1 MB for a search to depth 8.
pub const STACK: usize = 768 * 1024;

/// The stack of the helper each search starts: it watches FemtoChess's stop and, in an
/// analysis, reads Gaia's lines and reports them. Measured on the PC: 2.2 KB with the firmware's
/// optimisation, 15 KB in a debug build.
pub const HELPER_STACK: usize = 32 * 1024;

/// How often the helper looks at FemtoChess's stop: well within the 50 ms an engine has to stop.
const WATCH: Duration = Duration::from_millis(5);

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

pub mod kernels;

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
        // Under `embedded`, the pool allocates its table once, after its thread's data
        // (gaiachess #501): one PSRAM block of the table's size, beside Maia on the board.
        Ok(Gaia {
            pool: ThreadPool::new(1, *HASH_LIMIT.get_or_init(|| HASH_MB)),
        })
    }

    /// A search of the position `fen` to `depth`, Gaia's table and histories cleared first: its
    /// best move (UCI) and its nodes. The same position, depth and network give the same
    /// nodes, whatever the kernels (a board's check of its own, [`kernels`]).
    pub fn nodes_to_depth(&mut self, fen: &str, depth: u32) -> Option<(String, u64)> {
        self.search_stats(
            fen,
            SearchLimits {
                depth: Some(i32::try_from(depth).ok()?),
                ..SearchLimits::default()
            },
        )
    }

    fn search_stats(&mut self, fen: &str, limits: SearchLimits) -> Option<(String, u64)> {
        let position = GaiaPosition::from_fen(fen).ok()?;
        self.pool.clear();
        let (best, _ponder) = self.pool.start_search(&position, limits);
        let nodes = self.pool.threads.first()?.nodes;
        Some((best.to_uci(), nodes))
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
    fn name(&self) -> &'static str {
        "Gaia"
    }

    /// Gaia's own lines, as it goes deeper: its protocol's `info` lines, read as it writes them.
    /// The search runs on the caller's thread; its helper reads the lines and reports them.
    fn analyze(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        lines: usize,
        report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        let gaia = gaia_position(position, history)?;
        let gaia_limits = search_limits(position, limits);
        let (tx, rx) = mpsc::channel::<String>();
        gaiachess::out::set_sink(Some(Box::new(move |line: &str| {
            let _ = tx.send(line.to_string());
        })));
        self.pool.multi_pv = lines.max(1);
        let done = AtomicBool::new(false);
        let found = std::thread::scope(|scope| {
            let done = &done;
            let reader = move || {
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
                    match rx.recv_timeout(WATCH) {
                        Ok(text) => read(text),
                        Err(RecvTimeoutError::Timeout) if !done.load(Ordering::Relaxed) => {}
                        Err(_) => break,
                    }
                }
                // The lines written before the search returned.
                while let Ok(text) = rx.try_recv() {
                    read(text);
                }
            };
            let helper = std::thread::Builder::new()
                .name("gaia-helper".into())
                .stack_size(HELPER_STACK)
                .spawn_scoped(scope, reader);
            // Without its helper, nothing would stop an analysis: none.
            helper.ok()?;
            let found = self.pool.start_search(&gaia, gaia_limits);
            done.store(true, Ordering::Relaxed);
            Some(found)
        });
        gaiachess::out::set_sink(None);
        self.pool.multi_pv = 1;
        let (best, ponder) = found?;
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

    /// Its search as [`Engine::go`]'s, its line read as it goes deeper: the one-line analysis
    /// within the same limits (the same search, its protocol's lines read).
    fn go_reporting(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        self.analyze(position, history, limits, 1, report)
    }

    /// None: Gaia plays at full strength.
    fn set_option(&mut self, _name: &str, _value: &str) {}

    fn new_game(&mut self) {
        self.pool.clear();
    }

    /// The search runs on the caller's thread; its helper turns FemtoChess's stop into Gaia's.
    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        let gaia = gaia_position(position, history)?;
        let gaia_limits = search_limits(position, limits);
        let done = AtomicBool::new(false);
        let found = std::thread::scope(|scope| {
            let done = &done;
            // Stopped, it says so again until the search returns: the search lowers Gaia's flag
            // as it starts, which may come after.
            let watcher = move || {
                while !done.load(Ordering::Relaxed) {
                    if limits.stop.is_stopped() {
                        STOP.store(true, Ordering::Relaxed);
                    }
                    std::thread::sleep(WATCH);
                }
            };
            let helper = std::thread::Builder::new()
                .name("gaia-helper".into())
                .stack_size(HELPER_STACK)
                .spawn_scoped(scope, watcher);
            // Without its helper, a search within limits still ends at them, but nothing would
            // stop an endless one (thinking on the player's time): none.
            if helper.is_err() && limits.infinite {
                return None;
            }
            let found = self.pool.start_search(&gaia, gaia_limits);
            done.store(true, Ordering::Relaxed);
            Some(found)
        });
        let (best, _ponder) = found?;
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
