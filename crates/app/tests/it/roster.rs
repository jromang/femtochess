//! Which engine is in memory when: every change of opponent, an engine still being built when
//! another is asked for, one that cannot be built. Two engines of the same name never live at
//! once, nor two big ones where they do not fit.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use femtochess_app::Makers;
use femtochess_core::preferences::{Opponent, Preferences, TutorLevel};
use femtochess_core::session::Phase;
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Board, Chess, Position};
use femtochess_engines::polyglot::Entry;
use femtochess_engines::provisional::Provisional;
use femtochess_engines::worker::BuildError;
use femtochess_engines::{Engine, Limits, SearchResult};
use femtochess_platform::{EngineLoad, EngineMemory, Secrets, Shortage, ThreadClass, Threads};
use femtochess_ui_model::Command;

use crate::support::{Card, Cast, Device, Human, Plain, Policied, Seer, Setup, capabilities};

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

fn studied(device: &Device) -> bool {
    let work = device.ui().tutor_work(device.session());
    work.judge.is_none() && work.share.is_none()
}

/// The tutor's own Maia, beside Gaia or a vintage machine where both fit, becomes the opponent when
/// Maia plays, and the tutor's again after: it is read once; the analysing Gaia that judges is one
/// at a time with the opponent's.
#[test]
fn the_tutors_engines_follow_the_opponent() {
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
    let mut change = |opponent, uci| {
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
        assert_eq!(device.cast.events().len(), before, "{opponent:?}");
        assert_one_of_each(&device);
    };
    change(Opponent::HumanLike, "e2e4");
    change(Opponent::Vintage, "d2d4");
    change(Opponent::Strong, "c2c4");
    change(Opponent::Vintage, "g1f3");
    change(Opponent::HumanLike, "b2b3");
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

struct FullHeap;

impl EngineMemory for FullHeap {
    fn admit(&self, _: EngineLoad) -> Result<(), Shortage> {
        Err(Shortage {
            free: 3800 * 1024,
            largest: 96 * 1024,
        })
    }
}

#[test]
fn a_refused_load_never_starts_the_builder_and_the_game_continues() {
    for opponent in [Opponent::HumanLike, Opponent::Strong] {
        let card = Card::new(&format!("no-heap-{opponent:?}"));
        let mut device = against(&card, opponent)
            .engines(|cast| cast.makers(Human::maia, Plain::gaia).with_memory(FullHeap))
            .play();
        device.until_told(|device| device.opponent() == Provisional::NAME);
        answered(&mut device);
        assert!(device.cast.events().is_empty());
    }
}

#[test]
fn only_a_successful_build_makes_the_network_resident() {
    use femtochess_engines::StopFlag;
    use femtochess_platform::GaiaNetwork;
    use std::sync::mpsc;

    struct Probe(mpsc::Sender<EngineLoad>);
    impl EngineMemory for Probe {
        fn admit(&self, load: EngineLoad) -> Result<(), Shortage> {
            self.0.send(load).expect("the observer is listening");
            Ok(())
        }
    }

    let (send, receive) = mpsc::channel();
    let makers = Makers {
        gaia: Arc::new(|path| {
            Box::new(move |_| {
                if path.ends_with("broken") {
                    Err(BuildError::engine("incomplete test network"))
                } else {
                    Ok(Box::new(Plain::gaia()))
                }
            })
        }),
        ..Makers::default()
    }
    .with_memory(Probe(send));
    let cancelled = StopFlag::new();
    cancelled.stop();
    assert!(matches!(
        (makers.gaia)("good".into())(&cancelled),
        Err(BuildError::GivenUp)
    ));
    let stop = StopFlag::new();
    assert!(matches!(
        (makers.gaia)("broken".into())(&stop),
        Err(BuildError::Engine(_))
    ));
    for _ in 0..2 {
        assert!((makers.gaia)("good".into())(&stop).is_ok());
    }
    assert_eq!(
        receive.try_iter().collect::<Vec<_>>(),
        [
            EngineLoad::Gaia(GaiaNetwork::Cold),
            EngineLoad::Gaia(GaiaNetwork::Cold),
            EngineLoad::Gaia(GaiaNetwork::Resident),
        ]
    );
}

/// Maia whose weights cannot be read.
fn unreadable_maia(cast: &Cast) -> Makers {
    let mut makers = cast.makers(Human::maia, Plain::gaia);
    makers.maia = Arc::new(|_, _, _| Box::new(|_| Err(BuildError::engine("a weight is missing"))));
    makers
}

#[test]
fn the_real_maia_builder_reads_a_small_network_and_honours_cancellation() {
    use femtochess_app::MaiaWeights;
    use femtochess_engines::StopFlag;
    let card = Card::new("maia-build");
    let file = "engines/maia3/tiny.safetensors";
    card.write(file, femtochess_test_support::maia_weights(&[]));
    let makers = Makers::default();
    let load = |quantize| {
        (makers.maia)(
            MaiaWeights {
                path: card.join(file),
                quantize,
            },
            1250,
            3,
        )
    };
    for quantize in [false, true] {
        let mut engine = load(quantize)(&StopFlag::new()).expect("synthetic model");
        let pos = Chess::default();
        let answer = engine
            .go(&pos, std::slice::from_ref(&pos), &Limits::default())
            .expect("legal reply");
        assert!(pos.is_legal(answer.best));
    }
    let stop = StopFlag::new();
    stop.stop();
    assert!(matches!(load(false)(&stop), Err(BuildError::GivenUp)));
    card.write(file, b"partial header");
    assert!(matches!(
        load(false)(&StopFlag::new()),
        Err(BuildError::Engine(_))
    ));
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

/// A Gaia that thinks until it is stopped when it is `endless`, and says that it does; else it
/// plays its first legal move.
struct Thinker {
    endless: bool,
    thinks: Arc<AtomicBool>,
}

impl Engine for Thinker {
    fn name(&self) -> &'static str {
        "Gaia"
    }

    fn go(&mut self, position: &Chess, _: &[Chess], limits: &Limits) -> Option<SearchResult> {
        if self.endless {
            self.thinks.store(true, Ordering::Relaxed);
            while !limits.stop.is_stopped() {
                std::thread::yield_now();
            }
            return None;
        }
        Some(SearchResult {
            best: position.legal_moves()[0],
            ponder: None,
            score: None,
        })
    }
}

/// The computer in Gaia's place is gone with Wi-Fi as Gaia thinks for it: the engine that
/// replaces it is asked for the move the game waits for.
#[test]
fn an_opponent_replaced_as_it_thinks_leaves_its_move_to_the_next() {
    let card = Card::new("replaced-thinking");
    card.add_engines();
    card.prefer(&Preferences {
        computer: Some(("b1d9e".to_string(), "Study PC".to_string())),
        opponent: Opponent::Strong,
        ..Preferences::default()
    });
    let thinks = Arc::new(AtomicBool::new(false));
    let (said, built) = (thinks.clone(), AtomicBool::new(false));
    let mut setup = Setup::on(&card).engines(|cast| Makers {
        gaia: Arc::new(move |_| {
            let engine = Thinker {
                endless: !built.swap(true, Ordering::Relaxed),
                thinks: said.clone(),
            };
            Box::new(|_| Ok(Box::new(engine)))
        }),
        ..cast.makers(Human::maia, Plain::gaia)
    });
    setup
        .secrets
        .set(&femtochess_remote::service::token_key("b1d9e"), "token")
        .expect("kept");
    setup.capabilities.wifi = true;
    let mut device = setup.play();
    device.play("e2e4");
    device.until_told(|_| thinks.load(Ordering::Relaxed));
    device.set_capabilities(capabilities(true));
    assert_eq!(device.session().phase(), Phase::EngineThinking);
    device.ticks(20);
    device.until_told(Device::engine_moved);
    assert_eq!(device.plies(), 1);
}

/// The cast's threads, while the board has room for them.
struct Room {
    cast: Cast,
    full: Arc<AtomicBool>,
}

impl Threads for Room {
    fn spawn(
        &self,
        class: ThreadClass,
        run: Box<dyn FnOnce() + Send>,
    ) -> std::io::Result<JoinHandle<()>> {
        if self.full.load(Ordering::Relaxed) {
            return Err(std::io::ErrorKind::OutOfMemory.into());
        }
        self.cast.spawn(class, run)
    }
}

/// No room for the opponent's thread: the game waits and says so, and goes on once there is.
#[test]
fn an_opponent_without_a_thread_is_tried_again() {
    let card = Card::new("no-thread");
    let full = Arc::new(AtomicBool::new(false));
    let mut setup = against(&card, Opponent::HumanLike);
    setup.threads = Some(Arc::new(Room {
        cast: setup.cast.clone(),
        full: full.clone(),
    }));
    let mut device = setup.play();
    full.store(true, Ordering::Relaxed);
    device.new_game_against(Opponent::Strong);
    device.until(Device::players_turn);
    device.play("e2e4");
    device.until(|device| device.session().engine_lost());
    full.store(false, Ordering::Relaxed);
    device.until(Device::engine_moved);
    assert!(!device.session().engine_lost());
    assert_eq!(
        device.cast.events(),
        ["Maia built", "Maia dropped", "Gaia built"]
    );
}

/// The application goes on while the new opponent is built: its screens, its clock, the player's
/// first move, which the new one answers once it is there.
#[test]
fn the_application_goes_on_while_a_new_opponent_is_built() {
    for (old, new, name, events) in [
        (
            Opponent::Strong,
            Opponent::HumanLike,
            "Maia 1500",
            ["Gaia built", "Gaia dropped", "Maia built"],
        ),
        (
            Opponent::HumanLike,
            Opponent::Strong,
            "Gaia",
            ["Maia built", "Maia dropped", "Gaia built"],
        ),
    ] {
        let card = Card::new(&format!("goes-on-{new:?}"));
        let mut device = against(&card, old).play();
        let big = if new == Opponent::Strong {
            "Gaia"
        } else {
            "Maia"
        };
        device.cast.hold_building(big);
        device.new_game_against(new);
        assert_eq!(device.opponent(), name);
        assert_eq!(device.cast.events(), events[..2], "the old one is gone");
        device.until(Device::players_turn);
        device.play("e2e4");
        device.ticks(40);
        assert_eq!(device.session().phase(), Phase::EngineThinking);
        assert_eq!(device.cast.events(), events[..2]);
        device.cast.release_building(big);
        device.until(Device::engine_moved);
        assert_eq!(device.cast.events(), events);
        assert_eq!(device.cast.asked(big), 1);
        assert_eq!(device.cast.most(), 1);
    }
}

/// The player changes their mind while the new opponent is built, and again: each goes, given up
/// or built, before the next is built. Never two big ones at once, and no move of one that went.
#[test]
fn opponents_changed_as_they_are_built_are_never_there_together() {
    let card = Card::new("changes-of-mind");
    let mut device = against(&card, Opponent::Vintage).play();
    for _ in 0..2 {
        device.cast.hold_building("Maia");
        device.new_game_against(Opponent::HumanLike);
        device.until(Device::players_turn);
        device.play("e2e4");
        device.ticks(2);
        device.cast.hold_building("Gaia");
        device.new_game_against(Opponent::Strong);
        device.show(&Board::new());
        device.until(Device::players_turn);
        device.play("d2d4");
        device.ticks(2);
        assert_eq!(device.session().phase(), Phase::EngineThinking);
        device.new_game_against(Opponent::Vintage);
        device.show(&Board::new());
    }
    let round = ["Maia given up", "Gaia built", "Gaia dropped"];
    assert_eq!(device.cast.events(), [round, round].concat());
    device.new_game_against(Opponent::HumanLike);
    answered(&mut device);
    assert_eq!(device.cast.events()[6..], ["Maia built"]);
    assert_eq!(device.cast.most(), 1);
    assert_eq!(device.cast.asked("Maia"), 1);
}

fn odd_book(card: &Card) -> femtochess_core::shakmaty::Move {
    let mut position = Chess::default();
    let play = |position: &mut Chess, uci: &str| {
        let uci: UciMove = uci.parse().expect("UCI");
        let m = uci.to_move(position).expect("legal");
        position.play_unchecked(m);
        m
    };
    play(&mut position, "e2e4");
    let key = femtochess_polyglot::key(&position);
    let odd = play(&mut position, "h7h5");
    let entry = Entry {
        key,
        raw_move: femtochess_polyglot::encode(odd),
        weight: 1,
        learn: 0,
    };
    card.write("books/engine/odd.bin", entry.to_bytes());
    odd
}

fn book_reply(device: &Device, confirmed: bool) {
    use femtochess_core::books::BookShare;
    use femtochess_ui_model::View;
    let share = BookShare::Percent(60.try_into().expect("a percentage"));
    assert_eq!(device.session().book_share(), Some(share));
    let detail = match device.view() {
        View::Game(game) if confirmed => game.opponent.detail,
        View::EngineMove(reply) if !confirmed => reply.news,
        _ => panic!("the pending reply then the player's turn"),
    };
    assert!(detail.ends_with("60%"));
    assert_eq!(
        device.game_pgn().matches("60%").count(),
        usize::from(confirmed)
    );
}

fn searched_reply(device: &Device) {
    use femtochess_ui_model::View;
    assert_eq!(device.session().book_share(), None);
    let View::EngineMove(reply) = device.view() else {
        panic!("a pending reply")
    };
    assert!(reply.news.is_empty());
    assert_eq!(device.game_pgn().matches("60%").count(), 1);
}

fn with_book_choices(card: &Card, minimum: u8) -> Device {
    use femtochess_core::books::{BookPlay, Selection};
    use femtochess_engines::uci::read_move;
    card.add_engines();
    let mut pos = Chess::default();
    let mut entries = Vec::new();
    for moves in [
        ["e2e4", "d2d4", "a2a3"],
        ["h7h5", "c7c5", "e7e5"],
        ["g1f3", "d2d4", "b1c3"],
        ["a7a5", "d7d5", "c7c6"],
    ] {
        for (uci, weight) in moves.into_iter().zip([60, 30, 10]) {
            entries.push(Entry {
                key: femtochess_polyglot::key(&pos),
                raw_move: femtochess_polyglot::encode(read_move(&pos, uci).expect("a legal entry")),
                weight,
                learn: 0,
            });
        }
        let next = read_move(&pos, moves[0]).expect("the main line");
        pos.play_unchecked(next);
    }
    entries.sort_by_key(|e| e.key);
    let bytes: Vec<u8> = entries.into_iter().flat_map(Entry::to_bytes).collect();
    card.write("books/engine/test.bin", bytes);
    let mut prefs = Preferences {
        opponent: Opponent::Strong,
        book: Some("test.bin".into()),
        ..Preferences::default()
    };
    prefs.configure_book(BookPlay {
        selection: Selection::Highest,
        minimum: minimum.try_into().expect("a percentage"),
        moves: std::num::NonZeroU8::new(1),
    });
    card.prefer(&prefs);
    Setup::on(card)
        .engines(|cast| cast.makers(Human::maia, Plain::gaia))
        .play()
}

#[test]
fn each_colour_plays_the_book_then_searches_past_the_limit() {
    use femtochess_core::preferences::ColorChoice;
    use femtochess_engines::uci::read_move;
    let card = Card::new("book-both-colours");
    let mut device = with_book_choices(&card, 20);
    answered(&mut device);
    let reply = read_move(device.session().game().current(), "h7h5").expect("a legal reply");
    assert_eq!(device.session().phase(), Phase::EngineMoveToPlay(reply));
    assert_eq!(device.cast.asked("Gaia"), 0);
    book_reply(&device, false);
    device.show(&device.session().expected_board());
    device.until(Device::players_turn);
    book_reply(&device, true);
    moved(&mut device, "g1f3");
    searched_reply(&device);
    assert_eq!(device.cast.asked("Gaia"), 1);
    for cmd in [
        Command::OpenNewGame,
        Command::Color(ColorChoice::Black),
        Command::Start,
    ] {
        device.touch(cmd);
    }
    device.show(&Board::new());
    device.until(Device::engine_moved);
    let first = read_move(&Chess::default(), "e2e4").expect("a legal opening");
    assert_eq!(device.session().phase(), Phase::EngineMoveToPlay(first));
    assert_eq!(device.cast.asked("Gaia"), 1);
    book_reply(&device, false);
    device.show(&device.session().expected_board());
    device.until(Device::players_turn);
    book_reply(&device, true);
    moved(&mut device, "h7h5");
    searched_reply(&device);
    assert_eq!(device.cast.asked("Gaia"), 2);
}

#[test]
fn another_reply_before_and_after_placing_the_piece_keeps_only_the_last_one() {
    use femtochess_ui_model::View;
    let card = Card::new("book-choose-again");
    let mut device = with_book_choices(&card, 0);
    answered(&mut device);
    let View::EngineMove(first) = device.view() else {
        panic!("pending book move")
    };
    assert!(first.news.contains("1/3"));
    let next = first.another.expect("an alternative");
    assert_eq!(next.command, Command::AnotherReply);
    device.touch(next.command);
    let View::EngineMove(second) = device.view() else {
        panic!("the replacement")
    };
    assert!(second.news.contains("2/3"));
    assert!(second.news.ends_with("30%"));
    assert_ne!(first.board, second.board);
    device.show(&device.session().expected_board());
    device.until(Device::players_turn);
    assert!(device.game_pgn().contains("30%"));
    device.touch(Command::OpenMore);
    let View::Game(game) = device.view() else {
        panic!("the game menu")
    };
    let another = game
        .menu
        .iter()
        .find(|row| row.command == Command::AnotherReply)
        .expect("a third reply");
    device.touch(another.command);
    assert_eq!(device.plies(), 1);
    assert!(device.session().corrections().is_some());
    assert!(!device.game_pgn().contains("30%"));
    device.show(device.session().game().current().board());
    device.until(|d| d.session().corrections().is_none());
    let View::EngineMove(last) = device.view() else {
        panic!("the last eligible reply")
    };
    assert!(last.news.contains("3/3"));
    assert!(last.news.ends_with("10%"));
    assert!(last.another.is_none());
    device.show(&device.session().expected_board());
    device.until(Device::players_turn);
    let pgn = device.game_pgn();
    assert!(pgn.contains("10%") && !pgn.contains("30%") && !pgn.contains("60%"));
    assert!(device.session().aids().hint);
    assert_eq!(device.cast.asked("Gaia"), 0);
}

#[test]
fn a_single_eligible_book_move_cannot_be_replaced() {
    use femtochess_ui_model::View;
    let card = Card::new("book-only-one");
    let mut device = with_book_choices(&card, 40);
    answered(&mut device);
    let View::EngineMove(reply) = device.view() else {
        panic!("pending reply")
    };
    assert!(reply.another.is_none());
    assert!(reply.news.contains("1/1"));
    let before = device.session().expected_board();
    device.touch(Command::AnotherReply);
    assert_eq!(device.session().expected_board(), before);
    assert!(!device.session().aids().hint);
}

#[test]
fn hints_search_after_the_opponent_becomes_the_judge() {
    let card = Card::new("judge-hints");
    card.add_engines();
    let position = Chess::default();
    let entry = Entry {
        key: femtochess_polyglot::key(&position),
        raw_move: femtochess_polyglot::encode(
            femtochess_engines::uci::read_move(&position, "a2a3").expect("legal opening"),
        ),
        weight: 1,
        learn: 0,
    };
    card.write("books/engine/opening.bin", entry.to_bytes());
    card.prefer(&Preferences {
        opponent: Opponent::Strong,
        tutor: TutorLevel::Mistakes,
        book: Some("opening.bin".into()),
        ..Preferences::default()
    });
    let mut device = Setup::on(&card)
        .engines(|cast| cast.makers(Policied::maia, Seer::gaia))
        .together(true)
        .play();
    device.until(studied);
    device.new_game_against(Opponent::HumanLike);
    device.show(&Board::new());
    device.until(Device::players_turn);
    device.until(studied);
    let before = device.cast.asked("Gaia");
    device.touch(Command::Hint);
    device.until(hinted);
    assert!(device.cast.asked("Gaia") > before);
    assert_eq!(device.cast.events().len(), 2);
}

#[test]
fn the_judge_takes_up_the_opponents_book_when_it_plays() {
    let card = Card::new("tutor-book");
    let odd = odd_book(&card);
    card.add_engines();
    card.prefer(&Preferences {
        opponent: Opponent::HumanLike,
        tutor: TutorLevel::Mistakes,
        book: Some("odd.bin".into()),
        ..Preferences::default()
    });
    let mut device = Setup::on(&card)
        .engines(|cast| cast.makers(Policied::maia, Seer::gaia))
        .together(true)
        .play();
    device.until(studied);
    device.new_game_against(Opponent::Strong);
    device.show(&Board::new());
    device.until(Device::players_turn);
    answered(&mut device);
    assert_eq!(device.session().phase(), Phase::EngineMoveToPlay(odd));
    assert_eq!(device.cast.events().len(), 2);
}

/// The provisional engine in the place of one that cannot be built plays from the preferences'
/// opening book.
#[test]
fn the_provisional_engine_in_maias_place_has_the_preferences_book() {
    let card = Card::new("provisional-book");
    let odd = odd_book(&card);
    card.add_engines();
    card.prefer(&Preferences {
        opponent: Opponent::HumanLike,
        book: Some("odd.bin".into()),
        ..Preferences::default()
    });
    let mut device = Setup::on(&card).engines(unreadable_maia).play();
    device.until_told(|device| device.opponent() == Provisional::NAME);
    answered(&mut device);
    assert_eq!(device.session().phase(), Phase::EngineMoveToPlay(odd));
}

/// The tutor's own Maia, beside Gaia where both fit, is read once Gaia is built: Gaia's memory
/// first. Both can stay when they exchange roles.
#[test]
fn the_tutors_maia_waits_for_gaia_the_opponent_to_be_built() {
    let card = Card::new("tutor-in-turn");
    card.add_engines();
    card.prefer(&Preferences {
        opponent: Opponent::Strong,
        tutor: TutorLevel::Mistakes,
        ..Preferences::default()
    });
    let setup = Setup::on(&card)
        .engines(|cast| cast.makers(Policied::maia, Seer::gaia))
        .together(true);
    setup.cast.hold_building("Gaia");
    let mut device = setup.play();
    device.ticks(20);
    assert!(device.cast.events().is_empty());
    device.cast.release_building("Gaia");
    device.until(studied);
    assert_eq!(device.cast.events(), ["Gaia built", "Maia built"]);

    device.new_game_against(Opponent::HumanLike);
    device.ticks(2);
    device.new_game_against(Opponent::Strong);
    device.show(&Board::new());
    device.until(Device::players_turn);
    device.play("d2d4");
    device.ticks(20);
    device.until(Device::engine_moved);
    device.play_engines_move();
    device.until(Device::players_turn);
    device.ticks(20);
    assert_eq!(device.cast.events(), ["Gaia built", "Maia built"]);
    assert_one_of_each(&device);
}

/// A computer chosen that the board is not paired with (the settings of another board restored):
/// Gaia plays in its place, and is not built again each time a preference changes.
#[test]
fn a_computer_without_its_pairing_leaves_gaia_alone() {
    let card = Card::new("unpaired");
    card.add_engines();
    card.prefer(&Preferences {
        computer: Some(("b1d9e".to_string(), "Study PC".to_string())),
        opponent: Opponent::Strong,
        ..Preferences::default()
    });
    let mut setup = Setup::on(&card);
    setup.capabilities.wifi = true;
    let mut device = setup.play();
    assert_eq!(device.opponent(), "Gaia");
    device.touch(Command::ToggleHumanTime);
    device.touch(Command::ToggleHumanTime);
    answered(&mut device);
    assert_eq!(device.cast.events(), ["Gaia built"]);
}
