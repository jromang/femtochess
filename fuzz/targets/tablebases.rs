//! A Syzygy table. Its names say what it holds, so the same bytes are a table with pawns and one
//! without, in a folder of the shared memory.
#![no_main]

use std::path::PathBuf;
use std::sync::LazyLock;

use femtochess_tablebase::Tablebases;
use femtochess_test_support::position;
use libfuzzer_sys::fuzz_target;
use shakmaty::Chess;

static FOLDER: LazyLock<PathBuf> = LazyLock::new(|| {
    let folder = PathBuf::from(format!("/dev/shm/femtochess-fuzz-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder in memory");
    folder
});

static POSITIONS: LazyLock<Vec<Chess>> = LazyLock::new(|| {
    [
        "8/8/1k6/8/8/8/3Q4/3K4 w - - 0 1",
        "8/8/1k6/8/8/8/3Q4/3K4 b - - 0 1",
        "8/3P4/8/8/3k4/8/8/3K4 w - - 0 1",
        "8/8/8/8/3k4/8/3P4/3K4 b - - 0 1",
    ]
    .map(position)
    .to_vec()
});

fuzz_target!(|data: &[u8]| {
    // The prober takes files of 16 bytes more than a whole number of 64.
    let Some(whole) = data.len().checked_sub(16) else {
        return;
    };
    let table = &data[..whole / 64 * 64 + 16];
    for name in ["KQvK.rtbw", "KQvK.rtbz", "KPvK.rtbw", "KPvK.rtbz"] {
        std::fs::write(FOLDER.join(name), table).expect("written");
    }
    let Some(tables) = Tablebases::open(&FOLDER, None) else {
        return;
    };
    for position in &*POSITIONS {
        // A damaged table is an error like another: only a crash is a finding.
        let _ = tables.moves(position);
    }
});
