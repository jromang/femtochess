//! Which engine is in memory when: every change of opponent, an engine still being built when
//! another is asked for, one that cannot be built. Two engines of the same name never live at
//! once, nor two big ones where they do not fit.

use std::sync::Arc;

use femtochess_app::Makers;
use femtochess_core::preferences::{Opponent, Preferences, TutorLevel};
use femtochess_core::session::Phase;
use femtochess_core::shakmaty::Board;
use femtochess_engines::provisional::Provisional;
use femtochess_ui_model::Command;

use crate::support::{Card, Cast, Device, Human, Plain, Policied, Seer, Setup};

/// A device on `card`, with Maia, Gaia and Turochamp, `opponent` playing.
fn against(card: &Card, opponent: Opponent) -> Setup<'_> {
    card.add_engines();
    card.prefer(&Preferences {
        opponent,
        ..Preferences::default()
    });
    Setup::on(card)
}

fn hinted(device: &Device) -> bool {
    device.ui().hint_move(device.session()).is_some()
}

/// The most engines of this name alive at once.
fn most_of(events: &[String], name: &str) -> usize {
    let (mut alive, mut most) = (0_usize, 0);
    for event in events {
        if *event == format!("{name} built") {
            alive += 1;
            most = most.max(alive);
        } else if *event == format!("{name} dropped") {
            alive -= 1;
        }
    }
    most
}

#[track_caller]
fn assert_one_of_each(device: &Device) {
    let events = device.cast.events();
    for name in ["Maia", "Gaia"] {
        assert!(most_of(&events, name) <= 1, "{events:?}");
    }
}

/// Plays 1. e4 and waits for the opponent's move.
#[track_caller]
fn answered(device: &mut Device) {
    device.until(Device::players_turn);
    moved(device, "e2e4");
}

/// Plays `uci` and waits for the opponent's move, whichever engine it is.
#[track_caller]
fn moved(device: &mut Device, uci: &str) {
    device.play(uci);
    // The least time that an engine seems to think.
    device.ticks(20);
    device.until_told(Device::engine_moved);
}

/// The new opponent once the old one is gone, whichever they are: with an analysing Gaia there
/// already or not, where Maia and Gaia fit together or not. The new one plays.
#[test]
fn every_change_of_opponent() {
    use Opponent::{HumanLike as Maia, Strong as Gaia, Vintage};
    struct Change {
        together: bool,
        from: Opponent,
        /// A hint built an analysing Gaia beside it, which stayed.
        hinted: bool,
        to: Opponent,
        events: &'static [&'static str],
    }
    let change = |together, from, hinted, to, events| Change {
        together,
        from,
        hinted,
        to,
        events,
    };
    let changes = [
        change(false, Maia, false, Gaia, &["Maia dropped", "Gaia built"]),
        change(false, Maia, false, Vintage, &["Maia dropped"]),
        change(false, Gaia, false, Maia, &["Gaia dropped", "Maia built"]),
        change(false, Gaia, false, Vintage, &["Gaia dropped"]),
        change(false, Vintage, false, Maia, &["Maia built"]),
        change(false, Vintage, false, Gaia, &["Gaia built"]),
        change(false, Vintage, true, Maia, &["Gaia dropped", "Maia built"]),
        change(false, Vintage, true, Gaia, &["Gaia dropped", "Gaia built"]),
        change(true, Maia, false, Gaia, &["Maia dropped", "Gaia built"]),
        change(
            true,
            Maia,
            true,
            Gaia,
            &["Maia dropped", "Gaia dropped", "Gaia built"],
        ),
        change(true, Maia, true, Vintage, &["Maia dropped"]),
        change(true, Gaia, false, Maia, &["Gaia dropped", "Maia built"]),
        change(true, Gaia, false, Vintage, &["Gaia dropped"]),
        change(true, Vintage, true, Maia, &["Maia built"]),
        change(true, Vintage, true, Gaia, &["Gaia dropped", "Gaia built"]),
    ];
    for (i, change) in changes.iter().enumerate() {
        let what = format!(
            "{:?} to {:?}, together: {}, an analysing Gaia: {}",
            change.from, change.to, change.together, change.hinted
        );
        let card = Card::new(&format!("change-{i}"));
        let mut device = against(&card, change.from).together(change.together).play();
        if change.hinted {
            device.touch(Command::Hint);
            device.until(hinted);
        }
        let before = device.cast.events().len();
        device.new_game_against(change.to);
        assert_eq!(device.cast.events()[before..], *change.events, "{what}");
        let name = match change.to {
            Maia => "Maia 1500",
            Gaia => "Gaia",
            Vintage => femtochess_retro::turochamp::NAME,
        };
        assert_eq!(device.opponent(), name, "{what}");
        answered(&mut device);
        assert_eq!(device.cast.events()[before..], *change.events, "{what}");
        assert_one_of_each(&device);
        assert!(
            device.cast.most() <= if change.together { 2 } else { 1 },
            "{what}"
        );
    }
}

/// The tutor's own Maia, beside Gaia or a vintage machine where both fit, goes for Maia the
/// opponent and stays for the others; the analysing Gaia that judges is one at a time with the
/// opponent's.
#[test]
fn the_tutors_engines_follow_the_opponent() {
    let studied = |device: &Device| {
        let work = device.ui().tutor_work(device.session());
        work.judge.is_none() && work.share.is_none()
    };
    let card = Card::new("tutor-changes");
    card.add_engines();
    card.prefer(&Preferences {
        opponent: Opponent::Strong,
        tutor: TutorLevel::Mistakes,
        ..Preferences::default()
    });
    let mut device = Setup::on(&card)
        .engines(|cast| cast.makers(Policied::maia, Seer::gaia))
        .together(true)
        .play();
    device.until(studied);
    assert_eq!(device.cast.events(), ["Gaia built", "Maia built"]);
    let mut change = |opponent, uci, expected: &[&str]| {
        let before = device.cast.events().len();
        device.new_game_against(opponent);
        device.show(&Board::new());
        device.until(Device::players_turn);
        // The tutor knows the start of the game: another position for it.
        moved(&mut device, uci);
        device.play_engines_move();
        device.until(Device::players_turn);
        device.ticks(2);
        device.until(studied);
        assert_eq!(device.cast.events()[before..], *expected, "{opponent:?}");
        assert_one_of_each(&device);
    };
    change(
        Opponent::HumanLike,
        "e2e4",
        &["Gaia dropped", "Maia dropped", "Maia built", "Gaia built"],
    );
    change(Opponent::Vintage, "d2d4", &["Maia dropped", "Maia built"]);
    change(Opponent::Strong, "c2c4", &["Gaia dropped", "Gaia built"]);
    change(Opponent::Vintage, "g1f3", &["Gaia dropped", "Gaia built"]);
    change(Opponent::HumanLike, "b2b3", &["Maia dropped", "Maia built"]);
}

/// The game starts while its opponent is still being read: its first search waits for it.
#[test]
fn a_move_played_before_the_opponent_is_built_is_answered_once_it_is() {
    let card = Card::new("unbuilt");
    let setup = against(&card, Opponent::HumanLike);
    setup.cast.hold_building("Maia");
    let mut device = setup.play();
    assert_eq!(device.opponent(), "Maia 1500", "its name is known");
    device.play("e2e4");
    device.ticks(40);
    assert_eq!(device.session().phase(), Phase::EngineThinking);
    assert!(device.cast.events().is_empty());
    device.cast.release_building("Maia");
    device.until(Device::engine_moved);
    assert_eq!(device.cast.events(), ["Maia built"]);
    assert_eq!(device.cast.asked("Maia"), 1);
}

/// An opponent still being read as another is chosen gives up, and never plays: the move it was
/// asked for is not played in the new game.
#[test]
fn an_opponent_still_being_built_gives_way_to_another() {
    for (i, (opponent, events)) in [
        (Opponent::Strong, &["Maia given up", "Gaia built"][..]),
        (Opponent::Vintage, &["Maia given up"][..]),
    ]
    .into_iter()
    .enumerate()
    {
        let card = Card::new(&format!("gives-way-{i}"));
        let setup = against(&card, Opponent::HumanLike);
        setup.cast.hold_building("Maia");
        let mut device = setup.play();
        device.new_game_against(opponent);
        assert_eq!(device.cast.events(), events);
        answered(&mut device);
        assert_eq!(device.cast.asked("Maia"), 0);
        assert_eq!(device.cast.events(), events);
    }
}

/// The analysing Gaia still being built for a hint as Maia must play, where they do not fit
/// together: Gaia is built then goes, and only then is Maia read again.
#[test]
fn an_analysing_gaia_still_being_built_goes_before_maia_comes_back() {
    let card = Card::new("unbuilt-analyst");
    let mut device = against(&card, Opponent::HumanLike).play();
    device.cast.hold_building("Gaia");
    device.touch(Command::Hint);
    assert_eq!(device.cast.events(), ["Maia built", "Maia dropped"]);
    device.play("e2e4");
    device.until(Device::engine_moved);
    assert_eq!(
        device.cast.events()[2..],
        ["Gaia built", "Gaia dropped", "Maia built"]
    );
    assert!(!hinted(&device), "nobody waits for the hint");
    assert_eq!(device.cast.most(), 1);
}

/// The same as Gaia is chosen for the opponent: one Gaia at a time, even where Maia fits beside.
#[test]
fn an_analysing_gaia_still_being_built_goes_before_gaia_the_opponent() {
    for together in [false, true] {
        let card = Card::new(&format!("unbuilt-gaia-{together}"));
        let mut device = against(&card, Opponent::Vintage).together(together).play();
        device.cast.hold_building("Gaia");
        device.touch(Command::Hint);
        assert!(device.cast.events().is_empty());
        device.new_game_against(Opponent::Strong);
        assert_eq!(
            device.cast.events(),
            ["Gaia built", "Gaia dropped", "Gaia built"]
        );
        answered(&mut device);
        assert_eq!(device.cast.most(), 1);
    }
}

/// Maia whose weights cannot be read.
fn unreadable_maia(cast: &Cast) -> Makers {
    let mut makers = cast.makers(Human::maia, Plain::gaia);
    makers.maia = Arc::new(|_, _, _| Box::new(|_| Err("a weight is missing".into())));
    makers
}

/// Maia's weights cannot be read: the provisional engine plays in its place, at the start and
/// when Maia is chosen later.
#[test]
fn the_provisional_engine_plays_for_one_that_cannot_be_built() {
    for opponent in [Opponent::HumanLike, Opponent::Strong] {
        let card = Card::new(&format!("unreadable-{opponent:?}"));
        let mut device = against(&card, opponent).engines(unreadable_maia).play();
        if opponent != Opponent::HumanLike {
            assert_eq!(device.opponent(), "Gaia");
            device.new_game_against(Opponent::HumanLike);
        }
        device.until_told(|device| device.opponent() == Provisional::NAME);
        answered(&mut device);
        let pgn = device.game_pgn();
        assert!(!pgn.contains("BlackElo"), "Maia's rating is not its: {pgn}");
    }
}
