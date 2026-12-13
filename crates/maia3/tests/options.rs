//! The engine's options as the reference UCI engine (CSSLab's `maia3-uci`) has them. Needs the
//! 5M weights (see `golden.rs`); without them the test says so and passes.

use std::path::PathBuf;

use femtochess_engines::{Engine, Limits};
use femtochess_maia3::engine::Maia3;
use femtochess_maia3::model::Model;
use shakmaty::{Chess, Position};

fn engine() -> Option<Maia3> {
    let dir = std::env::var_os("FEMTOCHESS_MAIA3_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache/femtochess")))?;
    let Ok(file) = std::fs::File::open(dir.join("maia3-5m.safetensors")) else {
        eprintln!("skipped: no maia3-5m.safetensors");
        return None;
    };
    let model = Model::read_from(&mut std::io::BufReader::new(file)).expect("the weights");
    Some(Maia3::new(model, 1))
}

#[test]
fn elo_sets_both_players_selfelo_and_oppoelo_one_each() {
    let Some(mut maia) = engine() else { return };
    maia.set_option("Elo", "1100");
    assert_eq!((maia.elo(), maia.opponent_elo()), (1100, 1100));
    maia.set_option("SelfElo", "1900");
    assert_eq!((maia.elo(), maia.opponent_elo()), (1900, 1100));
    maia.set_option("OppoElo", "2300");
    assert_eq!((maia.elo(), maia.opponent_elo()), (1900, 2300));
    // The opponent's rating changes what the network expects.
    let start = [Chess::default()];
    let against_strong = maia.evaluate(&start).expect("moves");
    maia.set_option("OppoElo", "700");
    let against_weak = maia.evaluate(&start).expect("moves");
    assert_ne!(against_strong.candidates, against_weak.candidates);
}

#[test]
fn plays_the_most_likely_move_as_the_official_launcher() {
    let Some(mut maia) = engine() else { return };
    maia.set_option("HumanTime", "false");
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    for _ in 0..6 {
        let likeliest = maia.evaluate(&history).expect("moves").candidates[0].m;
        let played = maia
            .go(&position, &history, &Limits::default())
            .expect("a move")
            .best;
        assert_eq!(played, likeliest);
        position.play_unchecked(played);
        history.push(position.clone());
    }
    // Above 0, the move is drawn from the probabilities, as maia3-uci's default.
    maia.set_option("Temperature", "1");
    let start = [Chess::default()];
    let drawn: std::collections::HashSet<_> = (0..40)
        .map(|_| {
            maia.go(&start[0], &start, &Limits::default())
                .expect("a move")
                .best
        })
        .collect();
    assert!(drawn.len() > 1, "several first moves at temperature 1");
}
