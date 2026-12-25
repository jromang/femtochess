//! Gaia playing, with its network, which `cargo xtask data` fetches. One test: Gaia's network and
//! stop flag are process-wide.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use femtochess_engines::{Analysis, Engine, Limits, Score, StopFlag};
use femtochess_gaia::{Gaia, NETWORK, is_network};
use shakmaty::fen::Fen;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, Position};

fn depth(d: u32) -> Limits {
    Limits {
        depth: Some(d),
        ..Limits::default()
    }
}

#[test]
#[ignore = "needs the fetched data"]
#[expect(
    clippy::too_many_lines,
    reason = "one scenario, told from start to end"
)]
fn gaia_plays_finds_mates_and_stops() {
    let path = femtochess_test_support::data(NETWORK);
    assert!(is_network(&path), "{}: not a P4-B network", path.display());
    // Another file is refused.
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    assert!(!is_network(&manifest));
    assert!(Gaia::new(&manifest).is_err());
    let mut gaia = Gaia::new(&path).expect("the network");

    // A few moves of a game, Gaia answering itself, with its history.
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut played = Vec::new();
    for _ in 0..8 {
        let m = gaia
            .go(&position, &history, &depth(8))
            .expect("a move")
            .best;
        assert!(position.is_legal(m));
        played.push(UciMove::from_standard(m).to_string());
        position.play_unchecked(m);
        history.push(position.clone());
    }
    eprintln!("Gaia against itself: {}", played.join(" "));

    // A mate in one.
    let mate: Chess = "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1"
        .parse::<Fen>()
        .expect("FEN")
        .into_position(CastlingMode::Standard)
        .expect("position");
    let found = gaia
        .go(&mate, std::slice::from_ref(&mate), &depth(4))
        .expect("a move");
    assert_eq!(UciMove::from_standard(found.best).to_string(), "d1d8");
    assert_eq!(found.score, Some(Score::Mate(1)));

    // Asked to stop, it answers at once.
    let stop = StopFlag::default();
    let limits = Limits {
        movetime: Some(Duration::from_secs(60)),
        stop: stop.clone(),
        ..Limits::default()
    };
    let stopper = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            stop.stop();
        })
    };
    let start = Instant::now();
    let m = gaia.go(&position, &history, &limits).expect("a move").best;
    let took = start.elapsed();
    stopper.join().expect("the stopper");
    assert!(position.is_legal(m));
    assert!(took < Duration::from_secs(2), "stopped after {took:?}");
    eprintln!("stopped after {took:?}");

    // Stopped before it starts (cancelled as it was asked for), an endless search still ends at
    // once: the search lowers Gaia's own flag as it starts, its helper raises it again.
    let limits = Limits {
        infinite: true,
        ..Limits::default()
    };
    limits.stop.stop();
    let start = Instant::now();
    gaia.go(&position, &history, &limits);
    let took = start.elapsed();
    assert!(took < Duration::from_secs(2), "stopped after {took:?}");

    // An analysis until stopped: its three best lines, deeper and deeper. Stopped once depth 6
    // is reached (a minute at most, should it never be).
    let start = Chess::default();
    let stop = StopFlag::default();
    let limits = Limits {
        infinite: true,
        stop: stop.clone(),
        ..Limits::default()
    };
    let guard = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            let begun = Instant::now();
            while !stop.is_stopped() && begun.elapsed() < Duration::from_secs(60) {
                std::thread::sleep(Duration::from_millis(20));
            }
            stop.stop();
        })
    };
    let mut seen: Vec<Analysis> = Vec::new();
    gaia.analyze(&start, std::slice::from_ref(&start), &limits, 3, &mut |a| {
        if a.depth >= 6 && a.lines.len() == 3 {
            stop.stop();
        }
        seen.push(a);
    });
    guard.join().expect("the guard");
    let last = seen.last().expect("news of the analysis");
    assert!(last.depth >= 6, "depth {}", last.depth);
    assert_eq!(last.lines.len(), 3);
    let firsts: Vec<_> = last.lines.iter().map(|l| l.moves[0]).collect();
    assert!(firsts[0] != firsts[1] && firsts[1] != firsts[2]);
    assert!(
        last.lines
            .iter()
            .all(|l| l.score.is_some() && start.is_legal(l.moves[0]))
    );
    assert!(seen.windows(2).all(|w| w[0].depth <= w[1].depth));
    eprintln!(
        "analysis: depth {}, {} reports, best {}",
        last.depth,
        seen.len(),
        UciMove::from_standard(firsts[0])
    );
    // Back to playing, one line, its lines no longer read.
    let m = gaia
        .go(&start, std::slice::from_ref(&start), &depth(6))
        .expect("a move")
        .best;
    assert!(start.is_legal(m));

    // A search that tells what it sees (the tutor reads the score after the player's move from
    // the opponent's own search): the same move as the search that tells nothing, its line
    // deeper and deeper, to the depth asked.
    let middle: Chess = "r1bqkb1r/pppp1ppp/2n2n2/4p3/B3P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 5"
        .parse::<Fen>()
        .expect("FEN")
        .into_position(CastlingMode::Standard)
        .expect("position");
    let history = std::slice::from_ref(&middle);
    gaia.new_game();
    let silent = gaia.go(&middle, history, &depth(9)).expect("a move");
    gaia.new_game();
    let mut told: Vec<Analysis> = Vec::new();
    let reporting = gaia
        .go_reporting(&middle, history, &depth(9), &mut |a| told.push(a))
        .expect("a move");
    assert_eq!(reporting, silent);
    let last = told.last().expect("its lines");
    assert_eq!((last.depth, last.lines.len()), (9, 1));
    assert_eq!(last.lines[0].moves[0], reporting.best);
    assert!(last.lines[0].score.is_some());
    assert_eq!(last.lines[0].score, reporting.score);
    assert!(told.windows(2).all(|w| w[0].depth <= w[1].depth));
}
