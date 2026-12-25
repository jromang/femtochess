//! Playing profiles change the New game draft. Only Start applies it.
use super::{
    ColorChoice, Command, Mode, Opponent, SettingsRow, SettingsScreen, SettingsView, TutorLevel,
    Ui, settings, text,
};
use femtochess_core::clock::Cadence;

pub const MAX_PROFILES: usize = 12;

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
    pub tutor: TutorLevel,
}

impl Ui {
    pub fn profiles(&self) -> &[PlayingProfile] {
        &self.profiles
    }

    pub fn set_profiles(&mut self, profiles: Vec<PlayingProfile>) {
        self.profiles = profiles;
        self.profile_error = false;
    }

    pub fn profile_save_failed(&mut self) {
        self.profile_error = true;
    }

    pub fn voice_packs(&self) -> Vec<&str> {
        settings::voices_in(&self.voices, self.language().code())
            .map(|v| v.pack.as_str())
            .collect()
    }

    pub fn current_profile(&self) -> PlayingProfile {
        let p = self.draft.as_ref().unwrap_or(&self.prefs);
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
                self.capabilities.audio_out && self.voices.iter().any(|a| a.pack == *v)
            }),
            book: p.book.clone().filter(|b| self.books.position(b).is_some()),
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
            if !self.vintages.contains(&p.vintage) {
                return Some(p.vintage.clone());
            }
            if !matches!(p.module.as_str(), "none" | "auto")
                && !self
                    .vintage_modules
                    .iter()
                    .any(|m| m.host == p.vintage && m.set == p.module)
            {
                return Some(p.module.clone());
            }
        }
        if let Some(pack) = &p.voice
            && (!self.capabilities.audio_out || !self.voices.iter().any(|v| v.pack == *pack))
        {
            return Some(pack.clone());
        }
        p.book.clone().filter(|b| self.books.position(b).is_none())
    }

    /// Use the same draft for the paired browser and the touchscreen.
    pub fn preview_profile(&mut self, p: &PlayingProfile) -> bool {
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
        d.tutor = p.tutor;
        d.mode = Mode::Normal;
        self.settings = None;
        self.clock_mode = None;
        self.custom = None;
        self.vintage_picker = None;
        self.draft = Some(d);
        true
    }

    pub fn profile_to_save(&self) -> Option<PlayingProfile> {
        if self.settings != Some(SettingsScreen::Profiles) || self.profiles.len() >= MAX_PROFILES {
            return None;
        }
        let mut p = self.current_profile();
        let base = self.language().text("playing-profile");
        p.name = (1..=MAX_PROFILES)
            .map(|i| format!("{base} {i}"))
            .find(|name| !self.profiles.iter().any(|other| other.name == *name))?;
        self.profile_missing(&p).is_none().then_some(p)
    }

    pub(crate) fn profiles_view(&self) -> SettingsView {
        let lang = self.language();
        let mut rows: Vec<_> = self
            .profiles
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let engine = match p.opponent {
                    Opponent::Strong => text::strong(lang),
                    Opponent::HumanLike => format!("Maia {}", p.elo),
                    Opponent::Vintage => {
                        format!("{} · {}", text::vintage_name(&p.vintage), p.level)
                    }
                };
                let mut row = SettingsRow::new(
                    &p.name,
                    format!("{engine} · {}", text::cadence(lang, &p.cadence)),
                    Command::PickProfile(i),
                );
                if let Some(missing) = self.profile_missing(p) {
                    row.enabled = false;
                    row.value = format!("{} · {missing}", lang.text("profile-missing"));
                }
                row
            })
            .collect();
        let mut save = SettingsRow::new(
            lang.text("profile-save"),
            format!("{} / {MAX_PROFILES}", rows.len()),
            Command::SaveProfile,
        );
        save.enabled = self.profile_to_save().is_some();
        if self.profile_error {
            save.value = lang.text("profile-failed");
        }
        rows.push(save);
        SettingsView {
            title: lang.text("playing-profiles"),
            rows,
        }
    }
}
