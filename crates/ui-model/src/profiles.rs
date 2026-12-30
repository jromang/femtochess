//! Playing profiles change the New game draft. Only Start applies it.
use femtochess_core::commands::Mode;
use femtochess_core::preferences::{CADENCES, ColorChoice, Opponent, TutorLevel};

use crate::new_game::NewGame;
use crate::settings::SettingsPage;
use crate::{Command, SettingsRow, SettingsView, Ui, settings, text};
use femtochess_core::clock::Cadence;

pub const MAX_PROFILES: usize = 12;

mod editor;
use editor::Editor;
pub use editor::{ProfileNameView, ProfileTouch, profile_name};

/// Only game choices travel with a profile. No device or account settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayingProfile {
    pub name: String,
    pub opponent: Opponent,
    pub color: ColorChoice,
    pub elo: u32,
    pub vintage: String,
    pub level: u8,
    pub module: String,
    pub cadence: Cadence,
    pub voice: Option<String>,
    pub book: Option<String>,
    pub book_play: femtochess_core::books::BookPlay,
    pub tutor: TutorLevel,
}

/// The playing profiles of the card.
#[derive(Clone, Debug, Default)]
pub(crate) struct Profiles {
    editor: Editor,
    pub(crate) kept: Vec<PlayingProfile>,
    /// The last one could not be saved.
    pub(crate) failed: bool,
}

impl Ui {
    /// Their page; none without a card.
    pub(crate) fn profiles_page(&mut self) -> Option<SettingsPage> {
        if !self.capabilities.card {
            return None;
        }
        self.profiles.failed = false;
        self.profiles.editor = Editor::List;
        Some(SettingsPage::Profiles)
    }

    pub fn profiles(&self) -> &[PlayingProfile] {
        &self.profiles.kept
    }

    /// Old browser profiles store a preset index. Keep that prefix intact and append
    /// each extra clock once, even when several profiles share a former custom value.
    pub fn profile_clocks(&self) -> impl Iterator<Item = Cadence> + '_ {
        let presets = CADENCES.into_iter().flatten().copied();
        let mut seen = Vec::new();
        let extra = self
            .prefs
            .custom_times
            .into_iter()
            .flatten()
            .chain([self.prefs.cadence])
            .chain(self.profiles().iter().map(|p| p.cadence));
        presets.chain(extra.filter(move |clock| {
            if CADENCES.iter().any(|group| group.contains(clock)) || seen.contains(clock) {
                return false;
            }
            seen.push(*clock);
            true
        }))
    }

    pub(crate) fn set_profiles(&mut self, profiles: Vec<PlayingProfile>) {
        self.profiles.kept = profiles;
        // A pending touch from a form must not create another profile after a browser write.
        self.profiles.editor = Editor::Refreshed;
        self.profiles.failed = false;
    }

    pub(crate) fn profile_save_failed(&mut self) {
        self.profiles.failed = true;
    }

    pub fn voice_packs(&self) -> Vec<&str> {
        settings::voices_in(&self.card.voices, self.language().code())
            .map(|v| v.pack.as_str())
            .collect()
    }

    pub fn current_profile(&self) -> PlayingProfile {
        let p = self
            .stack
            .new_game
            .as_ref()
            .map_or(&self.prefs, |new_game| &new_game.draft);
        PlayingProfile {
            name: String::new(),
            opponent: p.opponent,
            color: p.color,
            elo: p.elo,
            vintage: p.vintage.clone(),
            level: p.vintage_level,
            module: p.vintage_module.clone(),
            cadence: p.cadence,
            voice: p.voice.clone().filter(|v| {
                self.capabilities.audio_out && self.card.voices.iter().any(|a| a.pack == *v)
            }),
            book: p
                .book
                .clone()
                .filter(|b| self.card.books.position(b).is_some()),
            book_play: p.play_from_book(),
            tutor: p.tutor,
        }
    }

    pub fn profile_missing(&self, p: &PlayingProfile) -> Option<String> {
        if !self.offers(p.opponent) {
            return Some(
                match p.opponent {
                    Opponent::HumanLike => "Maia",
                    Opponent::Strong => "Gaia",
                    Opponent::Vintage => "Vintage",
                }
                .into(),
            );
        }
        if p.opponent == Opponent::Vintage {
            if !self.card.vintages.contains(&p.vintage) {
                return Some(p.vintage.clone());
            }
            if !matches!(p.module.as_str(), "none" | "auto")
                && !self
                    .card
                    .vintage_modules
                    .iter()
                    .any(|m| m.host == p.vintage && m.set == p.module)
            {
                return Some(p.module.clone());
            }
        }
        if let Some(pack) = &p.voice
            && (!self.capabilities.audio_out || !self.card.voices.iter().any(|v| v.pack == *pack))
        {
            return Some(pack.clone());
        }
        p.book
            .clone()
            .filter(|b| self.card.books.position(b).is_none())
    }

    /// Use the same draft for the paired browser and the touchscreen.
    pub(crate) fn preview_profile(&mut self, p: &PlayingProfile) -> bool {
        if self.profile_missing(p).is_some() {
            return false;
        }
        let mut d = self.prefs.clone();
        d.opponent = p.opponent;
        d.color = p.color;
        if p.opponent == Opponent::Vintage {
            d.vintage.clone_from(&p.vintage);
            d.vintage_level = p.level;
            d.vintage_module.clone_from(&p.module);
        }
        if p.opponent == Opponent::HumanLike {
            d.elo = p.elo;
            d.maia_follows = None;
        }
        d.cadence = p.cadence;
        d.voice.clone_from(&p.voice);
        d.book.clone_from(&p.book);
        d.configure_book(p.book_play);
        d.tutor = p.tutor;
        d.mode = Mode::Normal;
        self.stack.settings = None;
        self.stack.new_game = Some(NewGame::new(d));
        true
    }

    pub fn profile_to_save(&self) -> Option<PlayingProfile> {
        if !matches!(self.stack.settings, Some(SettingsPage::Profiles))
            || self.profiles.kept.len() >= MAX_PROFILES
        {
            return None;
        }
        let mut p = self.current_profile();
        let base = text::playing_profile(self.language());
        p.name = (1..=MAX_PROFILES)
            .map(|i| format!("{base} {i}"))
            .find(|name| !self.profiles.kept.iter().any(|other| other.name == *name))?;
        self.profile_missing(&p).is_none().then_some(p)
    }

    pub(crate) fn profiles_view(&self) -> SettingsView {
        let lang = self.language();
        let mut rows: Vec<_> = self
            .profiles
            .kept
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let engine = editor::engine(lang, p);
                let mut row = SettingsRow::new(
                    &p.name,
                    format!("{engine} · {}", text::cadence(lang, &p.cadence)),
                    Command::Profile(ProfileTouch::Open(i)),
                );
                if let Some(missing) = self.profile_missing(p) {
                    row.value = format!("{} · {missing}", text::profile_missing(lang));
                }
                row
            })
            .collect();
        let mut save = SettingsRow::new(
            text::profile_save(lang),
            format!("{} / {MAX_PROFILES}", rows.len()),
            Command::Profile(ProfileTouch::New),
        );
        save.enabled = self.profile_to_save().is_some();
        if self.profiles.failed {
            save.value = text::profile_failed(lang);
        }
        rows.push(save);
        SettingsView {
            title: text::playing_profiles(lang),
            rows,
        }
    }
}
