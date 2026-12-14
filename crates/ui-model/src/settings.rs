//! The settings screens: a list of rows, and the sound and voice page.

use femtochess_core::books::Books;
use femtochess_core::preferences::{Preferences, SoundLevel, Speak};
use femtochess_lichess::service::Account;

use crate::{Choice, Command, text};

/// The settings screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsScreen {
    List,
    Sound,
    /// The opening books, on this page.
    Books(usize),
    Wifi,
    /// The computers of the network, for their engines.
    Computers,
}

/// The voices' languages, in the order of the screen; the voices' names start with their code.
pub const VOICE_LANGUAGES: [(&str, &str); 3] =
    [("en", "English"), ("fr", "Français"), ("de", "Deutsch")];

/// A voice's language, as the screen offers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceLanguage {
    Off,
    /// One of [`VOICE_LANGUAGES`], by its position.
    Language(usize),
}

/// A man's or a woman's voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceGender {
    Man,
    Woman,
}

impl VoiceGender {
    fn code(self) -> &'static str {
        match self {
            VoiceGender::Man => "m",
            VoiceGender::Woman => "f",
        }
    }
}

/// A row of the settings list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsRow {
    pub label: String,
    /// The current value, under the label.
    pub value: String,
    pub command: Command,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsView {
    pub title: String,
    pub rows: Vec<SettingsRow>,
}

/// The sound and voice page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundView {
    pub title: String,
    pub sounds_label: String,
    pub sounds: Vec<Choice>,
    pub voice_label: String,
    pub languages: Vec<Choice>,
    pub gender_label: String,
    pub genders: Vec<Choice>,
    pub speak_label: String,
    pub speak: Vec<Choice>,
    /// Says a sample move; none without a voice.
    pub try_voice: Option<String>,
}

/// The parts of a voice's name: "fr-m" is French, a man's voice.
fn parts(voice: &str) -> Option<(&str, &str)> {
    voice.split_once('-')
}

/// The voice the preferences name, as language and gender.
fn current(prefs: &Preferences) -> (VoiceLanguage, VoiceGender) {
    let Some((lang, gender)) = prefs.voice.as_deref().and_then(parts) else {
        return (VoiceLanguage::Off, VoiceGender::Man);
    };
    let language = VOICE_LANGUAGES
        .iter()
        .position(|&(code, _)| code == lang)
        .map_or(VoiceLanguage::Off, VoiceLanguage::Language);
    let gender = if gender == "f" {
        VoiceGender::Woman
    } else {
        VoiceGender::Man
    };
    (language, gender)
}

/// The voice for `language` and `gender` among `available`: that one, else the language's other
/// voice; `None` if the language has none.
pub(crate) fn choose(
    language: VoiceLanguage,
    gender: VoiceGender,
    available: &[String],
) -> Option<String> {
    let VoiceLanguage::Language(i) = language else {
        return None;
    };
    let code = VOICE_LANGUAGES.get(i)?.0;
    [gender, VoiceGender::Man, VoiceGender::Woman]
        .iter()
        .map(|g| format!("{code}-{}", g.code()))
        .find(|name| available.contains(name))
}

/// Changes the voice's language; whether anything changed.
pub(crate) fn set_language(
    prefs: &mut Preferences,
    language: VoiceLanguage,
    available: &[String],
) -> bool {
    let (_, gender) = current(prefs);
    let voice = match language {
        VoiceLanguage::Off => None,
        _ => match choose(language, gender, available) {
            Some(voice) => Some(voice),
            None => return false,
        },
    };
    let changed = prefs.voice != voice;
    prefs.voice = voice;
    changed
}

/// Changes the voice's gender, in its language; whether anything changed.
pub(crate) fn set_gender(
    prefs: &mut Preferences,
    gender: VoiceGender,
    available: &[String],
) -> bool {
    let (language, _) = current(prefs);
    let Some(code) = (match language {
        VoiceLanguage::Language(i) => VOICE_LANGUAGES.get(i).map(|&(code, _)| code),
        VoiceLanguage::Off => None,
    }) else {
        return false;
    };
    let voice = format!("{code}-{}", gender.code());
    if !available.contains(&voice) || prefs.voice.as_deref() == Some(voice.as_str()) {
        return false;
    }
    prefs.voice = Some(voice);
    true
}

fn sound_name(level: SoundLevel) -> &'static str {
    match level {
        SoundLevel::Off => text::OFF,
        SoundLevel::Essential => text::ESSENTIAL,
        SoundLevel::All => text::ALL,
    }
}

fn choice(label: &str, selected: bool, enabled: bool) -> Choice {
    Choice {
        label: label.to_string(),
        selected,
        enabled,
    }
}

pub(crate) fn list_view(
    prefs: &Preferences,
    rating: &crate::PlayerRating,
    account: &Account,
    books: &Books,
    wifi: &femtochess_wifi::service::State,
) -> SettingsView {
    let (language, gender) = current(prefs);
    let voice = match language {
        VoiceLanguage::Language(i) => {
            text::voice_summary(VOICE_LANGUAGES[i].1, gender == VoiceGender::Woman)
        }
        VoiceLanguage::Off => text::NO_VOICE.to_string(),
    };
    let lichess = match account {
        Account::SignedIn { user } => text::signed_in_as(user),
        Account::Checking => text::CHECKING.to_string(),
        _ => text::NOT_SIGNED_IN.to_string(),
    };
    SettingsView {
        title: text::SETTINGS.to_string(),
        rows: vec![
            SettingsRow {
                label: text::SOUND_AND_VOICE.to_string(),
                value: format!("{} · {voice}", sound_name(prefs.sound)),
                command: Command::OpenSoundSettings,
            },
            SettingsRow {
                label: text::MAIAS_TIME.to_string(),
                value: if prefs.human_time {
                    text::HUMAN_TIME
                } else {
                    text::INSTANT
                }
                .to_string(),
                command: Command::ToggleHumanTime,
            },
            SettingsRow {
                label: text::OPENING_BOOK.to_string(),
                value: if books.is_empty() {
                    text::NO_BOOKS_ON_CARD.to_string()
                } else {
                    crate::books::summary(books, prefs)
                },
                command: Command::OpenBooks,
            },
            SettingsRow {
                label: text::WIFI.to_string(),
                value: crate::wifi::summary(wifi),
                command: Command::OpenWifi,
            },
            SettingsRow {
                label: text::LICHESS.to_string(),
                value: lichess,
                command: Command::OpenLichessAccount,
            },
            SettingsRow {
                label: text::MODE.to_string(),
                value: text::mode_name(prefs.mode).to_string(),
                command: Command::NextMode,
            },
            SettingsRow {
                label: text::YOUR_RATING.to_string(),
                value: text::rating_summary(rating),
                command: Command::NextPlayerElo,
            },
            SettingsRow {
                label: text::COMPUTER_ENGINE.to_string(),
                value: prefs
                    .computer
                    .as_ref()
                    .map_or(text::BOARD_ONLY.to_string(), |c| c.1.clone()),
                command: Command::OpenComputers,
            },
            SettingsRow {
                label: text::VINTAGE_TIME.to_string(),
                value: text::vintage_speed(prefs.vintage_speed).to_string(),
                command: Command::NextVintageSpeed,
            },
        ],
    }
}

pub(crate) fn sound_view(prefs: &Preferences, available: &[String]) -> SoundView {
    let (language, gender) = current(prefs);
    let has = |code: &str, g: VoiceGender| available.contains(&format!("{code}-{}", g.code()));
    let has_language = |code: &str| has(code, VoiceGender::Man) || has(code, VoiceGender::Woman);
    let voiced = language != VoiceLanguage::Off;
    let code = match language {
        VoiceLanguage::Language(i) => VOICE_LANGUAGES[i].0,
        VoiceLanguage::Off => "",
    };
    let mut languages = vec![choice(text::OFF, !voiced, true)];
    languages.extend(
        VOICE_LANGUAGES
            .iter()
            .enumerate()
            .map(|(i, &(code, name))| {
                choice(
                    name,
                    language == VoiceLanguage::Language(i),
                    has_language(code),
                )
            }),
    );
    SoundView {
        title: text::SOUND_AND_VOICE.to_string(),
        sounds_label: text::SOUNDS.to_string(),
        sounds: [SoundLevel::Off, SoundLevel::Essential, SoundLevel::All]
            .iter()
            .map(|&level| choice(sound_name(level), prefs.sound == level, true))
            .collect(),
        voice_label: text::VOICE.to_string(),
        languages,
        gender_label: text::SPEAKER.to_string(),
        genders: [
            (VoiceGender::Man, text::MAN),
            (VoiceGender::Woman, text::WOMAN),
        ]
        .iter()
        .map(|&(g, label)| choice(label, voiced && gender == g, voiced && has(code, g)))
        .collect(),
        speak_label: text::MOVES_SAID.to_string(),
        speak: [
            (Speak::Opponent, text::OPPONENTS),
            (Speak::Both, text::BOTH_SIDES),
        ]
        .iter()
        .map(|&(s, label)| choice(label, prefs.speak == s, voiced))
        .collect(),
        try_voice: voiced.then(|| text::TRY.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Ui, View, view};
    use femtochess_core::preferences::Opponent;
    use femtochess_core::session::{Session, Settings};
    use std::time::Duration;

    /// The vintage machines' row, the last: always on by default, then real time, then as fast
    /// as possible, in turn.
    #[test]
    fn turns_the_vintage_machines_speed() {
        use femtochess_core::preferences::VintageSpeed;
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        let t = Duration::ZERO;
        ui.apply(&mut s, Command::OpenNewGame, t);
        ui.apply(&mut s, Command::OpenSettings, t);
        let row = |ui: &Ui, s: &Session| {
            let View::Settings(list) = view(s, ui, "Maia", t) else {
                panic!("settings")
            };
            list.rows.last().cloned().expect("a row")
        };
        let first = row(&ui, &s);
        assert_eq!(first.label, "Vintage machines");
        assert_eq!(first.value, "Always on, thinking on your time");
        for (speed, value) in [
            (VintageSpeed::Real, "Real time, off on your time"),
            (VintageSpeed::Fast, "As fast as possible"),
            (VintageSpeed::Live, "Always on, thinking on your time"),
        ] {
            assert!(ui.apply(&mut s, first.command, t).preferences_changed);
            assert_eq!(ui.preferences().vintage_speed, speed);
            assert_eq!(row(&ui, &s).value, value);
        }
    }

    #[test]
    fn changes_the_sound_and_the_voice() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        // Only English and French voices on the card, and French only a woman's.
        ui.set_voices(vec!["en-m".into(), "en-f".into(), "fr-f".into()]);
        let t = Duration::ZERO;
        ui.apply(&mut s, Command::OpenNewGame, t);
        ui.apply(&mut s, Command::OpenSettings, t);
        let View::Settings(list) = view(&s, &ui, "Maia", t) else {
            panic!("settings")
        };
        assert_eq!(list.rows[0].value, "Essential · English, a man's voice");
        assert_eq!(list.rows[1].value, "As a human would, from the clock");
        assert_eq!(list.rows[2].value, "None on the card");
        assert_eq!(list.rows[3].value, "Looking for your network…");
        assert_eq!(list.rows[4].value, "Connecting to Lichess…");

        ui.apply(&mut s, Command::OpenSoundSettings, t);
        let View::Sound(page) = view(&s, &ui, "Maia", t) else {
            panic!("sound")
        };
        let enabled: Vec<bool> = page.languages.iter().map(|c| c.enabled).collect();
        assert_eq!(
            enabled,
            [true, true, true, false],
            "no German voice on the card"
        );
        assert!(page.languages[1].selected && page.genders[0].selected);

        // French: only a woman's voice, so that one; said at once.
        let applied = ui.apply(
            &mut s,
            Command::SetVoiceLanguage(VoiceLanguage::Language(1)),
            t,
        );
        assert!(applied.preferences_changed && applied.try_voice);
        assert_eq!(ui.preferences().voice.as_deref(), Some("fr-f"));
        let applied = ui.apply(&mut s, Command::SetVoiceGender(VoiceGender::Man), t);
        assert!(!applied.preferences_changed, "no French man's voice");
        // German is not on the card.
        let applied = ui.apply(
            &mut s,
            Command::SetVoiceLanguage(VoiceLanguage::Language(2)),
            t,
        );
        assert!(!applied.preferences_changed);

        let applied = ui.apply(&mut s, Command::SetSound(SoundLevel::All), t);
        assert!(applied.preferences_changed);
        ui.apply(&mut s, Command::SetSpeak(Speak::Both), t);
        let applied = ui.apply(&mut s, Command::SetVoiceLanguage(VoiceLanguage::Off), t);
        assert!(applied.preferences_changed && !applied.try_voice);
        let View::Sound(page) = view(&s, &ui, "Maia", t) else {
            panic!("sound")
        };
        assert!(page.languages[0].selected);
        assert!(page.genders.iter().all(|c| !c.enabled));
        assert_eq!(page.try_voice, None);
        assert_eq!(
            (ui.preferences().sound, ui.preferences().speak),
            (SoundLevel::All, Speak::Both)
        );

        // Back: the list, then the New game screen.
        ui.apply(&mut s, Command::CloseSettings, t);
        assert!(matches!(view(&s, &ui, "Maia", t), View::Settings(_)));
        ui.apply(&mut s, Command::CloseSettings, t);
        assert!(matches!(view(&s, &ui, "Maia", t), View::NewGame(_)));
    }
}
