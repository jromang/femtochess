//! Edits stay separate from the next game's draft and the game in progress.
use femtochess_core::preferences::{
    CADENCES, ColorChoice, ELO_MAX, ELO_MIN, Opponent, TutorLevel, vintage_levels,
};

use super::{MAX_PROFILES, PlayingProfile, SettingsPage};
use crate::{Action, Command, Language, SettingsRow, SettingsView, Ui, View, text};

const NAME_LEN: usize = 24;

fn advance<T: PartialEq>(current: &mut T, choices: impl IntoIterator<Item = T>) {
    let mut choices = choices.into_iter();
    let Some(first) = choices.next() else {
        return;
    };
    if first == *current || choices.any(|item| item == *current) {
        *current = choices.next().unwrap_or(first);
    } else {
        *current = first;
    }
}

fn colour(lang: Language, side: ColorChoice) -> String {
    match side {
        ColorChoice::White => text::white(lang),
        ColorChoice::Random => text::random(lang),
        ColorChoice::Black => text::black(lang),
    }
}

pub(super) fn engine(lang: Language, p: &PlayingProfile) -> String {
    match p.opponent {
        Opponent::HumanLike => text::maia(p.elo),
        Opponent::Strong => text::strong(lang),
        Opponent::Vintage => format!("{} · {}", text::vintage_name(&p.vintage), p.level),
    }
}

impl Ui {
    fn change_profile(&self, p: &mut PlayingProfile, field: ProfileTouch) {
        use ProfileTouch as T;
        match field {
            T::Opponent => advance(&mut p.opponent, self.offered()),
            T::Machine if p.opponent == Opponent::Vintage => {
                advance(&mut p.vintage, self.card.vintages.iter().cloned());
                p.module = "auto".into();
                p.level = 1;
            }
            T::Module if p.opponent == Opponent::Vintage => {
                let modules = self
                    .card
                    .vintage_modules
                    .iter()
                    .filter(|m| m.host == p.vintage);
                advance(
                    &mut p.module,
                    ["none", "auto"]
                        .into_iter()
                        .chain(modules.map(|m| m.set))
                        .map(String::from),
                );
            }
            T::Level if p.opponent == Opponent::Vintage => {
                let count = vintage_levels(&p.vintage).len().max(1);
                p.level = if usize::from(p.level) >= count {
                    1
                } else {
                    p.level.saturating_add(1)
                };
            }
            T::Level if p.opponent == Opponent::HumanLike => {
                p.elo = if p.elo >= ELO_MAX {
                    ELO_MIN
                } else {
                    (p.elo + 50).min(ELO_MAX)
                };
            }
            T::Clock => advance(
                &mut p.cadence,
                CADENCES
                    .into_iter()
                    .flatten()
                    .copied()
                    .chain(self.prefs.custom_times.into_iter().flatten()),
            ),
            T::Colour => advance(
                &mut p.color,
                [ColorChoice::White, ColorChoice::Random, ColorChoice::Black],
            ),
            T::Tutor => advance(&mut p.tutor, TutorLevel::ALL),
            T::Voice => advance(
                &mut p.voice,
                std::iter::once(None).chain(
                    self.voice_packs()
                        .into_iter()
                        .filter(|_| self.capabilities.audio_out)
                        .map(|name| Some(name.to_owned())),
                ),
            ),
            T::Book => {
                advance(
                    &mut p.book,
                    std::iter::once(None).chain(self.books().iter().map(|b| Some(b.file.clone()))),
                );
                p.book_play = p
                    .book
                    .as_ref()
                    .and_then(|file| self.prefs.book_play.get(file))
                    .copied()
                    .unwrap_or_default();
            }
            _ => {}
        }
    }

    fn profile_details(&self, index: usize) -> SettingsView {
        use ProfileTouch as T;
        let Some(p) = self.profiles.kept.get(index) else {
            return self.profiles_view();
        };
        let lang = self.language();
        let mut edit = SettingsRow::new(
            lang.text("profile-edit"),
            format!("{} · {}", engine(lang, p), text::cadence(lang, &p.cadence)),
            Command::Profile(T::Edit),
        );
        edit.hint = format!(
            "{} · {} {}",
            colour(lang, p.color),
            text::tutor(lang),
            text::tutor_level(lang, p.tutor)
        );
        let mut copy = SettingsRow::new(
            lang.text("profile-copy"),
            String::new(),
            Command::Profile(T::Duplicate),
        );
        copy.enabled = self.profiles.kept.len() < MAX_PROFILES && self.profile_missing(p).is_none();
        let preview = SettingsRow::new(
            lang.text("profile-use"),
            String::new(),
            Command::PickProfile(index),
        )
        .unless(
            self.profile_missing(p)
                .map(|asset| format!("{} · {asset}", text::profile_missing(lang))),
        );
        SettingsView {
            title: p.name.clone(),
            rows: vec![
                edit,
                SettingsRow::new(
                    lang.text("profile-rename"),
                    String::new(),
                    Command::Profile(T::Rename),
                ),
                copy,
                preview,
            ],
        }
    }

    fn profile_fields(&self, p: &PlayingProfile) -> SettingsView {
        use ProfileTouch as T;
        let lang = self.language();
        let mut rows = Vec::new();
        let mut row = |label, value, field| {
            rows.push(SettingsRow::new(label, value, Command::Profile(field)));
        };
        row(lang.text("profile-engine"), engine(lang, p), T::Opponent);
        if p.opponent == Opponent::Vintage {
            row(
                text::vintage(lang),
                text::vintage_name(&p.vintage).to_string(),
                T::Machine,
            );
            let modules = &self.card.vintage_modules;
            if modules.iter().any(|m| m.host == p.vintage)
                || !matches!(p.module.as_str(), "none" | "auto")
            {
                let value = modules
                    .iter()
                    .find(|m| m.host == p.vintage && m.set == p.module)
                    .map_or_else(
                        || match p.module.as_str() {
                            "auto" => lang.text("profile-auto"),
                            "none" => text::vintage_no_module(lang),
                            _ => p.module.clone(),
                        },
                        |m| m.name.to_string(),
                    );
                row(lang.text("profile-module"), value, T::Module);
            }
        }
        match p.opponent {
            Opponent::HumanLike => row(lang.text("puzzle-level"), p.elo.to_string(), T::Level),
            Opponent::Vintage if vintage_levels(&p.vintage).len() > 1 => {
                row(lang.text("puzzle-level"), p.level.to_string(), T::Level);
            }
            _ => {}
        }
        row(text::clock(lang), text::cadence(lang, &p.cadence), T::Clock);
        row(
            lang.text("profile-colour"),
            colour(lang, p.color),
            T::Colour,
        );
        row(
            text::tutor(lang),
            text::tutor_level(lang, p.tutor),
            T::Tutor,
        );
        if p.voice.is_some() || self.capabilities.audio_out && !self.voice_packs().is_empty() {
            row(
                text::voice(lang),
                p.voice.clone().unwrap_or_else(|| text::no_voice(lang)),
                T::Voice,
            );
        }
        if p.book.is_some() || !self.books().is_empty() {
            row(
                text::opening_book(lang),
                p.book.as_ref().map_or_else(
                    || text::no_book(lang),
                    |file| self.books().name_of(file).into(),
                ),
                T::Book,
            );
        }
        let status = if self.profiles.failed {
            text::profile_failed(lang)
        } else {
            String::new()
        };
        rows.push(
            SettingsRow::new(lang.text("profile-keep"), status, Command::SaveProfile).unless(
                self.profile_missing(p)
                    .map(|asset| format!("{} · {asset}", text::profile_missing(lang))),
            ),
        );
        SettingsView {
            title: p.name.clone(),
            rows,
        }
    }
}

pub fn profile_name(v: &str) -> Option<String> {
    let n = v.trim();
    (!n.is_empty() && n.chars().count() <= NAME_LEN && !n.chars().any(char::is_control))
        .then(|| n.to_owned())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileTouch {
    Open(usize),
    New,
    Rename,
    Duplicate,
    Edit,
    Key(usize),
    Opponent,
    Machine,
    Module,
    Level,
    Colour,
    Clock,
    Voice,
    Book,
    Tutor,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProfileNameView {
    pub title: String,
    pub value: String,
    pub problem: Option<String>,
    pub keys: Vec<String>,
    pub actions: Vec<Action>,
}

#[derive(Clone, Debug, Default)]
pub(super) enum Editor {
    #[default]
    List,
    Refreshed,
    Details(usize),
    Edit {
        index: usize,
        draft: PlayingProfile,
    },
    Name {
        source: Source,
        draft: PlayingProfile,
        keys: Keyboard,
    },
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Source {
    Current,
    Rename(usize),
    Duplicate(usize),
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Keyboard {
    Upper,
    Lower,
    Symbols,
}

impl Keyboard {
    fn characters(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::Symbols, _) => "1234567890.,'éèàçüöäßñáíóú_",
            (_, Language::Fr) => "AZERTYUIOPQSDFGHJKLMWXCVBN-",
            (_, Language::De) => "QWERTZUIOPASDFGHJKLYXCVBNM-",
            _ => "QWERTYUIOPASDFGHJKLZXCVBNM-",
        }
    }

    fn labels(self, lang: Language) -> Vec<String> {
        let mut keys: Vec<_> = self
            .characters(lang)
            .chars()
            .map(|c| {
                if matches!(self, Self::Lower) {
                    c.to_ascii_lowercase()
                } else {
                    c
                }
                .to_string()
            })
            .collect();
        keys.extend([
            lang.text("profile-erase"),
            lang.text(if matches!(self, Self::Symbols) {
                "profile-letters"
            } else {
                "profile-digits"
            }),
            lang.text("profile-space"),
            lang.text("profile-shift"),
        ]);
        keys
    }

    fn press(&mut self, lang: Language, i: usize, name: &mut String) {
        let chars = self.characters(lang);
        let letter = match i {
            27 => {
                name.pop();
                return;
            }
            28 => {
                *self = if matches!(self, Self::Symbols) {
                    Self::Upper
                } else {
                    Self::Symbols
                };
                return;
            }
            29 => ' ',
            30 => {
                *self = if matches!(self, Self::Lower) {
                    Self::Upper
                } else {
                    Self::Lower
                };
                return;
            }
            _ => {
                let Some(c) = chars.chars().nth(i) else {
                    return;
                };
                if matches!(self, Self::Lower) {
                    c.to_ascii_lowercase()
                } else {
                    c
                }
            }
        };
        if name.chars().count() < NAME_LEN {
            name.push(letter);
            if matches!(self, Self::Upper) && letter.is_alphabetic() {
                *self = Self::Lower;
            }
        }
    }
}

impl Ui {
    pub(crate) fn profile_back(&mut self) -> bool {
        self.profiles.failed = false;
        self.profiles.editor = match self.profiles.editor {
            Editor::List | Editor::Refreshed => return false,
            Editor::Edit { index, .. }
            | Editor::Name {
                source: Source::Rename(index) | Source::Duplicate(index),
                ..
            } => Editor::Details(index),
            _ => Editor::List,
        };
        true
    }

    pub(crate) fn profile_touch(&mut self, touch: ProfileTouch) {
        use ProfileTouch as T;
        self.profiles.failed = false;
        let space = self.profiles.kept.len() < MAX_PROFILES;
        match (&self.profiles.editor, touch) {
            (Editor::List | Editor::Refreshed, T::Open(index))
                if index < self.profiles.kept.len() =>
            {
                self.profiles.editor = Editor::Details(index);
            }
            (Editor::List | Editor::Refreshed, T::New)
                if space && self.profile_missing(&self.current_profile()).is_none() =>
            {
                self.profiles.editor = Editor::Name {
                    source: Source::Current,
                    draft: self.current_profile(),
                    keys: Keyboard::Upper,
                };
            }
            (Editor::Details(i), T::Edit | T::Rename | T::Duplicate) => {
                let Some(draft) = self.profiles.kept.get(*i).cloned() else {
                    return;
                };
                self.profiles.editor = match touch {
                    T::Edit => Editor::Edit { index: *i, draft },
                    T::Rename => Editor::Name {
                        source: Source::Rename(*i),
                        draft,
                        keys: Keyboard::Upper,
                    },
                    T::Duplicate if space && self.profile_missing(&draft).is_none() => {
                        Editor::Name {
                            source: Source::Duplicate(*i),
                            draft,
                            keys: Keyboard::Upper,
                        }
                    }
                    _ => return,
                };
            }
            (Editor::Name { .. }, T::Key(key)) => {
                let lang = self.language();
                if let Editor::Name { draft, keys, .. } = &mut self.profiles.editor {
                    keys.press(lang, key, &mut draft.name);
                }
            }
            (Editor::Edit { index, draft }, field) => {
                let mut draft = draft.clone();
                self.change_profile(&mut draft, field);
                self.profiles.editor = Editor::Edit {
                    index: *index,
                    draft,
                };
            }
            _ => {}
        }
    }

    fn profile_conflict(&self, source: Source, name: &str) -> bool {
        self.profiles.kept.iter().enumerate().any(|(i, p)| {
            p.name == name.trim() && !matches!(source, Source::Rename(index) if index == i)
        })
    }

    pub fn profiles_to_save(&self) -> Option<Vec<PlayingProfile>> {
        if !matches!(self.stack.settings, Some(SettingsPage::Profiles)) {
            return None;
        }
        let mut list = self.profiles.kept.clone();
        match &self.profiles.editor {
            Editor::List => list.push(self.profile_to_save()?),
            Editor::Details(_) | Editor::Refreshed => return None,
            Editor::Edit { index, draft } => {
                if self.profile_missing(draft).is_some() {
                    return None;
                }
                *list.get_mut(*index)? = draft.clone();
            }
            Editor::Name { source, draft, .. } => {
                let mut p = draft.clone();
                p.name = profile_name(&p.name)?;
                if self.profile_conflict(*source, &p.name) {
                    return None;
                }
                match source {
                    Source::Rename(i) => *list.get_mut(*i)? = p,
                    _ if list.len() < MAX_PROFILES && self.profile_missing(&p).is_none() => {
                        list.push(p);
                    }
                    _ => return None,
                }
            }
        }
        Some(list)
    }

    pub(crate) fn profiles_screen(&self) -> View {
        let lang = self.language();
        match &self.profiles.editor {
            Editor::List | Editor::Refreshed => View::Settings(self.profiles_view()),
            Editor::Details(index) => View::Settings(self.profile_details(*index)),
            Editor::Edit { draft, .. } => View::Settings(self.profile_fields(draft)),
            Editor::Name {
                source,
                draft,
                keys,
            } => {
                let title = match source {
                    Source::Current => "profile-save",
                    Source::Rename(_) => "profile-rename",
                    Source::Duplicate(_) => "profile-copy",
                };
                let problem = if self.profiles.failed {
                    Some(text::profile_failed(lang))
                } else if self.profile_conflict(*source, &draft.name) {
                    Some(lang.text("profile-taken"))
                } else {
                    None
                };
                let mut actions = vec![Action::new(text::cancel(lang), Command::CloseSettings)];
                if profile_name(&draft.name).is_some()
                    && !self.profile_conflict(*source, &draft.name)
                    && (matches!(source, Source::Rename(_))
                        || self.profile_missing(draft).is_none())
                {
                    actions.push(Action::new(lang.text("profile-keep"), Command::SaveProfile));
                }
                View::ProfileName(ProfileNameView {
                    title: lang.text(title),
                    value: draft.name.clone(),
                    problem,
                    keys: keys.labels(lang),
                    actions,
                })
            }
        }
    }
}
