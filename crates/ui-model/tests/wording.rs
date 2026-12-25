//! The sentences that are composed of pieces, in the six languages: how they read is compared
//! with what was approved. A change of wording is seen here and in `tests/snapshots.rs`, and
//! nowhere else. To approve one: `INSTA_UPDATE=always cargo test -p femtochess-ui-model --test
//! wording`.

use std::time::Duration;

use femtochess_core::clock::{Cadence, TimeControl};
use femtochess_core::game::GameEnd;
use femtochess_core::preferences::Pace;
use femtochess_core::session::Note;
use femtochess_core::shakmaty::fen::Fen;
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{CastlingMode, Chess, Color};
use femtochess_platform::{DateTime, Part};
use femtochess_ui_model::text::{self, Language};
use femtochess_ui_model::{LinkStatus, language_of};

/// The sentences of every language, a line each.
fn all(sentences: fn(Language) -> Vec<String>) -> String {
    let mut lines = Vec::new();
    for language in Language::ALL {
        lines.push(format!("## {}", language.code()));
        // A no-break space is seen.
        let shown = sentences(language)
            .into_iter()
            .map(|sentence| sentence.replace('\u{a0}', "⍽"));
        lines.extend(shown);
    }
    lines.join("\n")
}

fn snapshot(name: &str, sentences: fn(Language) -> Vec<String>) {
    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_omit_expression(true);
    settings.bind(|| insta::assert_snapshot!(name, all(sentences)));
}

fn date(day: u8) -> DateTime {
    DateTime {
        year: 2026,
        month: 12,
        day,
        hour: 14,
        minute: 32,
        second: 0,
    }
}

#[test]
fn dates_and_times() {
    snapshot("wording-dates", |lang| {
        let mut shown: Vec<String> = [1, 13, 14, 15, 16, 17, 18, 19]
            .iter()
            .map(|&day| {
                let t = date(day);
                let (short, long) = (text::short_date(lang, &t), text::long_date(lang, &t));
                format!("{short} | {long} | {}", text::full_date(lang, &t))
            })
            .collect();
        for twelve in [false, true] {
            let (time, suffix) = text::time_of_day(lang, &date(16), twelve);
            shown.push(format!("{time} {suffix}"));
        }
        let months: Vec<String> = (1..=12).map(|m| text::month_short(lang, m)).collect();
        shown.push(months.join(" "));
        shown.push(text::time_fields(lang).join(" "));
        shown
    });
}

#[test]
fn a_games_sentences() {
    snapshot("wording-game", |lang| {
        let mut shown = vec![
            text::interrupted_detail(lang, 12, Color::White),
            text::interrupted_detail(lang, 12, Color::Black),
            text::games(lang, 1),
            text::games(lang, 12_345),
            text::percent(lang, 37.5),
            text::maker_programs(lang, 1, 0),
            text::maker_programs(lang, 41, 22),
            text::vintage_level(lang, 3, Pace::Move(20)),
            text::cadence(lang, &Cadence::Depth(12)),
            text::cadence(lang, &Cadence::MoveTime(Duration::from_secs(5))),
            text::clock_modes(lang).join(" "),
        ];
        for count in [1, 3] {
            shown.push(text::note(lang, Note::TakenBack(count)));
        }
        for pace in [
            Pace::Move(120),
            Pace::Moves(40, 120),
            Pace::Moves(1, 30),
            Pace::Game(5),
        ] {
            shown.push(text::vintage_pace(lang, pace));
        }
        let speeds = [0, 1, 3, 10, 30]
            .map(|minutes| text::speed(lang, TimeControl::fischer(minutes, 0)))
            .join(" ");
        shown.push(speeds);
        let winner = Color::White;
        for end in [GameEnd::Checkmate { winner }, GameEnd::Stalemate] {
            shown.push(text::game_end(lang, end, Color::Black));
        }
        shown
    });
}

/// The engine's move said in words.
#[test]
fn moves_said_in_words() {
    snapshot("wording-moves", |lang| {
        [
            (
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
                "g1f3",
            ),
            (
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
                "e2e4",
            ),
            ("4k3/1P6/8/8/8/8/8/4K3 w - - 0 1", "b7b8r"),
            ("r3k3/8/8/8/8/8/8/4K2R w K - 0 1", "e1g1"),
            ("4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1", "e4d5"),
            ("4k3/8/8/3p4/8/2N5/8/4K3 w - - 0 1", "c3d5"),
            ("k7/8/1K6/8/8/8/8/7R w - - 0 1", "h1h8"),
        ]
        .map(|(fen, uci)| {
            let position: Chess = fen
                .parse::<Fen>()
                .expect("FEN")
                .into_position(CastlingMode::Standard)
                .expect("legal");
            let m = uci.parse::<UciMove>().expect("UCI").to_move(&position);
            text::spoken(lang, &position, m.expect("legal"))
        })
        .to_vec()
    });
}

#[test]
fn the_devices_sentences() {
    snapshot("wording-device", |lang| {
        let mut shown: Vec<String> = Part::ALL
            .iter()
            .flat_map(|&part| {
                [
                    text::part_absent(lang, part),
                    text::part_failed(lang, part),
                    text::part_absent_short(lang, part),
                    text::part_failed_short(lang, part),
                ]
            })
            .collect();
        let absent = text::part_absent(lang, Part::Wifi);
        shown.push(text::kept_unused(lang, "Study PC", &absent));
        for bluetooth in [false, true] {
            let status = LinkStatus::WaitingOnDevice { bluetooth };
            shown.push(text::link_status(lang, &status));
        }
        shown
    });
}

/// A language the device does not have is English.
#[test]
fn an_unknown_language_is_english() {
    let prefs = femtochess_core::preferences::Preferences {
        language: "xx".into(),
        ..femtochess_core::preferences::Preferences::default()
    };
    assert_eq!(language_of(&prefs), Language::En);
}
