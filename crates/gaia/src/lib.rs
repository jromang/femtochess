//! Gaia as FemtoChess's strong opponent: Jean-François Romang and David Rabel's engine
//! (github.com/jromang/gaiachess, GPL-3.0-or-later), in the same process as the rest, at full
//! strength. The human-like opponent is Maia's job; Gaia's openings vary with FemtoChess's
//! Polyglot book, as the other engines'.
//!
//! Its network is GaiaNet P4-B, the one sized for the board ([`NETWORK`]), on the PC as on the
//! board. Gaia keeps its network, its strength, its stop flag and its protocol's sink process-wide:
//! one Gaia at a time, and a second is refused ([`GaiaError::Running`]) until the first is dropped.
//!
//! Its threads, for a board that sizes them:
//! - **the caller's**: [`Gaia::new`] builds Gaia's per-thread data on the stack, and every search
//!   runs there too (one search thread, no worker of gaiachess's): a large stack, see
//!   [`STACK`];
//! - **a helper** for each search, started by the search with [`HELPER_STACK`]: it turns
//!   FemtoChess's stop into Gaia's, reads Gaia's lines and, when they are wanted, reports them;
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

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use femtochess_engines::EngineError;
use gaiachess::position::{FenParseError, Position as GaiaPosition};
use gaiachess::threads::ThreadPool;
use gaiachess::timeman::SearchLimits;
use log::warn;

pub mod kernels;
mod position;
mod search;

/// Where the network is on the card: GaiaNet P4-B, the network sized for the board (3.2 MB).
pub const NETWORK: &str = "engines/gaia/gaianet-p4b-n3200.bin";
/// Default size of the transposition table, in MiB.
pub const HASH_MB: usize = 8;

/// Why there is no Gaia, or not as asked.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum GaiaError {
    #[error("a Gaia is there already: its network and its stop flag are the process's")]
    Running,
    #[error("the network's path is not UTF-8: {}", .0.display())]
    Path(PathBuf),
    /// What gaiachess says of a network's file.
    #[error("Gaia's network: {0}")]
    Network(String),
    #[error("Gaia's table is of {settled} MiB in this process: it cannot be of {asked}")]
    Hash { asked: usize, settled: usize },
    #[error("Gaia does not take the position: {0}")]
    Position(FenParseError),
    /// A move of the game that gaiachess does not find legal, or two positions without one
    /// between them.
    #[error("Gaia does not follow the game")]
    Game,
    /// No thread to watch the search and to tell what it sees.
    #[error("Gaia's helper: {0}")]
    Helper(#[source] std::io::Error),
}

/// The size of the transposition table in this process, in MiB, once it is settled.
static HASH_LIMIT: OnceLock<usize> = OnceLock::new();

/// Settles the size of Gaia's table to `mib` (1 to [`HASH_MB`]), a device's memory budget. It is
/// the same for every Gaia of the process, so that the allocator can use the block again: another
/// size is refused once one is settled, here or by the first [`Gaia::new`].
pub fn limit_hash(mib: usize) -> Result<(), GaiaError> {
    let asked = mib.clamp(1, HASH_MB);
    let settled = *HASH_LIMIT.get_or_init(|| asked);
    if settled == asked {
        Ok(())
    } else {
        Err(GaiaError::Hash { asked, settled })
    }
}

/// The stack Gaia's work needs on the caller's thread, with a margin: [`Gaia::new`] (its
/// per-thread data built on the stack) and its searches.
///
/// **It is the deepest search that counts**, not the usual one: thinking on the player's time has no
/// end, and a forced line may go to the last ply. In the firmware (gaiachess 4.5.2) a search takes
/// 279 KB before its first ply, then 4,928 bytes a ply: 128 plies (gaiachess's `MAX_PLY`) make
/// 910 KB, and the searches within a ply (a singular move's) some frames more. This leaves 26 of
/// them. With 768 KB, 103 frames, a CoreP4X with the tutor restarted after half an hour, and a run of
/// the emulator nearly every time.
///
/// [`Gaia::new`] takes 375 KB. The PC's own builds differ: its release build 353 KB for
/// [`Gaia::new`], a debug build 842 KB, and 1 MB for a search to depth 8.
pub const STACK: usize = 1024 * 1024;

/// The stack of the helper each search starts: it watches FemtoChess's stop, reads Gaia's lines
/// and reports them. Measured on the PC: 2.2 KB with the firmware's
/// optimisation, 15 KB in a debug build.
pub const HELPER_STACK: usize = 32 * 1024;

/// Whether a file is a network Gaia can load: a P4-B network's size, and its footer's
/// architecture. Only 16 bytes are read; the weights' checksum is checked when they are loaded
/// ([`Gaia::new`]).
pub fn is_network(mut file: impl Read + Seek) -> bool {
    use gaiachess::net::integrity::{ARCH_HASH, FOOTER_SIZE, MAGIC};
    use gaiachess::net::network::NNUE_FILE_SIZE;

    let mut read = || -> std::io::Result<Option<[u8; FOOTER_SIZE]>> {
        if file.seek(SeekFrom::End(0))? != (NNUE_FILE_SIZE + FOOTER_SIZE) as u64 {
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
        Ok(None) => false,
        Err(e) => {
            warn!("Gaia's network cannot be read: {e}");
            false
        }
    }
}

/// The process's place for a Gaia, held by the one that is there.
#[derive(Debug)]
struct Place(());

static TAKEN: AtomicBool = AtomicBool::new(false);

impl Place {
    fn take() -> Result<Place, GaiaError> {
        if TAKEN.swap(true, Ordering::Acquire) {
            return Err(GaiaError::Running);
        }
        Ok(Place(()))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        TAKEN.store(false, Ordering::Release);
    }
}

/// Gaia, playing the side to move at full strength.
pub struct Gaia {
    pool: ThreadPool,
    /// Why the last search gave no move, when it could not run.
    failed: Option<EngineError>,
    /// Given back once the pool is dropped: the fields are, in their order.
    _place: Place,
}

impl std::fmt::Debug for Gaia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gaia")
            .field("failed", &self.failed)
            .finish_non_exhaustive()
    }
}

impl Gaia {
    /// Gaia with the network at `network`, a P4-B network (checked by its footer: another
    /// architecture's file is refused). The network is read once in the process, before anything
    /// else of Gaia's is built. Refused while another Gaia is there.
    pub fn new(network: &Path) -> Result<Gaia, GaiaError> {
        let place = Place::take()?;
        let path = network
            .to_str()
            .ok_or_else(|| GaiaError::Path(network.to_path_buf()))?;
        gaiachess::init_cpu_dispatch();
        if !gaiachess::net::network::is_loaded_from(path) {
            gaiachess::net::network::load_from_file(path).map_err(GaiaError::Network)?;
        }
        // Full strength, whatever was set before in the process.
        gaiachess::skill::set(gaiachess::skill::FULL_STRENGTH, 0);
        // Under `embedded`, the pool allocates its table once, after its thread's data
        // (gaiachess #501): one PSRAM block of the table's size, beside Maia on the board.
        Ok(Gaia {
            pool: ThreadPool::new(1, *HASH_LIMIT.get_or_init(|| HASH_MB)),
            failed: None,
            _place: place,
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
        self.pool.multi_pv = 1;
        let (best, _ponder) = self.pool.start_search(&position, limits);
        let nodes = self.pool.threads.first()?.nodes;
        Some((best.to_uci(), nodes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let is_network = |path| is_network(std::fs::File::open(path).expect("a file"));
        assert!(is_network(file("p4b.bin", size, ARCH_HASH)));
        assert!(!is_network(file("other.bin", size, ARCH_HASH ^ 1)));
        assert!(!is_network(file("short.bin", size - 1, ARCH_HASH)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
