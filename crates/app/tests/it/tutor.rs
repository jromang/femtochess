//! The tutor's engines at work in a game: who judges, who gives the players' share, and when.

use femtochess_core::preferences::{Opponent, Preferences, TutorLevel};
use femtochess_core::session::Phase;
use femtochess_core::shakmaty::{Board, CastlingMode, Move};
use femtochess_ui_model::tutor::{Judge, Mark, Missing, ShareFrom, players_text};
use femtochess_ui_model::{Command, View};

use crate::support::{Card, Device, Policied, Seer, Setup};

/// A device whose tutor is at the mistakes' level, with a Maia that has a policy and a Gaia that
/// knows 1. g4 for a blunder: `opponent` plays, Maia and Gaia fitting `together` or not.
fn tutored(card: &Card, opponent: Opponent, together: bool) -> Setup<'_> {
    card.add_engines();
    card.prefer(&Preferences {
        opponent,
        tutor: TutorLevel::Mistakes,
        ..Preferences::default()
    });
    Setup::on(card)
        .engines(|cast| cast.makers(Policied::maia, Seer::gaia))
        .together(together)
}

/// Nothing is left for the judge, nor for Maia's policy.
fn studied(device: &Device) -> bool {
    let work = device.ui().tutor_work(device.session());
    work.judge.is_none() && work.share.is_none()
}

fn judged(device: &Device) -> bool {
    device.ui().tutor_verdict(0).is_some()
}

fn mark(device: &Device) -> Option<Mark> {
    device.ui().tutor_verdict(0)?.mark
}

/// One move in twenty: each is as likely to the stand-in Maia.
fn assert_one_in_twenty(device: &Device) {
    let share = device.ui().tutor_share(0).expect("a share");
    assert!(share.maia, "from Maia");
    assert_eq!((share.share * 20.0).round(), 1.0);
}

/// The whole tutor, as on the PC and the CoreP4X (Maia and Gaia together): Gaia beside Maia
/// judges the player's position while they think, Maia gives its policy; 1. g4, outside Gaia's
/// lines, waits for the score after it, which Gaia's search gives once Maia has answered: a
/// blunder, the tutor's screen; Take back sets the game back to the start, Maia and Gaia both
/// kept.
#[test]
fn the_tutor_against_maia_with_gaia_beside() {
    let card = Card::new("tutor-pc");
    let mut device = tutored(&card, Opponent::HumanLike, true).play();
    let sources = device.ui().tutor_sources(device.session());
    assert_eq!(
        (sources.judge, sources.share),
        (Judge::Beside, ShareFrom::Opponent)
    );
    // The judge built beside Maia, and its lines seen, before the move.
    device.until(studied);
    // While Maia searches, the judge waits: nothing is asked of it.
    device.cast.hold("Maia");
    device.play("g2g4");
    device.until(|device| device.session().phase() == Phase::EngineThinking);
    assert!(device.cast.holds_one());
    let asked = device.cast.asked("Gaia");
    device.ticks(20);
    assert_eq!(device.session().phase(), Phase::EngineThinking);
    assert_eq!(device.cast.asked("Gaia"), asked);
    device.cast.release("Maia");
    device.until(judged);
    assert!(device.cast.asked("Gaia") > asked);
    assert_eq!(mark(&device), Some(Mark::Blunder));
    let verdict = device.ui().tutor_verdict(0).expect("a verdict");
    let uci = |line: &[Move]| line[0].to_uci(CastlingMode::Standard).to_string();
    assert_eq!(uci(&verdict.reply), "e7e5", "the threat");
    assert_eq!(uci(&verdict.best), "e2e4", "the better move");
    assert_one_in_twenty(&device);
    let View::Tutor(screen) = device.view() else {
        panic!("the tutor's screen: {:?}", device.view())
    };
    assert_eq!(
        (screen.mark.as_str(), screen.eval.as_str()),
        ("??", "+0.3 → \u{2212}3.0")
    );
    let share = device.ui().tutor_share(0).expect("a share");
    assert_eq!(screen.players, players_text(device.ui().language(), share));
    // Take back: the game at its start again, once the board is.
    device.touch(Command::Undo);
    device.show(&Board::new());
    device.until(|device| device.plies() == 0 && device.players_turn());
    assert!(!matches!(device.view(), View::Tutor(_)));
    assert_eq!(device.cast.events(), ["Maia built", "Gaia built"]);
    assert_eq!(device.cast.most(), 2, "together");
}

/// A hint while the tutor's judge analyses on the same Gaia (Maia and Gaia together): the judge
/// waits for the hint, which comes (its analysis would have taken the hint's place), then goes
/// on to its end.
#[test]
fn a_hint_while_the_tutors_judge_works() {
    let card = Card::new("tutor-hint");
    let setup = tutored(&card, Opponent::HumanLike, true);
    setup.cast.hold("Gaia");
    let mut device = setup.play();
    // The judge at work, its deeper lines to come.
    device.until(|device| device.cast.holds_one());
    assert_eq!(device.cast.asked("Gaia"), 1);
    assert!(!studied(&device));
    device.touch(Command::Hint);
    device.ticks(20);
    assert_eq!(device.cast.asked("Gaia"), 2, "the hint, and only it");
    device.cast.release("Gaia");
    device.until(|device| device.ui().hint_move(device.session()).is_some());
    device.until(studied);
    assert_eq!(device.cast.asked("Gaia"), 3, "the judge again");
    assert_eq!(device.cast.events(), ["Maia built", "Gaia built"]);
}

/// The player asks for a hint, and moves without it: what Gaia says of it then, late, does not
/// take the place of the opponent's answer, which is kept a moment before it is given.
#[test]
fn a_move_before_the_hint_comes() {
    let card = Card::new("tutor-late-hint");
    let setup = tutored(&card, Opponent::HumanLike, true);
    setup.cast.hold("Gaia");
    let mut device = setup.play();
    device.until(|device| device.cast.holds_one());
    device.touch(Command::Hint);
    device.play("e2e4");
    device.until(|device| device.session().phase() == Phase::EngineThinking);
    device.ticks(3);
    device.cast.release("Gaia");
    device.until(Device::engine_moved);
}

/// Where Maia and Gaia do not fit together (other boards; the CoreP4X while Maia was in f32),
/// against Maia without a computer of the network: Maia's policy only, no Gaia ever built for the
/// tutor, and the game's news says once that there is no verdict.
#[test]
fn the_tutor_against_maia_where_gaia_does_not_fit() {
    let card = Card::new("tutor-board");
    let mut device = tutored(&card, Opponent::HumanLike, false).play();
    let sources = device.ui().tutor_sources(device.session());
    assert_eq!(sources.judge, Judge::Missing(Missing::Room));
    device.until(|device| device.ui().tutor_work(device.session()).share.is_none());
    device.play("g2g4");
    device.until(Device::engine_moved);
    device.ticks(10);
    assert!(!judged(&device));
    assert!(device.ui().tutor_share(0).is_some(), "Maia's policy");
    let events = device.cast.events();
    assert_eq!(events, ["Maia built"], "no Gaia beside Maia");
    let View::EngineMove(_) = device.view() else {
        panic!("the engine's move: {:?}", device.view())
    };
}

/// Against Gaia where Maia and Gaia fit together (the PC, the CoreP4X): a Maia of the tutor's own
/// beside Gaia gives the players' share, Gaia judging as the opponent.
#[test]
fn the_tutor_against_gaia_with_its_maia_beside() {
    let card = Card::new("tutor-gaia-maia");
    let mut device = tutored(&card, Opponent::Strong, true).play();
    let sources = device.ui().tutor_sources(device.session());
    assert_eq!(
        (sources.judge, sources.share),
        (Judge::Opponent, ShareFrom::Beside)
    );
    device.until(studied);
    device.play("g2g4");
    device.until(judged);
    assert_eq!(mark(&device), Some(Mark::Blunder));
    assert_one_in_twenty(&device);
    assert_eq!(device.cast.events(), ["Gaia built", "Maia built"]);
    assert_eq!(device.cast.most(), 2, "together");
}

/// Against Gaia (any board): Gaia judges as the opponent, analysing the player's position on
/// their time; its own search after 1. g4 tells the score after it: the blunder's screen, Keep
/// it, and the game goes on; its saved game has the mark, the comment and the better line.
#[test]
fn the_tutor_against_gaia() {
    let card = Card::new("tutor-gaia");
    let mut device = tutored(&card, Opponent::Strong, false).play();
    let sources = device.ui().tutor_sources(device.session());
    assert_eq!(
        (sources.judge, sources.share),
        (Judge::Opponent, ShareFrom::Tree)
    );
    device.until(|device| device.ui().tutor_work(device.session()).judge.is_none());
    device.play("g2g4");
    device.until(judged);
    assert_eq!(mark(&device), Some(Mark::Blunder));
    assert!(matches!(device.view(), View::Tutor(_)));
    device.touch(Command::KeepMove);
    assert!(!matches!(device.view(), View::Tutor(_)));
    assert_eq!(device.plies(), 1, "kept");
    assert_eq!(device.cast.events(), ["Gaia built"], "Gaia alone");
    device.close();
    let pgn = card.game();
    assert!(
        pgn.contains("1. g4 $4 { +0.3 → \u{2212}3.0. Better: e4 (+0.3). } ( 1. e4 e5 )"),
        "{pgn}"
    );
}
