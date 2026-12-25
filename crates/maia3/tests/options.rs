//! The engine's options as the reference UCI engine (CSSLab's `maia3-uci`) has them. Needs the
//! 5M weights (see `golden.rs`).

use femtochess_engines::Engine;
use femtochess_maia3::engine::Maia3;
use femtochess_maia3::model::Model;
use shakmaty::Chess;

fn engine() -> Maia3 {
    let weights = femtochess_test_support::data("engines/maia3/maia3-5m.safetensors");
    let file = std::fs::File::open(weights).expect("weights");
    let model = Model::read_from(&mut std::io::BufReader::new(file)).expect("the weights");
    Maia3::new(model, 1)
}

#[test]
#[ignore = "needs the fetched data"]
fn elo_sets_both_players_selfelo_and_oppoelo_one_each() {
    let mut maia = engine();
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

/// The policy the tutor asks for: the network's probabilities for the ratings it gives, the
/// engine's own left as they were; given up when stopped before the network is done.
#[test]
#[ignore = "needs the fetched data"]
fn the_policy_is_the_networks_for_the_ratings_asked() {
    use femtochess_engines::StopFlag;
    let mut maia = engine();
    maia.set_option("SelfElo", "1900");
    maia.set_option("OppoElo", "1100");
    let start = Chess::default();
    let policy = maia
        .policy(
            &start,
            std::slice::from_ref(&start),
            1100,
            1900,
            &StopFlag::new(),
        )
        .expect("a policy");
    assert_eq!((maia.elo(), maia.opponent_elo()), (1900, 1100), "unchanged");
    maia.set_option("SelfElo", "1100");
    maia.set_option("OppoElo", "1900");
    let evaluation = maia.evaluate(std::slice::from_ref(&start)).expect("moves");
    let expected: Vec<_> = evaluation
        .candidates
        .iter()
        .map(|c| (c.m, c.probability))
        .collect();
    assert_eq!(policy, expected);
    assert!((policy.iter().map(|m| m.1).sum::<f32>() - 1.0).abs() < 1e-4);
    let stopped = StopFlag::new();
    stopped.stop();
    assert_eq!(
        maia.policy(&start, std::slice::from_ref(&start), 1100, 1900, &stopped),
        None
    );
}
