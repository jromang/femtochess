//! One Gaia at a time, on a made-up network. One test: what it checks is the process's.

use std::path::{Path, PathBuf};

use femtochess_engines::{Analysis, Engine, Limits};
use femtochess_gaia::kernels::NNUEParams;
use femtochess_gaia::{Gaia, GaiaError, limit_hash};
use shakmaty::fen::Fen;
use shakmaty::{CastlingMode, Chess};

/// An untrained network of the right shape, on disk.
fn network() -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("one-gaia-p4b.bin");
    std::fs::write(&path, NNUEParams::random(0x5eed).to_file()).expect("written");
    path
}

fn position(fen: &str) -> Chess {
    let fen: Fen = fen.parse().expect("FEN");
    fen.into_position(CastlingMode::Standard).expect("position")
}

/// The nodes bound the search, should the untrained network send it very deep.
fn shallow() -> Limits {
    Limits {
        depth: Some(1),
        nodes: Some(4096),
        ..Limits::default()
    }
}

#[test]
fn one_gaia_at_a_time() {
    // Gaia builds its data on the stack, and an untrained network searches deep.
    let gaia = std::thread::Builder::new().stack_size(16 * 1024 * 1024);
    let gaia = gaia.spawn(a_second_is_refused).expect("a thread");
    gaia.join().expect("the scenario");
}

fn a_second_is_refused() {
    let path = network();
    // The table's size is settled once; asked for again, it is the same.
    limit_hash(1).expect("the first size");
    limit_hash(1).expect("the same size");

    // A Gaia that could not be built leaves its place.
    let nowhere = path.with_extension("none");
    assert!(matches!(Gaia::new(&nowhere), Err(GaiaError::Network(_))));

    let mut first = Gaia::new(&path).expect("the only Gaia");
    assert!(matches!(Gaia::new(&path), Err(GaiaError::Running)));
    assert!(matches!(
        limit_hash(4),
        Err(GaiaError::Hash {
            asked: 4,
            settled: 1
        })
    ));

    // The one that is there plays on, and says what it thinks of its move.
    let start = Chess::default();
    let history = std::slice::from_ref(&start);
    let played = first.go(&start, history, &shallow()).expect("a move");
    assert!(played.score.is_some());
    // The same search, reported as it goes deeper.
    first.new_game();
    let mut told: Vec<Analysis> = Vec::new();
    let reported = first.go_reporting(&start, history, &shallow(), &mut |a| told.push(a));
    assert_eq!(reported.as_ref(), Some(&played));
    assert_eq!(told.last().expect("a line").lines[0].score, played.score);

    // Mated, it has no move to give: that is not a failure.
    let mated = position("3R2k1/5ppp/8/8/8/8/5PPP/6K1 b - - 0 1");
    let none = first.go(&mated, std::slice::from_ref(&mated), &shallow());
    assert_eq!((none, first.failure()), (None, None));

    // Dropped, it leaves its place to the next.
    drop(first);
    let next = Gaia::new(&path).expect("the next Gaia");
    drop(next);
    std::fs::remove_file(&path).expect("the network removed");
}
