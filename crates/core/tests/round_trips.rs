//! Whatever the player's files hold is read back the same: records drawn at random, as the
//! application makes them.

use std::time::Duration;

use femtochess_core::board::Orientation;
use femtochess_core::clock::{Cadence, TimeControl};
use femtochess_core::commands::Mode;
use femtochess_core::estimate::{self, Estimate};
use femtochess_core::game::Game;
use femtochess_core::interrupted::Interrupted;
use femtochess_core::preferences::{
    ColorChoice, Opponent, Preferences, SoundLevel, Speak, TimeFormat, TutorLevel, VINTAGE,
    VintageSpeed, VoiceCommands,
};
use femtochess_core::session::Aids;
use femtochess_core::{puzzle, repertoire};
use proptest::option;
use proptest::prelude::*;
use proptest::sample::{select, subsequence};
use shakmaty::{ByColor, Color, Position};

fn game_cadence() -> impl Strategy<Value = Cadence> {
    (1_u64..180, 0_u64..60).prop_map(|(m, s)| Cadence::Game(TimeControl::fischer(m, s)))
}

fn tournament() -> impl Strategy<Value = Cadence> {
    (1_u32..80, 1_u64..180, 1_u64..180, 0_u64..60)
        .prop_map(|(moves, base, then, s)| Cadence::tournament(moves, base, then, s))
}

fn move_time() -> impl Strategy<Value = Cadence> {
    (any::<bool>(), 1_u64..600).prop_map(|(average, s)| {
        let time = Duration::from_secs(s);
        if average {
            Cadence::MoveAverage(time)
        } else {
            Cadence::MoveTime(time)
        }
    })
}

fn cadence() -> impl Strategy<Value = Cadence> {
    prop_oneof![
        game_cadence(),
        tournament(),
        move_time(),
        (1_u32..40).prop_map(Cadence::Depth),
        (1_u32..1_000_000).prop_map(Cadence::Nodes),
    ]
}

/// The modes that are kept.
fn mode() -> impl Strategy<Value = Mode> {
    select(vec![
        Mode::Normal,
        Mode::Brain,
        Mode::Analysis,
        Mode::Kibitz,
        Mode::Observe,
        Mode::Ponder,
    ])
}

fn color() -> impl Strategy<Value = Color> {
    select(vec![Color::White, Color::Black])
}

/// A file's name on the card, or a computer's: any text but a path.
fn name() -> impl Strategy<Value = String> {
    any::<String>().prop_filter("a name", |name| {
        !name.is_empty()
            && !name.contains('/')
            && !name.contains("..")
            && !["none", "off"].contains(&name.as_str())
    })
}

fn programs(most: usize) -> impl Strategy<Value = Vec<String>> {
    subsequence(VINTAGE.map(String::from).to_vec(), 0..=most)
}

prop_compose! {
    fn opponents()(
        opponent in select(vec![Opponent::HumanLike, Opponent::Strong, Opponent::Vintage]),
        vintage in select(VINTAGE.map(String::from).to_vec()),
        vintage_level in 1_u8..,
        vintage_module in "[a-z0-9_]{1,32}",
        vintage_speed in select(vec![VintageSpeed::Live, VintageSpeed::Real, VintageSpeed::Fast]),
        vintage_recent in programs(6),
        vintage_favourites in programs(40),
        elo in 600_u32..=2600,
        maia_follows in option::of(-200..=200),
        player_elo in option::of(600_u32..=2600),
        color in select(vec![ColorChoice::White, ColorChoice::Black, ColorChoice::Random]),
        computer in option::of((name(), any::<String>())),
    ) -> Preferences {
        Preferences {
            opponent, vintage, vintage_level, vintage_module, vintage_speed, vintage_recent,
            vintage_favourites, elo, maia_follows, player_elo, color, computer,
            ..Preferences::default()
        }
    }
}

prop_compose! {
    fn games()(
        cadence in cadence(),
        custom in (
            option::of(game_cadence()),
            option::of(tournament()),
            option::of(move_time()),
            option::of((1_u32..40).prop_map(Cadence::Depth)),
            option::of((1_u32..9999).prop_map(Cadence::Nodes)),
        ),
        book in option::of(name()),
        human_time: bool,
        mode in mode(),
        tutor in select(TutorLevel::ALL.to_vec()),
        rest in opponents(),
    ) -> Preferences {
        let mut custom_times = [None; 5];
        for time in [custom.0, custom.1, custom.2, custom.3, custom.4].into_iter().flatten() {
            custom_times[time.mode()] = Some(time);
        }
        Preferences { cadence, custom_times, book, human_time, mode, tutor, ..rest }
    }
}

prop_compose! {
    fn preferences()(
        sound in select(vec![SoundLevel::Off, SoundLevel::Essential, SoundLevel::All]),
        voice in option::of(name()),
        speak in select(vec![Speak::Opponent, Speak::Both]),
        voice_commands in select(vec![VoiceCommands::Off, VoiceCommands::Touch]),
        online_rated: bool,
        ai_level in 1_u8..=8,
        time_zone in select(vec!["Europe/Paris", "America/New_York", "Asia/Kolkata"]),
        clock_at_rest in option::of(1_u8..=60),
        screen_off in option::of(1_u8..=60),
        time_in_bar: bool,
        time_format in select(vec![TimeFormat::Auto, TimeFormat::H24, TimeFormat::H12]),
        language in any::<String>().prop_filter("a language", |l| !l.is_empty()),
        rest in games(),
    ) -> Preferences {
        Preferences {
            sound, voice, speak, voice_commands, online_rated, ai_level, time_zone: time_zone.into(),
            clock_at_rest, screen_off, time_in_bar, time_format, language, ..rest
        }
    }
}

const GAME: &[u8] = b"1. e4 e5 (1... c5 2. Nf3 d6 3. d4) 2. Nf3 Nc6 (2... d6 3. d4) 3. Bc4 Bc5 \
    (3... Nf6 4. d3) 4. c3 *";

proptest! {
    #[test]
    fn preferences_come_back(prefs in preferences()) {
        let (read, problems) = Preferences::from_toml(&prefs.to_toml());
        prop_assert_eq!(read, prefs);
        prop_assert!(problems.is_empty(), "{:?}", problems);
    }

    #[test]
    fn a_rating_comes_back(
        games in prop::collection::vec((any::<String>(), 600_u32..2600, 0_u8..3), 0..15),
    ) {
        let mut estimate = Estimate::default();
        for (opponent, rating, half_points) in games {
            estimate.count(&estimate::Result {
                opponent,
                rating,
                deviation: estimate::MAIA_DEVIATION,
                score: f64::from(half_points) / 2.0,
            });
        }
        prop_assert_eq!(Estimate::from_toml(&estimate.to_toml()), (estimate, Vec::new()));
    }

    #[test]
    fn puzzles_come_back(
        guess in 400_u32..2600,
        done in prop::collection::vec(("[A-Za-z0-9]{5}", 400_u16..3000, any::<bool>()), 0..50),
        theme in option::of(any::<String>()),
        level in select(puzzle::Level::ALL.to_vec()),
        few: bool,
    ) {
        let mut progress = puzzle::Progress::new(guess);
        for (id, rating, solved) in done {
            progress.score(&id, rating, solved);
        }
        progress.theme = theme;
        progress.level = level;
        progress.few = few;
        let read = puzzle::Progress::from_toml(&progress.to_toml(), 1);
        prop_assert_eq!(read, (progress, Vec::new()));
    }

    #[test]
    fn openings_come_back(
        files in prop::collection::btree_map(any::<String>(), color(), 0..4),
        done in prop::collection::vec((0_usize..4, 0_usize..5, option::of(any::<bool>())), 0..20),
        book in option::of(any::<String>()),
        side in color(),
        shown: bool,
    ) {
        let tree = repertoire::Tree::read(GAME).expect("read");
        let mut progress = repertoire::Progress::default();
        let names: Vec<String> = files.keys().cloned().collect();
        for (name, side) in &files {
            progress.opened_for(name, &tree, *side);
        }
        for (file, line, how) in done {
            let Some(name) = names.get(file) else { continue };
            let lines = tree.lines(files[name]);
            let line = lines[line % lines.len()];
            match how {
                Some(known) => progress.score(name, line, known, &lines),
                None => progress.seen(name, line, &lines),
            }
        }
        progress.set_side(side, None);
        progress.shown = shown;
        progress.source = book
            .map(repertoire::Source::Book)
            .or_else(|| names.first().cloned().map(repertoire::Source::File));
        let read = repertoire::Progress::from_toml(&progress.to_toml());
        prop_assert_eq!(read, (progress, Vec::new()));
    }

    #[test]
    fn an_interrupted_game_comes_back(
        moves in prop::collection::vec(any::<prop::sample::Index>(), 1..60),
        human in color(),
        turned: bool,
        cadence in cadence(),
        mode in mode(),
        time in (0_u64..100_000_000, 0_u64..100_000_000),
        made in (0_u32..200, 0_u32..200),
        chosen: bool,
        aids in any::<[bool; 4]>(),
    ) {
        let mut game = Game::new();
        for m in &moves {
            let legal = game.current().legal_moves();
            if !legal.is_empty() {
                game.play(*m.get(&legal));
            }
        }
        let next = game.current().legal_moves().first().copied();
        let [hint, taken_back, switched, moved_now] = aids;
        let kept = Interrupted {
            game,
            human,
            orientation: if turned { Orientation::BlackBottom } else { Orientation::WhiteBottom },
            cadence,
            mode,
            time: ByColor {
                white: Duration::from_millis(time.0),
                black: Duration::from_millis(time.1),
            },
            moves: ByColor { white: made.0, black: made.1 },
            engine_move: next.filter(|_| chosen),
            aids: Aids { hint, taken_back, switched, moved_now },
        };
        let read = Interrupted::parse(&kept.to_text()).expect("a game");
        prop_assert_eq!(read.game.positions(), kept.game.positions());
        prop_assert_eq!(read.game.moves(), kept.game.moves());
        prop_assert_eq!(
            (read.human, read.orientation, read.cadence, read.mode, read.time, read.moves),
            (kept.human, kept.orientation, kept.cadence, kept.mode, kept.time, kept.moves)
        );
        prop_assert_eq!((read.engine_move, read.aids), (kept.engine_move, kept.aids));
    }
}
