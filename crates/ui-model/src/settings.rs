//! The settings screens: a list of rows, the language's and the voice's pages, and the sound
//! page.

use femtochess_core::preferences::{Preferences, SoundLevel, Speak, TutorLevel};
use femtochess_lichess::service::Account;
use femtochess_platform::Part;

use crate::{Choice, Command, Language, Ui, device, text};

/// The settings screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsScreen {
    List,
    Profiles,
    /// The languages of the screens.
    Languages,
    /// The tutor's levels.
    Tutor,
    /// The player's rating.
    Rating,
    /// The card's voices of the language.
    Voices,
    Sound,
    /// The opening books, on this page.
    Books(usize),
    Wifi,
    Web,
    /// The computers of the network, for their engines.
    Computers,
    /// The date and time.
    DateTime,
    /// The time zones, on a region's tab.
    TimeZones(femtochess_core::zones::Region),
    /// The time set by hand.
    SetTime,
    /// Lend your voice.
    Voice,
    /// The firmware's version and its updates.
    Updates,
}

/// A voice on the card, as its index describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardVoice {
    /// Its pack's name, which the preferences keep: "nl-dirkjan".
    pub pack: String,
    /// Its language's code: "nl".
    pub language: String,
    /// Its name, as the screen lists it: "Dirk-Jan".
    pub name: String,
    /// A woman's voice, or a man's, when its index says.
    pub woman: Option<bool>,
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
    pub(crate) fn unless(self, why: Option<String>) -> SettingsRow {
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
    pub speak_label: String,
    pub speak: Vec<Choice>,
    /// Says a sample move; none without a voice.
    pub try_voice: Option<String>,
}

/// The voices of the card in the language `code`, in the card's order (by their packs' names).
pub(crate) fn voices_in<'a>(
    available: &'a [CardVoice],
    code: &'a str,
) -> impl Iterator<Item = &'a CardVoice> + Clone {
    available.iter().filter(move |v| v.language == code)
}

/// The voice the preferences name, when it is on the card.
fn current<'a>(prefs: &Preferences, available: &'a [CardVoice]) -> Option<&'a CardVoice> {
    let pack = prefs.voice.as_deref()?;
    available.iter().find(|v| v.pack == pack)
}

/// The voice, once the screens' language is `language`: kept if it speaks it, or if there is
/// none; else the language's default voice: of the same speaker (a woman's, a man's) as the one
/// it replaces, else the language's first; none when the card has no voice of that language.
/// Whether anything changed.
pub(crate) fn follow_language(
    prefs: &mut Preferences,
    language: Language,
    available: &[CardVoice],
) -> bool {
    let Some(pack) = prefs.voice.as_deref() else {
        return false;
    };
    let old = available.iter().find(|v| v.pack == pack);
    // A voice not on the card is known by its name's language: "en-m", "en-al".
    let speaks = old.map_or_else(
        || pack.split('-').next().unwrap_or_default(),
        |v| v.language.as_str(),
    );
    if speaks == language.code() {
        return false;
    }
    let woman = old.and_then(|v| v.woman);
    let mut theirs = voices_in(available, language.code());
    prefs.voice = theirs
        .clone()
        .find(|v| woman.is_some() && v.woman == woman)
        .or_else(|| theirs.next())
        .map(|v| v.pack.clone());
    true
}

/// Chooses the voice: the language's `index`th, or none. Whether anything changed.
pub(crate) fn set_voice(
    prefs: &mut Preferences,
    index: Option<usize>,
    available: &[CardVoice],
) -> bool {
    let code = crate::language_of(prefs).code();
    let voice = match index {
        None => None,
        Some(i) => match voices_in(available, code).nth(i) {
            Some(v) => Some(v.pack.clone()),
            None => return false,
        },
    };
    let changed = prefs.voice != voice;
    prefs.voice = voice;
    changed
}

/// The voice's name, as the settings show it; "Off" without one.
fn voice_name(lang: Language, prefs: &Preferences, available: &[CardVoice]) -> String {
    match (current(prefs, available), &prefs.voice) {
        (Some(voice), _) => voice.name.clone(),
        // A pack the card does not have now: its name in the preferences.
        (None, Some(pack)) => pack.clone(),
        (None, None) => text::voice_off(lang),
    }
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

impl Ui {
    /// The screens' language: every screen is in it at once, and the voice follows it (that
    /// language's voice, or none when the card has none). Whether the preferences changed.
    pub fn set_language(&mut self, language: Language) -> bool {
        let code = language.code();
        let voice = follow_language(&mut self.prefs, language, &self.voices);
        let changed = voice || self.prefs.language != code;
        self.prefs.language = code.to_string();
        changed
    }
}

/// The settings list. What needs a part the device lacks is greyed with the reason (the sound
/// and the voice without a loudspeaker; Wi-Fi, Lichess and the computers of the network without
/// Wi-Fi), and so are the opening books when the card has none; the preferences they show stay
/// as they are, to be used again on a device that has the part.
#[expect(clippy::too_many_lines, reason = "to be split by #287")]
pub(crate) fn list_view(ui: &Ui) -> SettingsView {
    let (prefs, books, voices) = (&ui.prefs, &ui.books, ui.voices.as_slice());
    let (rating, date_time) = (ui.rating_row(), ui.date_time_summary());
    let lang = crate::language_of(prefs);
    let missing = |part| device::missing(lang, &ui.capabilities, part);
    let no_network = missing(Part::Wifi);
    // The voice: its name; none of the language on the card, that (the voice chosen is not
    // there either: its pack's name, "en-m", would mean nothing), and none says the moves.
    let unheard =
        current(prefs, voices).is_none() && voices_in(voices, lang.code()).next().is_none();
    let voice = if unheard {
        text::no_voices(lang)
    } else {
        voice_name(lang, prefs, voices)
    };
    let said = if prefs.voice.is_some() && !unheard {
        voice_name(lang, prefs, voices)
    } else {
        text::no_voice(lang)
    };
    let lichess = match &ui.lichess {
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
            SettingsRow::new(text::voice(lang), voice, Command::OpenVoices)
                .unless(missing(Part::AudioOut)),
            SettingsRow::new(
                text::sound_and_voice(lang),
                format!("{} · {said}", sound_name(lang, prefs.sound)),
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
                crate::wifi::summary(lang, ui),
                Command::OpenWifi,
            )
            .unless(no_network.clone()),
            SettingsRow::new(
                text::FEMTOCHESS_WEB,
                ui.web
                    .as_ref()
                    .map(|w| w.headline.clone())
                    .unwrap_or_default(),
                Command::OpenWeb,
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
            SettingsRow::new(text::your_rating(lang), rating, Command::OpenRating),
            SettingsRow::new(text::tutor(lang), tutor_summary(ui), Command::OpenTutor),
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
            SettingsRow::new(
                text::playing_profiles(lang),
                format!("{} / {}", ui.profiles().len(), crate::MAX_PROFILES),
                Command::OpenProfiles,
            )
            .unless(missing(Part::Card)),
        ]
        .into_iter()
        .chain(ui.voice_row())
        // The last: the firmware's version, and its updates.
        .chain([SettingsRow::new(
            text::updates(lang),
            crate::updates::summary(lang, &ui.updates),
            Command::OpenUpdates,
        )])
        .collect(),
    }
}

/// The tutor's level, and what it lacks for the game the preferences make: "Your mistakes · no
/// verdict against Maia".
fn tutor_summary(ui: &Ui) -> String {
    let prefs = &ui.prefs;
    let lang = crate::language_of(prefs);
    let level = text::tutor_level(lang, prefs.tutor);
    if prefs.tutor == TutorLevel::Off {
        return level;
    }
    let sources = crate::tutor::sources(ui.have(ui.plays(), prefs.mode));
    let lacks = match sources.judge {
        crate::tutor::Judge::Missing(why) => Some(text::tutor_row_missing(lang, Some(why))),
        _ if prefs.tutor == TutorLevel::Players
            && sources.share == crate::tutor::ShareFrom::Tree =>
        {
            Some(text::tutor_row_missing(lang, None))
        }
        _ => None,
    };
    match lacks {
        Some(why) => format!("{level} · {why}"),
        None => level,
    }
}

/// The tutor's levels: under the one in use, that it is; under the others, what they do.
pub(crate) fn tutor_view(lang: Language, prefs: &Preferences) -> SettingsView {
    SettingsView {
        title: text::tutor(lang),
        rows: TutorLevel::ALL
            .iter()
            .map(|&level| {
                let value = if level == prefs.tutor {
                    text::tutor_in_use(lang)
                } else {
                    text::tutor_about(lang, level)
                };
                SettingsRow::new(
                    text::tutor_level(lang, level),
                    value,
                    Command::SetTutor(level),
                )
            })
            .collect(),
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

/// The voices of the language on the card, by their names, and none: under the one chosen,
/// that it is; under the others, a man's or a woman's.
pub(crate) fn voices_view(
    lang: Language,
    prefs: &Preferences,
    voices: &[CardVoice],
) -> SettingsView {
    let chosen = current(prefs, voices).map(|v| v.pack.as_str());
    let off = SettingsRow::new(
        text::voice_off(lang),
        if prefs.voice.is_none() {
            text::voice_in_use(lang)
        } else {
            String::new()
        },
        Command::SetVoice(None),
    );
    let rows = voices_in(voices, lang.code())
        .enumerate()
        .map(|(i, voice)| {
            let value = if chosen == Some(voice.pack.as_str()) {
                text::voice_in_use(lang)
            } else {
                match voice.woman {
                    Some(true) => text::woman(lang),
                    Some(false) => text::man(lang),
                    None => String::new(),
                }
            };
            SettingsRow::new(voice.name.clone(), value, Command::SetVoice(Some(i)))
        });
    SettingsView {
        title: text::voice(lang),
        rows: std::iter::once(off).chain(rows).collect(),
    }
}

pub(crate) fn sound_view(lang: Language, prefs: &Preferences) -> SoundView {
    let voiced = prefs.voice.is_some();
    SoundView {
        title: text::sound_and_voice(lang),
        sounds_label: text::sounds(lang),
        sounds: [SoundLevel::Off, SoundLevel::Essential, SoundLevel::All]
            .iter()
            .map(|&level| choice(sound_name(lang, level), prefs.sound == level, true))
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
    use crate::{View, view};
    use femtochess_core::preferences::Opponent;
    use femtochess_core::session::{Session, Settings};
    use std::time::Duration;

    const EN: Language = Language::En;

    /// The vintage machines' row: always on by default, then real time, then as fast as possible,
    /// in turn.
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
            list.rows
                .into_iter()
                .find(|r| r.command == Command::NextVintageSpeed)
                .expect("a row")
        };
        let first = row(&ui, &s);
        assert_eq!(first.label, text::vintage_time(EN));
        assert_eq!(first.value, text::vintage_live(EN));
        for speed in [VintageSpeed::Real, VintageSpeed::Fast, VintageSpeed::Live] {
            assert!(ui.apply(&mut s, first.command, t).preferences_changed);
            assert_eq!(ui.preferences().vintage_speed, speed);
            assert_eq!(row(&ui, &s).value, text::vintage_speed(EN, speed));
        }
    }

    /// Some of the simulator card's voices: English, French, Dutch.
    fn card() -> Vec<CardVoice> {
        [
            ("en-al", "Al", false),
            ("en-christina", "Christina", true),
            ("fr-christina", "Christina", true),
            ("nl-christina", "Christina", true),
            ("nl-dirkjan", "Dirk-Jan", false),
        ]
        .into_iter()
        .map(|(pack, name, woman)| CardVoice {
            pack: pack.into(),
            language: pack[..2].into(),
            name: name.into(),
            woman: Some(woman),
        })
        .collect()
    }

    fn rows(view: View) -> Vec<(String, String)> {
        let View::Settings(list) = view else {
            panic!("a list")
        };
        list.rows.into_iter().map(|r| (r.label, r.value)).collect()
    }

    /// The voice is chosen by its name, among the card's voices of the screens' language.
    #[test]
    fn chooses_the_voice_by_its_name() {
        let mut s = Session::new(Settings::default());
        let prefs = Preferences {
            voice: Some("en-al".into()),
            ..Preferences::default()
        };
        let mut ui = Ui::new(prefs, vec![Opponent::HumanLike], 1);
        ui.set_voices(card());
        let t = Duration::ZERO;
        ui.apply(&mut s, Command::OpenNewGame, t);
        ui.apply(&mut s, Command::OpenSettings, t);
        let list = rows(view(&s, &ui, "Maia", t));
        let values: Vec<&str> = list.iter().map(|r| r.1.as_str()).take(5).collect();
        assert_eq!(list[1].0, text::voice(EN));
        assert_eq!(
            values,
            [
                "English",
                "Al",
                &format!("{} · Al", text::essential(EN)),
                &text::human_time(EN),
                &text::no_books_on_card(EN)
            ]
        );

        ui.apply(&mut s, Command::OpenVoices, t);
        let page = |ui: &Ui, s: &Session| rows(view(s, ui, "Maia", t));
        let expected = |values: [String; 3]| -> Vec<(String, String)> {
            [text::voice_off(EN), "Al".into(), "Christina".into()]
                .into_iter()
                .zip(values)
                .collect()
        };
        let in_use = || text::voice_in_use(EN);
        assert_eq!(
            page(&ui, &s),
            expected([String::new(), in_use(), text::woman(EN)])
        );
        // Christina: said at once, and the page stays, for another.
        let applied = ui.apply(&mut s, Command::SetVoice(Some(1)), t);
        assert!(applied.preferences_changed && applied.try_voice);
        assert_eq!(ui.preferences().voice.as_deref(), Some("en-christina"));
        assert_eq!(
            page(&ui, &s),
            expected([String::new(), text::man(EN), in_use()])
        );
        assert!(
            !ui.apply(&mut s, Command::SetVoice(Some(5)), t)
                .preferences_changed
        );
        // Off: nothing said.
        let applied = ui.apply(&mut s, Command::SetVoice(None), t);
        assert!(applied.preferences_changed && !applied.try_voice);
        assert_eq!(
            page(&ui, &s),
            expected([in_use(), text::man(EN), text::woman(EN)])
        );

        // The sound page: the moves said only with a voice.
        ui.apply(&mut s, Command::CloseSettings, t);
        let silent = format!("{} · {}", text::essential(EN), text::no_voice(EN));
        assert_eq!(rows(view(&s, &ui, "Maia", t))[2].1, silent);
        ui.apply(&mut s, Command::OpenSoundSettings, t);
        let View::Sound(sound) = view(&s, &ui, "Maia", t) else {
            panic!("sound")
        };
        assert!(sound.speak.iter().all(|c| !c.enabled));
        assert_eq!(sound.try_voice, None);
        let applied = ui.apply(&mut s, Command::SetSound(SoundLevel::All), t);
        assert!(applied.preferences_changed);
        ui.apply(&mut s, Command::SetSpeak(Speak::Both), t);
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

    /// A card without a voice of the language: the voice chosen (by the old name "en-m", as at
    /// first) is not shown by that name; none says the moves.
    #[test]
    fn no_voice_on_the_card() {
        let mut s = Session::new(Settings::default());
        let prefs = Preferences {
            voice: Some("en-m".into()),
            ..Preferences::default()
        };
        let mut ui = Ui::new(prefs, vec![Opponent::HumanLike], 1);
        let t = Duration::ZERO;
        ui.apply(&mut s, Command::OpenSettings, t);
        let list = rows(view(&s, &ui, "Maia", t));
        assert_eq!(list[1].1, text::no_voices(EN));
        let silent = format!("{} · {}", text::essential(EN), text::no_voice(EN));
        assert_eq!(list[2].1, silent);
        assert_eq!(
            ui.preferences().voice.as_deref(),
            Some("en-m"),
            "kept for the card"
        );
        // Another voice of the language on the card: the name kept, as a hint.
        ui.set_voices(card());
        let list = rows(view(&s, &ui, "Maia", t));
        assert_eq!(
            (list[1].1.as_str(), &list[2].1),
            ("en-m", &format!("{} · en-m", text::essential(EN)))
        );
    }

    /// The language's page lists the languages by their own names; one chosen, every screen
    /// is in it at once, and the voice follows it: the new language's voice of the same speaker,
    /// else its first, else none.
    #[test]
    fn chooses_the_language_and_the_voice_follows() {
        let mut s = Session::new(Settings::default());
        let prefs = Preferences {
            voice: Some("en-al".into()),
            ..Preferences::default()
        };
        let mut ui = Ui::new(prefs, vec![Opponent::HumanLike], 1);
        ui.set_voices(card());
        let t = Duration::ZERO;
        ui.apply(&mut s, Command::OpenSettings, t);
        let list = rows(view(&s, &ui, "Maia", t));
        assert_eq!(list[0], (text::language(EN), "English".to_string()));
        ui.apply(&mut s, Command::OpenLanguages, t);
        let page: Vec<(String, String)> = rows(view(&s, &ui, "Maia", t));
        let expected = [
            ("English", text::language_in_use(EN)),
            ("Français", text::language_name(EN, Language::Fr)),
            ("Deutsch", text::language_name(EN, Language::De)),
            ("Nederlands", text::language_name(EN, Language::Nl)),
            ("Español", text::language_name(EN, Language::Es)),
            ("Italiano", text::language_name(EN, Language::It)),
        ];
        assert_eq!(page, expected.map(|(own, value)| (own.to_string(), value)));

        // Dutch: the list again, in Dutch, Al's place taken by Dirk-Jan (a man's voice too).
        let applied = ui.apply(&mut s, Command::SetLanguage(Language::Nl), t);
        assert!(applied.preferences_changed);
        assert_eq!(ui.preferences().language, "nl");
        assert_eq!(ui.preferences().voice.as_deref(), Some("nl-dirkjan"));
        let list = rows(view(&s, &ui, "Maia", t));
        let nl = Language::Nl;
        assert_eq!(list[0], (text::language(nl), "Nederlands".to_string()));
        assert_eq!(list[1], (text::voice(nl), "Dirk-Jan".to_string()));

        // French has no man's voice on the card: its first.
        ui.apply(&mut s, Command::SetLanguage(Language::Fr), t);
        assert_eq!(ui.preferences().voice.as_deref(), Some("fr-christina"));
        // German has none: no voice, and its row says why.
        ui.apply(&mut s, Command::SetLanguage(Language::De), t);
        assert_eq!(ui.preferences().voice, None);
        assert_eq!(
            rows(view(&s, &ui, "Maia", t))[1].1,
            text::no_voices(Language::De)
        );
        // No voice stays no voice.
        ui.apply(&mut s, Command::SetLanguage(Language::En), t);
        assert_eq!(ui.preferences().voice, None);
        // A voice of the language chosen stays; one named the old way follows by its language.
        ui.apply(&mut s, Command::OpenVoices, t);
        ui.apply(&mut s, Command::SetVoice(Some(1)), t);
        let applied = ui.apply(&mut s, Command::SetLanguage(Language::En), t);
        assert!(!applied.preferences_changed);
        assert_eq!(ui.preferences().voice.as_deref(), Some("en-christina"));
        ui.apply(&mut s, Command::SetLanguage(Language::Nl), t);
        assert_eq!(ui.preferences().voice.as_deref(), Some("nl-christina"));
        let mut prefs = Preferences {
            voice: Some("fr-m".into()),
            ..Preferences::default()
        };
        assert!(follow_language(&mut prefs, Language::Nl, &card()));
        assert_eq!(prefs.voice.as_deref(), Some("nl-christina"));
    }
}
