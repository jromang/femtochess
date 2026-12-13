//! Gaia playing, with its network: `$FEMTOCHESS_GAIA_NET`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/gaia/gaianet-t7-t8.bin`). Without it the test says
//! so and passes. One test: Gaia's network and stop flag are process-wide.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use femtochess_engines::{Engine, Limits, StopFlag};
use femtochess_gaia::{Gaia, NETWORK};
use shakmaty::fen::Fen;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, Position};

fn network() -> Option<PathBuf> {
    let path = std::env::var_os("FEMTOCHESS_GAIA_NET")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                PathBuf::from(h)
                    .join(".local/share/femtochess/sd")
                    .join(NETWORK)
            })
        })?;
    path.exists().then_some(path)
}

fn depth(d: u32) -> Limits {
    Limits {
        depth: Some(d),
        ..Limits::default()
    }
}

#[test]
fn gaia_plays_finds_mates_and_stops() {
    let Some(path) = network() else {
        eprintln!("no Gaia network: skipped");
        return;
    };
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
    let m = gaia
        .go(&mate, std::slice::from_ref(&mate), &depth(4))
        .expect("a move")
        .best;
    assert_eq!(UciMove::from_standard(m).to_string(), "d1d8");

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
}
