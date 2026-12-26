use super::*;
use crate::{Found, View, view};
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
    ui.found(Found::Voices(card()));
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
    ui.found(Found::Voices(card()));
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
    ui.found(Found::Voices(card()));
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
