//! The settings screens: a list of rows, and the sound and voice page.

use femtochess_core::books::Books;
use femtochess_core::preferences::{Preferences, SoundLevel, Speak};
use femtochess_lichess::service::Account;
use femtochess_platform::{Capabilities, Part};

use crate::{Choice, Command, Language, device, text};

/// The settings screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsScreen {
    List,
    /// The languages of the screens.
    Languages,
    Sound,
    /// The opening books, on this page.
    Books(usize),
    Wifi,
    /// The computers of the network, for their engines.
    Computers,
    /// The date and time.
    DateTime,
    /// The time zones, on a region's tab.
    TimeZones(femtochess_core::zones::Region),
    /// The time set by hand.
    SetTime,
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
    /// The current value, under the label; greyed, why.
    pub value: String,
    /// Under the value, on a line of its own: what a touch does (empty: none).
    pub hint: String,
    pub command: Command,
    /// Greyed when false: what it sets needs what the device lacks, or what the card lacks;
    /// its command does nothing.
    pub enabled: bool,
}

impl SettingsRow {
    pub(crate) fn new(label: impl Into<String>, value: String, command: Command) -> SettingsRow {
        SettingsRow {
            label: label.into(),
            value,
            hint: String::new(),
            command,
            enabled: true,
        }
    }

    /// Greyed, its value saying why, when `why` is some.
    fn unless(self, why: Option<String>) -> SettingsRow {
        match why {
            Some(why) => SettingsRow {
                value: why,
                enabled: false,
                ..self
            },
            None => self,
        }
    }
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

/// The voice, once the screens' language is `language`: kept if it speaks it, or if there is
/// none; else that language's voice of the same speaker (a man's, a woman's), else its other,
/// else none when the card has no voice of that language. Whether anything changed.
pub(crate) fn follow_language(
    prefs: &mut Preferences,
    language: Language,
    available: &[String],
) -> bool {
    let Some((code, _)) = prefs.voice.as_deref().and_then(parts) else {
        return false;
    };
    if code == language.code() {
        return false;
    }
    let (_, gender) = current(prefs);
    prefs.voice = [gender, VoiceGender::Man, VoiceGender::Woman]
        .iter()
        .map(|g| format!("{}-{}", language.code(), g.code()))
        .find(|name| available.contains(name));
    true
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

fn sound_name(lang: Language, level: SoundLevel) -> String {
    match level {
        SoundLevel::Off => text::sounds_off(lang),
        SoundLevel::Essential => text::essential(lang),
        SoundLevel::All => text::all(lang),
    }
}

fn choice(label: impl Into<String>, selected: bool, enabled: bool) -> Choice {
    Choice {
        label: label.into(),
        selected,
        enabled,
    }
}

/// The settings list. What needs a part the device lacks is greyed with the reason (the sound
/// and the voice without a loudspeaker; Wi-Fi, Lichess and the computers of the network without
/// Wi-Fi), and so are the opening books when the card has none; the preferences they show stay
/// as they are, to be used again on a device that has the part.
pub(crate) fn list_view(
    prefs: &Preferences,
    rating: &crate::PlayerRating,
    account: &Account,
    books: &Books,
    wifi: &femtochess_wifi::service::State,
    capabilities: &Capabilities,
    date_time: String,
) -> SettingsView {
    let lang = crate::language_of(prefs);
    let missing = |part| device::missing(lang, capabilities, part);
    let no_network = missing(Part::Wifi);
    let (language, gender) = current(prefs);
    let voice = match language {
        VoiceLanguage::Language(i) => {
            text::voice_summary(lang, VOICE_LANGUAGES[i].1, gender == VoiceGender::Woman)
        }
        VoiceLanguage::Off => text::no_voice(lang),
    };
    let lichess = match account {
        Account::SignedIn { user } => text::signed_in_as(lang, user),
        Account::Checking => text::checking(lang),
        _ => text::not_signed_in(lang),
    };
    // The books the card has; none without a card.
    let no_books = books
        .is_empty()
        .then(|| missing(Part::Card).unwrap_or_else(|| text::no_books_on_card(lang)));
    // The computer chosen stays chosen without the network: its name, and why it is not used.
    let computer = prefs.computer.as_ref().map(|c| c.1.as_str());
    let no_computer = no_network
        .as_deref()
        .map(|why| computer.map_or(why.to_string(), |name| text::kept_unused(lang, name, why)));
    SettingsView {
        title: text::settings(lang),
        rows: vec![
            SettingsRow::new(
                text::language(lang),
                lang.name().to_string(),
                Command::OpenLanguages,
            ),
            SettingsRow::new(
                text::sound_and_voice(lang),
                format!("{} · {voice}", sound_name(lang, prefs.sound)),
                Command::OpenSoundSettings,
            )
            .unless(missing(Part::AudioOut)),
            SettingsRow::new(
                text::maias_time(lang),
                if prefs.human_time {
                    text::human_time(lang)
                } else {
                    text::instant(lang)
                },
                Command::ToggleHumanTime,
            ),
            SettingsRow::new(
                text::opening_book(lang),
                crate::books::summary(lang, books, prefs),
                Command::OpenBooks,
            )
            .unless(no_books),
            SettingsRow::new(
                text::wifi(lang),
                crate::wifi::summary(lang, wifi),
                Command::OpenWifi,
            )
            .unless(no_network.clone()),
            SettingsRow::new(text::LICHESS, lichess, Command::OpenLichessAccount)
                .unless(no_network),
            SettingsRow::new(text::date_and_time(lang), date_time, Command::OpenDateTime),
            SettingsRow::new(
                text::mode(lang),
                text::mode_name(lang, prefs.mode),
                Command::NextMode,
            ),
            SettingsRow::new(
                text::your_rating(lang),
                text::rating_summary(lang, rating),
                Command::NextPlayerElo,
            ),
            SettingsRow::new(
                text::computer_engine(lang),
                computer.map_or_else(|| text::board_only(lang), str::to_string),
                Command::OpenComputers,
            )
            .unless(no_computer),
            SettingsRow::new(
                text::vintage_time(lang),
                text::vintage_speed(lang, prefs.vintage_speed),
                Command::NextVintageSpeed,
            ),
        ],
    }
}

/// The languages of the screens, each by its own name: under the one in use, that it is; under
/// the others, their names in it.
pub(crate) fn languages_view(lang: Language) -> SettingsView {
    SettingsView {
        title: text::language(lang),
        rows: Language::ALL
            .iter()
            .map(|&language| {
                let value = if language == lang {
                    text::language_in_use(lang)
                } else {
                    text::language_name(lang, language)
                };
                SettingsRow::new(language.name(), value, Command::SetLanguage(language))
            })
            .collect(),
    }
}

pub(crate) fn sound_view(lang: Language, prefs: &Preferences, available: &[String]) -> SoundView {
    let (language, gender) = current(prefs);
    let has = |code: &str, g: VoiceGender| available.contains(&format!("{code}-{}", g.code()));
    let has_language = |code: &str| has(code, VoiceGender::Man) || has(code, VoiceGender::Woman);
    let voiced = language != VoiceLanguage::Off;
    let code = match language {
        VoiceLanguage::Language(i) => VOICE_LANGUAGES[i].0,
        VoiceLanguage::Off => "",
    };
    let mut languages = vec![choice(text::voice_off(lang), !voiced, true)];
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
        title: text::sound_and_voice(lang),
        sounds_label: text::sounds(lang),
        sounds: [SoundLevel::Off, SoundLevel::Essential, SoundLevel::All]
            .iter()
            .map(|&level| choice(sound_name(lang, level), prefs.sound == level, true))
            .collect(),
        voice_label: text::voice(lang),
        languages,
        gender_label: text::speaker(lang),
        genders: [
            (VoiceGender::Man, text::man(lang)),
            (VoiceGender::Woman, text::woman(lang)),
        ]
        .into_iter()
        .map(|(g, label)| choice(label, voiced && gender == g, voiced && has(code, g)))
        .collect(),
        speak_label: text::moves_said(lang),
        speak: [
            (Speak::Opponent, text::opponents(lang)),
            (Speak::Both, text::both_sides(lang)),
        ]
        .into_iter()
        .map(|(s, label)| choice(label, prefs.speak == s, voiced))
        .collect(),
        try_voice: voiced.then(|| text::try_voice(lang)),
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
        assert_eq!(list.rows[0].value, "English");
        assert_eq!(list.rows[1].value, "Essential · English, a man's voice");
        assert_eq!(list.rows[2].value, "As a human would, from the clock");
        assert_eq!(list.rows[3].value, "None on the card");
        assert_eq!(list.rows[4].value, "Looking for your network…");
        assert_eq!(list.rows[5].value, "Connecting to Lichess…");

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

    /// The language's page lists the languages by their own names; one chosen, every screen
    /// is in it at once, and the voice follows it.
    #[test]
    fn chooses_the_language_and_the_voice_follows() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        // English and French voices on the card; French only a woman's.
        ui.set_voices(vec!["en-m".into(), "en-f".into(), "fr-f".into()]);
        let t = Duration::ZERO;
        ui.apply(&mut s, Command::OpenSettings, t);
        let View::Settings(list) = view(&s, &ui, "Maia", t) else {
            panic!("settings")
        };
        assert_eq!(
            (list.rows[0].label.as_str(), list.rows[0].value.as_str()),
            ("Language", "English")
        );
        ui.apply(&mut s, list.rows[0].command, t);
        let View::Settings(page) = view(&s, &ui, "Maia", t) else {
            panic!("languages")
        };
        let rows: Vec<(&str, &str)> = page
            .rows
            .iter()
            .map(|r| (r.label.as_str(), r.value.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                ("English", "In use"),
                ("Français", "French"),
                ("Deutsch", "German"),
                ("Nederlands", "Dutch"),
                ("Español", "Spanish"),
                ("Italiano", "Italian"),
            ]
        );

        // French: the list again, in French; the man's voice becomes the French woman's.
        let applied = ui.apply(&mut s, page.rows[1].command, t);
        assert!(applied.preferences_changed);
        assert_eq!(ui.preferences().language, "fr");
        assert_eq!(ui.preferences().voice.as_deref(), Some("fr-f"));
        let View::Settings(list) = view(&s, &ui, "Maia", t) else {
            panic!("settings")
        };
        assert_eq!(list.title, "Réglages");
        assert_eq!(
            (list.rows[0].label.as_str(), list.rows[0].value.as_str()),
            ("Langue", "Français")
        );

        // Dutch: no Dutch voice on the card, so none.
        ui.apply(&mut s, Command::SetLanguage(Language::Nl), t);
        assert_eq!(ui.preferences().voice, None);
        // English again: no voice stays no voice.
        ui.apply(&mut s, Command::SetLanguage(Language::En), t);
        assert_eq!(ui.preferences().voice, None);
        // A voice of the language chosen stays as it is.
        ui.apply(
            &mut s,
            Command::SetVoiceLanguage(VoiceLanguage::Language(0)),
            t,
        );
        ui.apply(&mut s, Command::SetVoiceGender(VoiceGender::Woman), t);
        let applied = ui.apply(&mut s, Command::SetLanguage(Language::En), t);
        assert!(!applied.preferences_changed);
        assert_eq!(ui.preferences().voice.as_deref(), Some("en-f"));
    }
}
