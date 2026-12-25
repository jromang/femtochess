//! What the samples (`femtochess_ui_model::samples`) do not reach: the samples' views altered, so
//! that each part of each screen is drawn once; and the recorder's screens, which are not the
//! model's.

use std::collections::BTreeMap;

use femtochess_ui_model::{
    Action, Choice, Command, HeardLine, HeardMark, Language, Light, Qr, RowSide, Told, Tone, View,
    VintageItem, VintageRow, VintageScreen, VoiceView, WhoView, samples,
};

/// A picture's name, and the view it shows.
type State = (&'static str, View);

/// The view a sample shows, altered.
struct Samples(BTreeMap<&'static str, View>);

macro_rules! altered {
    ($samples:expr, $sample:literal, $kind:ident, |$v:ident| $change:block) => {{
        let mut view = $samples.0[$sample].clone();
        let View::$kind($v) = &mut view else {
            panic!("{} should be a view of this kind", $sample)
        };
        $change
        view
    }};
}

/// Every altered view, in `language`.
pub(crate) fn states(language: Language) -> Vec<State> {
    let samples = Samples(samples::views(language).collect());
    let mut states = home(&samples);
    states.extend(play(&samples));
    states.extend(before_a_game(&samples, language));
    states.extend(vintage(&samples));
    states.extend(study(&samples));
    states.extend(settings(&samples, language));
    states.extend(voice(language));
    states
}

fn text(text: &str) -> String {
    text.into()
}

fn home(samples: &Samples) -> Vec<State> {
    vec![
        (
            "home-no-board",
            altered!(samples, "home", Home, |v| {
                v.can_set_up = false;
                v.bar.board = Light::Off;
                v.bar.wifi = Light::Off;
                v.bar.bluetooth = Light::On;
                v.tiles[2].enabled = false;
            }),
        ),
        (
            "home-named",
            altered!(samples, "home", Home, |v| {
                v.bar.title = text("FemtoChess");
                v.bar.time.clear();
                v.bar.date.clear();
                v.bar.board = Light::Hidden;
                v.bar.wifi = Light::Hidden;
                v.bar.bluetooth = Light::Hidden;
            }),
        ),
        (
            "rest-12-hours",
            altered!(samples, "rest", Rest, |v| {
                v.time = text("12:32");
                v.suffix = text("p. m.");
            }),
        ),
        (
            "rest-unknown",
            altered!(samples, "rest", Rest, |v| {
                v.known = false;
                v.time = text("--:--");
                v.set_by_hand = Some(v.hint.clone());
            }),
        ),
        (
            "rest-unknown-alone",
            altered!(samples, "rest", Rest, |v| {
                v.known = false;
                v.time = text("--:--");
                v.set_by_hand = Some(v.hint.clone());
                v.hint.clear();
            }),
        ),
    ]
}

fn play(samples: &Samples) -> Vec<State> {
    let told = |text: &str, counted, open| {
        Some(Told {
            text: text.into(),
            counted,
            open,
        })
    };
    vec![
        (
            "game-counted",
            altered!(samples, "game-over", Game, |v| {
                v.rating = told("1480? → 1519?", true, true);
            }),
        ),
        (
            "game-not-counted",
            altered!(samples, "game-over", Game, |v| {
                v.rating = told(&v.detail, false, false);
            }),
        ),
        (
            "game-who",
            altered!(samples, "game-over", Game, |v| {
                v.rating = told("1480? → 1519?", true, true);
                v.who = Some(WhoView {
                    title: v.caption.clone(),
                    detail: v.detail.clone(),
                    me: v.you.name.clone(),
                    guest: v.opponent.name.clone(),
                });
            }),
        ),
        (
            "more-guest",
            altered!(samples, "more", Game, |v| {
                for row in &mut v.menu {
                    row.on = row.on.map(|on| !on);
                }
            }),
        ),
        (
            "engine-move-news",
            altered!(samples, "engine-move", EngineMove, |v| {
                v.news = v.title.clone();
            }),
        ),
        (
            "engine-move-online",
            altered!(samples, "engine-move", EngineMove, |v| {
                v.undo = None;
            }),
        ),
        (
            "phone-app-quiet",
            altered!(samples, "phone-app", PhoneApp, |v| {
                v.board.arrow = None;
                v.asks.clear();
                v.from.clear();
                v.to.clear();
            }),
        ),
    ]
}

/// New game, its clock and Lichess's screens.
fn before_a_game(samples: &Samples, language: Language) -> Vec<State> {
    vec![
        (
            "new-game-offline",
            altered!(samples, "new-game", NewGame, |v| {
                v.online.clear();
                v.player = text("you 1720");
                v.can_start = false;
            }),
        ),
        (
            "new-game-module",
            altered!(samples, "new-game-vintage", NewGame, |v| {
                v.program_module = text("Mephisto MM IV");
            }),
        ),
        (
            "new-game-no-rom",
            altered!(samples, "new-game-vintage", NewGame, |v| {
                v.program_level.clear();
                v.program_pace.clear();
                v.program_note = language.text("voice-distance");
                v.program_missing = true;
                v.can_start = false;
                if let Some(machine) = &mut v.machine {
                    machine.missing = true;
                }
            }),
        ),
        (
            "clock-own",
            altered!(samples, "clock", Clock, |v| {
                for tile in &mut v.tiles {
                    tile.selected = false;
                }
                v.custom.selected = true;
                v.custom.label = text("25+10");
            }),
        ),
        (
            "clock-custom-value",
            altered!(samples, "clock-custom", Custom, |v| {
                v.choices.clear();
            }),
        ),
        (
            "lichess-lobby-problem",
            altered!(samples, "lichess-lobby", Lobby, |v| {
                v.problem = true;
            }),
        ),
        (
            "lichess-challenge-sent",
            altered!(samples, "lichess-seeking", Seeking, |v| {
                v.cancel = None;
            }),
        ),
    ]
}

/// The rows of a list, each with one of the things a row has at its right.
fn machines() -> Vec<VintageItem> {
    let star = |on| RowSide::Star {
        on,
        command: Command::ToggleFavourite(0),
    };
    let sides = [
        RowSide::Chosen,
        RowSide::Versions(3),
        star(true),
        star(false),
        RowSide::More,
        RowSide::None,
    ];
    let rows = sides.into_iter().enumerate().map(|(i, side)| {
        VintageItem::Row(VintageRow {
            name: format!("Super Expert C {i}.6"),
            detail: text("1990 · D. Kittinger"),
            elo: format!("≈20{i}0"),
            side,
            selected: i == 0,
            missing: i % 2 == 1,
            command: Command::PickVintage(0),
        })
    });
    let mut items: Vec<VintageItem> = rows.collect();
    items.insert(2, VintageItem::Heading(text("1990")));
    items
}

fn vintage(samples: &Samples) -> Vec<State> {
    vec![
        (
            "vintage-strength",
            altered!(samples, "vintage-picker", Vintage, |v| {
                for (i, tab) in v.tabs.iter_mut().enumerate() {
                    tab.selected = i == 1;
                }
                v.near = text("near");
                v.elo = text("1900");
                v.elo_unit = text("Elo");
                v.items = machines();
            }),
        ),
        (
            "vintage-maker",
            altered!(samples, "vintage-picker", Vintage, |v| {
                v.screen = VintageScreen::Maker;
                v.title = text("Hegener + Glaser");
                v.tabs.clear();
                v.items = machines().split_off(2);
                let note = "FemtoChess is not affiliated with the makers of these machines.";
                v.items.insert(2, VintageItem::Note(text(note)));
            }),
        ),
        (
            "vintage-versions",
            altered!(samples, "vintage-picker", Vintage, |v| {
                v.screen = VintageScreen::Versions;
                v.title = text("Super Expert C");
                v.status.clear();
                v.tabs.clear();
                v.items = machines();
                v.items.truncate(2);
            }),
        ),
    ]
}

fn study(samples: &Samples) -> Vec<State> {
    let action = |label: &str| Action {
        label: label.into(),
        command: Command::Home,
    };
    vec![
        (
            "tutor-better",
            altered!(samples, "tutor-verdict", Tutor, |v| {
                v.mark = text("??");
                v.threat = false;
                v.players = v.reason.clone();
            }),
        ),
        (
            "replay-on-the-board",
            altered!(samples, "replay-stepped", Replay, |v| {
                v.tone = Tone::Play;
                v.headline = text("♞xe5");
                v.from_to = text("c6 → e5");
                v.mark = text("?!");
                v.steps = None;
                v.board.arrow = Some(((2.5, 2.5), (4.5, 3.5)));
            }),
        ),
        (
            "replay-commented",
            altered!(samples, "replay-stepped", Replay, |v| {
                v.headline = text("12.♖axd1+");
                v.mark = text("??");
                v.about = text("4.♘g5");
                v.main = None;
            }),
        ),
        (
            "puzzle-solved",
            altered!(samples, "replay-stepped", Replay, |v| {
                v.tone = Tone::Good;
                v.steps = None;
                v.main = Some(1);
                v.actions = vec![action("Again"), action("Next"), action("Analyse")];
            }),
        ),
        (
            "puzzles-none",
            altered!(samples, "puzzles", Training, |v| {
                v.note = format!("{}: {}", v.title, v.subject);
            }),
        ),
    ]
}

fn settings(samples: &Samples, language: Language) -> Vec<State> {
    vec![
        (
            "settings-lacking",
            altered!(samples, "settings", Settings, |v| {
                v.rows[1].enabled = false;
                v.rows[2].value.clear();
                let value = v.rows[3].value.clone();
                v.rows[3].hint = value;
            }),
        ),
        (
            "sound-no-voice",
            altered!(samples, "sound", Sound, |v| {
                v.try_voice = match v.try_voice {
                    Some(_) => None,
                    None => Some(v.title.clone()),
                };
            }),
        ),
        (
            "updates-failed",
            altered!(samples, "updates-available", Updates, |v| {
                v.problem = true;
                for (i, row) in v.rows.iter_mut().enumerate() {
                    row.ticked = Some(i % 2 == 0);
                }
                v.rows[1].value.clear();
            }),
        ),
        (
            "rating-games",
            altered!(samples, "rating", Rating, |v| {
                v.headline = text("1519?");
                v.start_over = language.text("rating-start-over");
                v.games = vec![
                    (text("Maia 1500"), text("1–0"), text("+39")),
                    (
                        text("Fidelity Elite Avant Garde, version 11"),
                        text("½–½"),
                        text("−4"),
                    ),
                ];
            }),
        ),
        (
            "rating-by-hand",
            altered!(samples, "rating", Rating, |v| {
                v.headline = text("1500");
                v.by_hand = true;
            }),
        ),
    ]
}

/// The recorder's screens (`crates/voice-recorder`).
fn voice(language: Language) -> Vec<State> {
    let progress = || Some((language.text("voice-title"), text("61/89"), 0.68));
    let choice = |id: &str, selected| Choice {
        label: language.text(id),
        selected,
        enabled: true,
    };
    let bar = |ids: &[&str]| ids.iter().map(|id| language.text(id)).collect();
    let views = [
        (
            "voice-questions",
            VoiceView {
                title: language.text("voice-you"),
                choices: vec![
                    (
                        language.text("voice-native"),
                        vec![choice("voice-yes", true), choice("voice-no", false)],
                    ),
                    (
                        language.text("voice-gender"),
                        vec![
                            choice("voice-woman", false),
                            choice("voice-man", false),
                            choice("voice-skip", true),
                        ],
                    ),
                ],
                main: language.text("voice-next"),
                ..VoiceView::default()
            },
        ),
        (
            "voice-agreement",
            VoiceView {
                title: language.text("voice-agreement"),
                text: language.text("voice-agree"),
                note: language.text("voice-problem"),
                problem: true,
                switch: Some((language.text("voice-publish"), true)),
                main: language.text("voice-accept"),
                ..VoiceView::default()
            },
        ),
        (
            "voice-line",
            VoiceView {
                progress: progress(),
                line: text("Foxtrot 3"),
                said: text("foxtrot three"),
                level: Some(0.6),
                bar: bar(&["voice-redo", "voice-pause", "voice-next"]),
                ..VoiceView::default()
            },
        ),
        (
            "voice-talk",
            VoiceView {
                progress: progress(),
                talk: language.text("voice-agree"),
                ..VoiceView::default()
            },
        ),
        ("voice-review", review(language)),
        (
            "voice-paused",
            VoiceView {
                progress: progress(),
                headline: language.text("voice-paused"),
                note: language.text("voice-paused-text"),
                switch: Some((language.text("voice-publish"), false)),
                recordings: vec![text("Foxtrot 3"), text("Knight takes echo 5")],
                listen: language.text("voice-listen"),
                bar: bar(&["voice-play", "voice-erase", "voice-carry-on"]),
                ..VoiceView::default()
            },
        ),
        (
            "voice-thanks",
            VoiceView {
                title: language.text("voice-thanks"),
                said: language.text("voice-send"),
                file: Some((text("voice/en-4f1c22ab90.zip"), text("17.1 MB"))),
                qr: Qr::new("https://femtochess.discourse.group/t/22"),
                main: language.text("voice-play"),
                ..VoiceView::default()
            },
        ),
    ];
    views
        .into_iter()
        .map(|(name, view)| (name, View::Voice(Box::new(view))))
        .collect()
}

/// A part heard again: more lines than the screen holds, the one that sounds in sight.
fn review(language: Language) -> VoiceView {
    let marks = [
        HeardMark::Heard,
        HeardMark::Bad,
        HeardMark::Now,
        HeardMark::None,
    ];
    let heard = (0..12).map(|i| HeardLine {
        text: format!("Foxtrot {}", i + 1),
        mark: marks[i % marks.len()],
        why: match marks[i % marks.len()] {
            HeardMark::Bad => language.text("voice-too-loud"),
            _ => String::new(),
        },
    });
    VoiceView {
        title: language.text("voice-reviewing"),
        heard: heard.collect(),
        heard_at: 6,
        bar: vec![
            language.text("voice-stop"),
            language.text("voice-all-good"),
            language.text("voice-redo"),
        ],
        ..VoiceView::default()
    }
}
