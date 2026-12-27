//! What the tests share. A test that needs data from outside the repository is marked
//! `#[ignore = "needs …"]` and asks for it here: run without the data, it fails and says how to
//! get it. It never passes without having checked anything.
//!
//! - **Data anyone may download** (weights, tablebases, test vectors): `cargo xtask data` fetches
//!   it, `cargo xtask test --data` runs its tests.
//! - **ROMs**, which nobody may hand out: `cargo xtask test --full` runs their tests too.
//!
//! What needs no real data has made-up files: [`maia_weights`], [`Speech`]. [`position`] reads a FEN.

use std::path::{Path, PathBuf};

use shakmaty::fen::Fen;
use shakmaty::{CastlingMode, Chess};

pub mod esp_image;
pub use logs::warnings;
pub use maia::maia_weights;
pub use threads::{NoRoomFor, StdThreads};
pub use voice::Speech;

mod logs;
mod maia;
mod threads;
mod voice;

/// The position that `fen` describes.
///
/// # Panics
///
/// When it does not read as one, or the rules forbid it.
pub fn position(fen: &str) -> Chess {
    let read = fen.parse::<Fen>().unwrap_or_else(|e| panic!("{fen}: {e}"));
    read.into_position(CastlingMode::Standard)
        .unwrap_or_else(|e| panic!("{fen}: {e}"))
}

fn root() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.canonicalize().unwrap_or(root)
}

/// A file or folder of the downloaded data, by its path on the card: under
/// `$FEMTOCHESS_TEST_DATA`, else `target/test-data/`.
///
/// # Panics
///
/// When it is not there.
pub fn data(path: &str) -> PathBuf {
    let folder = std::env::var_os("FEMTOCHESS_TEST_DATA")
        .map_or_else(|| root().join("target/test-data"), PathBuf::from);
    let path = folder.join(path);
    assert!(
        path.exists(),
        "{} is missing: run `cargo xtask data`",
        path.display()
    );
    path
}

/// The folder of the user's ROM archives: `$FEMTOCHESS_ROMS`, else `rom/` in the repository, else
/// the simulator's card.
///
/// # Panics
///
/// When there is none.
pub fn roms() -> PathBuf {
    let card = std::env::var_os("HOME")
        .map(|home| Path::new(&home).join(".local/share/femtochess/sd/engines/retro"));
    let folder = std::env::var_os("FEMTOCHESS_ROMS")
        .map(PathBuf::from)
        .or_else(|| Some(root().join("rom")).filter(|folder| folder.is_dir()))
        .or_else(|| card.filter(|folder| folder.is_dir()));
    folder.unwrap_or_else(|| {
        panic!("no ROMs: set FEMTOCHESS_ROMS to the folder that holds the archives")
    })
}

/// A ROM archive, by its name without `.zip`.
///
/// # Panics
///
/// When it is not in the folder.
pub fn rom_archive(name: &str) -> Vec<u8> {
    let path = roms().join(format!("{name}.zip"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}
