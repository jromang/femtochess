//! Shared playing profiles on the card. Names, pack IDs and clock text are
//! stable across restarts, book reordering and device language changes.
//!
//! `config/profiles.json` is a list of [`Kept`] in JSON. That is its version 1: another would be an
//! object with its `version`. The browser has them as [`Profile`]: either way in, a profile is
//! checked by [`valid`].
use super::kept::Reading;
use crate::App;
use crate::web::words;
use femtochess_core::{
    books::BookPlay,
    clock::Cadence,
    personal::Problem,
    preferences::{self, CADENCES, ColorChoice, Opponent, TutorLevel},
};
use femtochess_ui_model::{
    HostEvent, MAX_PROFILES, PlayingProfile, ProfileNews, profile_name as name,
};
use femtochess_web::Outcome;
use femtochess_web::api::{DeviceProfile, Engine, Profile, Profiles, Reply, WebError};
use log::warn;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const PATH: &str = "config/profiles.json";
const MAX_BYTES: usize = 16 * 1024;
/// How deep the file goes at most: a list of profiles, in a later version's object. Reading deeper
/// costs stack.
const DEPTH: usize = 3;

/// Why a profile is not one that the device takes.
#[derive(Debug, thiserror::Error)]
enum ProfileError {
    #[error(transparent)]
    Unreadable(#[from] serde_json::Error),
    #[error("{0:?} is no profile's name")]
    Name(String),
    #[error("{0:?} is no time control")]
    Clock(String),
    #[error("{0:?} is no level of the tutor")]
    Tutor(String),
    #[error("{0} is no Elo of the opponent")]
    Elo(u32),
    #[error("{0:?} is no file's name")]
    File(String),
    #[error("{vintage} has no level {level}")]
    Level { vintage: String, level: u8 },
    #[error("another has the name {0:?}")]
    Twice(String),
    #[error("there are {MAX_PROFILES} already")]
    TooMany,
}

/// The name of a file of the card, or of a ROM set.
fn asset(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 255
        && !s.starts_with('.')
        && !s.contains(['/', '\\', ':'])
        && !s.chars().any(char::is_control)
}

/// A voice or a book: the empty name is none.
fn chosen(file: String) -> Option<String> {
    (!file.is_empty()).then_some(file)
}

fn cadence(clock: &str) -> Result<Cadence, ProfileError> {
    // Bound numeric fields before the minutes-to-seconds conversion.
    let bounded = clock.len() <= 48
        && clock
            .split(|c: char| !c.is_ascii_digit())
            .all(|n| n.len() <= 9);
    Cadence::parse(clock)
        .filter(|c| bounded && c.text() == clock)
        .ok_or_else(|| ProfileError::Clock(clock.to_owned()))
}

/// The profile, when each value is one the device takes.
fn valid(mut p: PlayingProfile) -> Result<PlayingProfile, ProfileError> {
    p.name = name(&p.name).ok_or(ProfileError::Name(p.name))?;
    if !(preferences::ELO_MIN..=preferences::ELO_MAX).contains(&p.elo) {
        return Err(ProfileError::Elo(p.elo));
    }
    let assets = [&p.vintage, &p.module];
    let odd = assets
        .into_iter()
        .chain(&p.voice)
        .chain(&p.book)
        .find(|file| !asset(file));
    if let Some(file) = odd {
        return Err(ProfileError::File(file.clone()));
    }
    let levels = preferences::vintage_levels(&p.vintage).len().max(1);
    if p.level == 0 || p.opponent == Opponent::Vintage && usize::from(p.level) > levels {
        return Err(ProfileError::Level {
            vintage: p.vintage,
            level: p.level,
        });
    }
    Ok(p)
}

/// The engines' names in the file.
#[derive(Serialize, Deserialize)]
#[serde(remote = "Opponent")]
enum EngineName {
    HumanLike,
    Strong,
    Vintage,
}

/// And the colours'.
#[derive(Serialize, Deserialize)]
#[serde(remote = "ColorChoice")]
enum ColorName {
    White,
    Black,
    Random,
}

/// A profile in the file.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    /// Empty: none.
    book_file: String,
    #[serde(default, skip_serializing_if = "BookPlay::is_default")]
    book_play: BookPlay,
    clock: String,
    #[serde(with = "ColorName")]
    color: ColorChoice,
    elo: u32,
    #[serde(with = "EngineName")]
    engine: Opponent,
    level: u8,
    module: String,
    name: String,
    tutor: String,
    vintage: String,
    /// Empty: none.
    voice_pack: String,
}

impl From<&PlayingProfile> for Kept {
    fn from(p: &PlayingProfile) -> Kept {
        Kept {
            book_file: p.book.clone().unwrap_or_default(),
            book_play: p.book_play,
            clock: p.cadence.text(),
            color: p.color,
            elo: p.elo,
            engine: p.opponent,
            level: p.level,
            module: p.module.clone(),
            name: p.name.clone(),
            tutor: p.tutor.name().into(),
            vintage: p.vintage.clone(),
            voice_pack: p.voice.clone().unwrap_or_default(),
        }
    }
}

impl Kept {
    fn profile(self) -> Result<PlayingProfile, ProfileError> {
        valid(PlayingProfile {
            cadence: cadence(&self.clock)?,
            tutor: TutorLevel::ALL
                .into_iter()
                .find(|t| t.name() == self.tutor)
                .ok_or(ProfileError::Tutor(self.tutor))?,
            name: self.name,
            opponent: self.engine,
            color: self.color,
            elo: self.elo,
            vintage: self.vintage,
            level: self.level,
            module: self.module,
            voice: chosen(self.voice_pack),
            book: chosen(self.book_file),
            book_play: self.book_play,
        })
    }
}

/// A browser's profile, under this name.
fn from_browser(p: Profile, name: &str) -> Result<PlayingProfile, ProfileError> {
    valid(PlayingProfile {
        name: name.to_owned(),
        opponent: words::opponent(p.engine),
        color: words::color_choice(p.color),
        elo: p.elo,
        cadence: cadence(&p.clock)?,
        vintage: p.vintage,
        level: p.level,
        module: p.module,
        tutor: words::tutor_level(p.tutor),
        voice: chosen(p.voice_pack),
        book: chosen(p.book_file),
        book_play: p.book_play.into(),
    })
}

fn for_browser(p: &PlayingProfile) -> Profile {
    Profile {
        engine: words::engine(p.opponent),
        color: words::color(p.color),
        elo: p.elo,
        vintage: p.vintage.clone(),
        level: p.level,
        module: p.module.clone(),
        clock: p.cadence.text(),
        voice_pack: p.voice.clone().unwrap_or_default(),
        book_file: p.book.clone().unwrap_or_default(),
        book_play: p.book_play.into(),
        tutor: words::tutor(p.tutor),
    }
}

/// The next of the file's profiles, after these.
fn decode(data: Value, before: &[PlayingProfile]) -> Result<PlayingProfile, ProfileError> {
    let profile = serde_json::from_value::<Kept>(data)?.profile()?;
    if before.iter().any(|p| p.name == profile.name) {
        return Err(ProfileError::Twice(profile.name));
    }
    if before.len() >= MAX_PROFILES {
        return Err(ProfileError::TooMany);
    }
    Ok(profile)
}

fn encode(profiles: &[PlayingProfile]) -> serde_json::Result<String> {
    serde_json::to_string(&profiles.iter().map(Kept::from).collect::<Vec<_>>())
}

/// How deep the lists and the objects go, whatever the strings hold.
fn depth(json: &str) -> usize {
    let (mut depth, mut deepest) = (0_usize, 0);
    let (mut quoted, mut escaped) = (false, false);
    for byte in json.bytes() {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            b'[' | b'{' if !quoted => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            b']' | b'}' if !quoted => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    deepest
}

/// The file's profiles, without those that are not valid, and the problems found.
fn read(text: &str) -> (Vec<PlayingProfile>, Vec<Problem>) {
    let unread = |why: String| (Vec::new(), vec![Problem::Unread { why }]);
    if text.len() > MAX_BYTES || depth(text) > DEPTH {
        return unread("no list of profiles".into());
    }
    let entries = match serde_json::from_str(text) {
        Ok(Value::Array(entries)) => entries,
        Ok(other) => {
            return match other["version"].as_i64() {
                Some(version) => (Vec::new(), vec![Problem::Newer { version }]),
                None => unread("no list of profiles".into()),
            };
        }
        Err(e) => return unread(e.to_string()),
    };
    let mut profiles: Vec<PlayingProfile> = Vec::new();
    let mut problems = Vec::new();
    for (i, entry) in entries.into_iter().enumerate() {
        match decode(entry, &profiles) {
            Ok(profile) => profiles.push(profile),
            Err(e) => problems.push(Problem::Entry {
                key: format!("[{i}]"),
                why: e.to_string(),
            }),
        }
    }
    (profiles, problems)
}

impl App {
    pub(super) fn load_profiles(&mut self, reading: &mut Reading) {
        if self.records.writes() {
            let profiles = reading.read(PATH, read).unwrap_or_default();
            self.tell(HostEvent::Profiles(ProfileNews::Kept(profiles)));
        }
    }

    /// The list's number: none without a card, and in the scripted runs, which leave the card as
    /// they found it.
    fn revision(&self) -> Result<u64, WebError> {
        let none = if self.records.has_card() {
            WebError::NotAvailable
        } else {
            WebError::NoCard
        };
        self.records.profiles_revision().ok_or(none)
    }

    fn keep_profiles(&mut self, profiles: Vec<PlayingProfile>) -> Result<(), WebError> {
        self.revision()?;
        if profiles.len() > MAX_PROFILES {
            return Err(WebError::TooManyProfiles);
        }
        let text = encode(&profiles).map_err(std::io::Error::from)?;
        // Only what the next start reads.
        if read(&text) != (profiles.clone(), Vec::new()) {
            return Err(WebError::NotOffered);
        }
        if !self.records.keep(PATH, &text) {
            return Err(WebError::CardFailed);
        }
        self.tell(HostEvent::Profiles(ProfileNews::Kept(profiles)));
        self.records.profiles_changed();
        Ok(())
    }

    pub(super) fn save_touch_profile(&mut self) {
        if let Some(list) = self.ui.profiles_to_save()
            && let Err(e) = self.keep_profiles(list)
        {
            warn!("the profile is not saved: {e}");
            self.tell(HostEvent::Profiles(ProfileNews::NotSaved));
        }
    }

    pub(super) fn web_profiles(&self) -> Profiles {
        let items = self.ui.profiles().iter().map(|p| DeviceProfile {
            name: p.name.clone(),
            profile: for_browser(p),
            missing: self.ui.profile_missing(p),
        });
        Profiles {
            revision: self.records.profiles_revision(),
            limit: MAX_PROFILES,
            items: items.collect(),
        }
    }

    /// Validate the complete draft before changing either the live UI or the card.
    pub(super) fn web_profile(
        &self,
        asked: &Profile,
        name: &str,
    ) -> Result<PlayingProfile, WebError> {
        let base = self.ui.preferences();
        let mut profile = asked.clone();
        if profile.engine != Engine::Vintage {
            // The machine chosen before stays, for the next vintage game.
            profile.vintage.clone_from(&base.vintage);
            profile.module.clone_from(&base.vintage_module);
            profile.level = base.vintage_level;
        }
        let p = from_browser(profile, name).map_err(|e| {
            warn!("a browser's profile: {e}");
            WebError::NotOffered
        })?;
        let offered = p.cadence == base.cadence
            || CADENCES.iter().any(|group| group.contains(&p.cadence))
            || base.custom_times.contains(&Some(p.cadence))
            || self
                .ui
                .profiles()
                .iter()
                .any(|other| other.cadence == p.cadence);
        if !offered {
            return Err(WebError::NotOffered);
        }
        if self.ui.profile_missing(&p).is_some() {
            return Err(WebError::MissingPart);
        }
        Ok(p)
    }

    /// The profiles, for a browser that saw them as they are.
    fn profiles_at(&self, revision: u64) -> Result<Vec<PlayingProfile>, WebError> {
        if self.revision()? != revision {
            return Err(WebError::StaleProfiles);
        }
        Ok(self.ui.profiles().to_vec())
    }

    /// Adds a profile, or puts it in place of the one it `replaces`.
    pub(super) fn save_profile(
        &mut self,
        revision: u64,
        label: &str,
        replaces: Option<&str>,
        profile: &Profile,
    ) -> Outcome {
        let mut list = self.profiles_at(revision)?;
        let label = name(label).ok_or(WebError::InvalidProfileName)?;
        let profile = self.web_profile(profile, &label)?;
        if list
            .iter()
            .any(|p| p.name == label && Some(p.name.as_str()) != replaces)
        {
            return Err(WebError::NameTaken);
        }
        match replaces {
            None => list.push(profile),
            Some(previous) => {
                let kept = list.iter_mut().find(|p| p.name == previous);
                *kept.ok_or(WebError::StaleProfiles)? = profile;
            }
        }
        self.keep_profiles(list)?;
        Ok(Reply::Done)
    }

    pub(super) fn delete_profile(&mut self, revision: u64, label: &str) -> Outcome {
        let mut list = self.profiles_at(revision)?;
        let at = list.iter().position(|p| p.name == label);
        list.remove(at.ok_or(WebError::StaleProfiles)?);
        self.keep_profiles(list)?;
        Ok(Reply::Done)
    }
}

#[cfg(test)]
mod tests;
