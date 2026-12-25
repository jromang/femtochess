//! Exercise the real slot through the engine API when local ROMs are installed.
use crate::support::roms;
use femtochess_retro::{cartridge, machines, rom};
use shakmaty::{Chess, Position, uci::UciMove};

#[test]
fn incompatible_or_incomplete_cartridges_are_rejected() {
    assert_eq!(cartridge::selected("mm4", "auto"), Some("hg440"));
    assert_eq!(cartridge::selected("mm5", "none"), None);
    assert_eq!(cartridge::selected("feas", "eoa"), None);
    assert_eq!(cartridge::selected("fscc12", "eoa"), Some("eoa"));
    assert_eq!(cartridge::selected("mm1", "../hg170"), None);
    assert_eq!(cartridge::selected("mm1", "hg240"), None);
    assert_eq!(cartridge::selected("simultano", "egr"), None);
    assert_eq!(cartridge::selected("simultano", "egr2"), Some("egr2"));
    assert!(cartridge::engine("mm1", &[], "hg170", &[0; 128]).is_none());
    assert!(cartridge::engine("mm1", &[], "hg240", &vec![0; 16384]).is_none());
}

#[test]
#[ignore = "needs the ROMs"]
fn installed_cartridges_play_legal_replies() {
    let start = Chess::default();
    let mut position = start.clone();
    position.play_unchecked(
        "e2e4"
            .parse::<UciMove>()
            .expect("e4")
            .to_move(&start)
            .expect("legal"),
    );
    let history = [start, position.clone()];
    let mut hosts: Vec<_> = rom::KNOWN.iter().map(|r| r.set).collect();
    hosts.dedup();
    hosts.extend(rom::SHARED_ARCHIVES.map(|r| r.0));
    for host in hosts {
        if cartridge::options(host).is_empty() {
            continue;
        }
        let program = roms::load(host);
        assert!(machines::plays(host));
        for &set in cartridge::options(host) {
            let data = roms::load(set);
            let mut engine = cartridge::engine(host, &program, set, &data).expect(host);
            let reply = engine
                .go(
                    &position,
                    &history,
                    &femtochess_engines::Limits {
                        movetime: Some(std::time::Duration::from_secs(5)),
                        ..Default::default()
                    },
                )
                .unwrap_or_else(|| panic!("{host} with {set}"));
            assert!(position.is_legal(reply.best), "{host} {set}");
            eprintln!("{host} {set} {}", UciMove::from_standard(reply.best));
        }
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn opening_modules_change_the_original_programs_replies() {
    for (host, set, first, second) in [
        ("mm1", "hg170", "c7c5", "e7e5"),
        ("mm2", "hg240", "e7e5 b8c6", "e7e5 g8f6"),
        ("conc", "l", "e7e5", "e7e6"),
        ("concams", "l16", "c7c5 d7d6", "c7c5 b8c6"),
        ("fscc9", "cb9", "c7c5", "e7e5"),
        ("tstar432", "kso", "c7c6 d7d5 d5e4", "c7c6 d7d5 c8g4"),
    ] {
        let (program, data) = (roms::load(host), roms::load(set));
        let bare = machines::engine(host, &program).expect(host);
        let inserted = cartridge::engine(host, &program, set, &data).expect(set);
        for (mut engine, expected) in [(bare, first), (inserted, second)] {
            let mut p = Chess::default();
            let mut history = vec![p.clone()];
            engine.new_game();
            for (uci, reply) in ["e2e4", "g1f3", "b1c3"]
                .into_iter()
                .zip(expected.split_whitespace())
            {
                p.play_unchecked(
                    uci.parse::<UciMove>()
                        .expect("move")
                        .to_move(&p)
                        .expect("legal"),
                );
                history.push(p.clone());
                let best = engine
                    .go(&p, &history, &femtochess_engines::Limits::default())
                    .expect(host)
                    .best;
                assert_eq!(
                    UciMove::from_standard(best).to_string(),
                    reply,
                    "{host} {expected}"
                );
                p.play_unchecked(best);
                history.push(p.clone());
            }
        }
    }
}
