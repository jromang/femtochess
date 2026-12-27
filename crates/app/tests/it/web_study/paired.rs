//! Compare the analyst and actual UCI requests to three stand-ins.
use super::{explored, number};
use crate::support::{
    Card, Device, HANG, Setup,
    bridges::{Behaviour, Bridges},
};
use femtochess_web::api::{
    Anchor, Command as Asked, Confirmation, EngineSearch, Exploration, WebError,
};
use std::time::{Duration, Instant};

fn compare(game: &Anchor, trial: Option<u32>, ids: &[&str], moves: &str) -> Asked {
    Asked::Explore {
        trial,
        fen: game.fen.clone(),
        moves: moves.into(),
        computers: ids.iter().map(ToString::to_string).collect(),
        compare: None,
        confirmed: Confirmation { paused: false },
    }
}

fn complete(device: &mut Device, trial: u32) -> Exploration {
    let start = Instant::now();
    loop {
        device.pass(Duration::ZERO);
        let data = explored(device.order(Asked::ExploreStatus { trial }));
        if !data.busy {
            return data;
        }
        assert!(start.elapsed() < HANG, "the paired engines did not answer");
        std::thread::yield_now();
    }
}

#[test]
fn comparing_preserves_history_and_other_engines_when_one_is_lost() {
    let card = Card::new("comparison-bridges");
    card.add_engines();
    let bridges = Bridges::with_second(Behaviour::Lost);
    let mut device = bridges.play(Setup::on(&card));
    let game = device.anchor();
    for invalid in [
        &["unknown"][..],
        &["Atlas", "Atlas"],
        &["Atlas", "Boreal", "Cedar", "fourth"],
    ] {
        assert_eq!(
            device.order(compare(&game, None, invalid, "")),
            Err(WebError::NotOffered)
        );
    }
    assert_eq!(
        device.order(compare(&game, None, &[], "e2e5")),
        Err(WebError::InvalidMoves)
    );
    assert!(!device.session().suspended());
    let first = number(device.order(compare(&game, None, &[], "")));
    let alone = complete(&mut device, first);
    assert!(!alone.lines.is_empty());
    assert!(alone.other_engines.is_empty());
    assert!(bridges.commands().is_empty());
    let ids: Vec<_> = alone.computers.iter().map(|pc| pc.id.as_str()).collect();
    let trial = number(device.order(compare(&game, Some(first), &ids, "e2e4")));
    let data = complete(&mut device, trial);
    assert!(!data.lines.is_empty());
    let [a, b, c] = data.other_engines.as_slice() else {
        panic!("three paired computers")
    };
    assert_eq!(b.search, EngineSearch::Unavailable);
    let EngineSearch::Complete { lines: left, .. } = &a.search else {
        panic!("first engine")
    };
    let EngineSearch::Complete { lines: right, .. } = &c.search else {
        panic!("third engine")
    };
    assert_eq!(left.len(), 3);
    assert_ne!(left[0].moves, right[0].moves);
    assert_eq!(left[0].score, "+0.75");
    assert_eq!(right[0].score, "-1.20");
    assert!(left[0].share > right[0].share);
    let commands = bridges.commands();
    assert_eq!(
        commands
            .iter()
            .filter(|s| s.ends_with(" moves e2e4"))
            .count(),
        3
    );
    let limits: Vec<_> = commands
        .iter()
        .filter(|s| s.starts_with("go movetime "))
        .collect();
    assert_eq!(limits.len(), 3);
    assert!(limits.windows(2).all(|pair| pair[0] == pair[1]));
    assert_eq!(device.anchor(), game);
}

#[test]
fn a_late_bridge_reply_cannot_reach_the_next_position() {
    let card = Card::new("late-bridge");
    card.add_engines();
    let bridges = Bridges::with_second(Behaviour::Late);
    let mut device = bridges.play(Setup::on(&card));
    let game = device.anchor();
    let before = number(device.order(compare(&game, None, &["Boreal"], "")));
    device.until_told(|_| bridges.commands().iter().any(|s| s.starts_with("go ")));
    let next = number(device.order(compare(&game, Some(before), &["Cedar"], "d2d4")));
    assert_eq!(
        device.order(Asked::ExploreStatus { trial: before }),
        Err(WebError::StaleTrial)
    );
    let data = complete(&mut device, next);
    assert!(bridges.commands().iter().any(|s| s == "stop"));
    let [only] = data.other_engines.as_slice() else {
        panic!("one engine")
    };
    assert_eq!(only.computer.id, "Cedar");
    assert!(matches!(only.search, EngineSearch::Complete { .. }));
}
