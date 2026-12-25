//! Shared playing profiles on the card. Names, pack IDs and clock text are
//! stable across restarts, book reordering and device language changes.
use super::{App, Files, Opponent, preferences, ui_model, warn};
use crate::web::words;
use femtochess_core::{clock::Cadence, preferences::CADENCES};
use femtochess_web::Outcome;
use femtochess_web::api::{self, DeviceProfile, NamedProfile, Profile, Profiles, Reply, WebError};
use ui_model::{MAX_PROFILES, PlayingProfile};

const PATH: &str = "config/profiles.json";
const MAX_BYTES: usize = 16 * 1024;

fn name(name: &str) -> Option<String> {
    let name = name.trim();
    (!name.is_empty() && name.chars().count() <= 24 && !name.chars().any(char::is_control))
        .then(|| name.to_owned())
}

/// Whether it may name a machine, a voice or a book of the card.
fn is_asset(name: &str) -> bool {
    name.len() <= 255
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
}

/// A voice or a book: the empty name is none.
fn asset(name: &str) -> Option<String> {
    (!name.is_empty()).then(|| name.to_owned())
}

fn encode(p: &PlayingProfile) -> NamedProfile {
    NamedProfile {
        name: p.name.clone(),
        profile: Profile {
            engine: words::engine(p.opponent),
            color: words::color(p.color),
            elo: p.elo,
            vintage: p.vintage.clone(),
            level: p.level,
            module: p.module.clone(),
            clock: p.cadence.text(),
            voice_pack: p.voice.clone().unwrap_or_default(),
            book_file: p.book.clone().unwrap_or_default(),
            tutor: words::tutor(p.tutor),
        },
    }
}

fn cadence(clock: &str) -> Option<Cadence> {
    // Bound numeric fields before the minutes-to-seconds conversion.
    if clock.len() > 48
        || clock
            .split(|c: char| !c.is_ascii_digit())
            .any(|n| n.len() > 9)
    {
        return None;
    }
    Cadence::parse(clock).filter(|cadence| cadence.text() == clock)
}

/// The profile, if each of its values is one that the device could have written.
fn decode(label: &str, p: &Profile) -> Option<PlayingProfile> {
    let opponent = words::opponent(p.engine);
    let levels = preferences::vintage_levels(&p.vintage).len().max(1);
    let whole = (preferences::ELO_MIN..=preferences::ELO_MAX).contains(&p.elo)
        && [&p.vintage, &p.module, &p.voice_pack, &p.book_file]
            .into_iter()
            .all(|name| is_asset(name))
        && !p.vintage.is_empty()
        && !p.module.is_empty()
        && p.level > 0
        && (opponent != Opponent::Vintage || usize::from(p.level) <= levels);
    if !whole {
        return None;
    }
    Some(PlayingProfile {
        name: name(label)?,
        opponent,
        color: words::color_choice(p.color),
        elo: p.elo,
        vintage: p.vintage.clone(),
        module: p.module.clone(),
        level: p.level,
        cadence: cadence(&p.clock)?,
        tutor: words::tutor_level(p.tutor),
        voice: asset(&p.voice_pack),
        book: asset(&p.book_file),
    })
}

fn load(root: &std::path::Path) -> Option<Vec<PlayingProfile>> {
    use std::io::Read;
    let path = root.join(PATH);
    if root.join("config").is_symlink() || path.is_symlink() {
        return None;
    }
    let mut bytes = vec![];
    match std::fs::File::open(path) {
        Ok(f) => {
            f.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).ok()?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(vec![]),
        Err(_) => return None,
    }
    if bytes.len() > MAX_BYTES
        || bytes.iter().filter(|&&b| b == b'[' || b == b'{').count() > MAX_PROFILES + 1
    {
        return None;
    }
    let entries: Vec<NamedProfile> = serde_json::from_slice(&bytes).ok()?;
    if entries.len() > MAX_PROFILES {
        return None;
    }
    let mut profiles = Vec::new();
    for entry in entries {
        let p = decode(&entry.name, &entry.profile)?;
        if profiles
            .iter()
            .any(|other: &PlayingProfile| other.name == p.name)
        {
            return None;
        }
        profiles.push(p);
    }
    Some(profiles)
}

impl App {
    pub(super) fn load_profiles(&mut self) {
        if self.card && !self.scripted {
            if let Some(profiles) = load(self.files.root()) {
                self.ui.set_profiles(profiles);
                self.profile_revision = Some(0);
            } else {
                warn!("could not read {PATH}, kept unchanged");
            }
        }
    }

    fn keep_profiles(&mut self, profiles: Vec<PlayingProfile>) -> Result<(), WebError> {
        let revision = self.profile_revision.ok_or(WebError::UnreadableProfiles)?;
        if !self.card {
            return Err(WebError::NoCard);
        }
        if self.scripted {
            return Err(WebError::NotAvailable);
        }
        if profiles.len() > MAX_PROFILES {
            return Err(WebError::TooManyProfiles);
        }
        let data: Vec<_> = profiles.iter().map(encode).collect();
        let unreadable = data
            .iter()
            .zip(&profiles)
            .any(|(kept, p)| decode(&kept.name, &kept.profile).as_ref() != Some(p));
        let bytes = serde_json::to_vec(&data).map_err(std::io::Error::from)?;
        if unreadable || bytes.len() > MAX_BYTES {
            return Err(WebError::NotOffered);
        }
        self.write_profiles(&bytes)?;
        self.ui.set_profiles(profiles);
        self.profile_revision = Some(revision.wrapping_add(1));
        Ok(())
    }

    /// Replaces the file whole, or leaves it as it is.
    fn write_profiles(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        use std::io::Write;
        let linked = || std::io::Error::other(format!("{PATH} is a link"));
        let dir = self.files.root().join("config");
        let temp = "config/profiles.json.part";
        // An interrupted save may leave the staging file behind. Never follow it.
        if dir.is_symlink()
            || dir.join("profiles.json").is_symlink()
            || self.files.root().join(temp).is_symlink()
        {
            return Err(linked());
        }
        std::fs::create_dir_all(&dir)?;
        self.files.remove(temp)?;
        let mut f = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(self.files.root().join(temp))?;
        let result = f.write_all(bytes).and_then(|()| f.flush());
        drop(f);
        let result = result.and_then(|()| self.files.rename(temp, PATH));
        if result.is_err()
            && let Err(e) = self.files.remove(temp)
        {
            warn!("{temp} stays on the card: {e}");
        }
        result
    }

    pub(super) fn save_touch_profile(&mut self) {
        if let Some(profile) = self.ui.profile_to_save() {
            let mut list = self.ui.profiles().to_vec();
            list.push(profile);
            if let Err(e) = self.keep_profiles(list) {
                warn!("the profile is not saved: {e}");
                self.ui.profile_save_failed();
            }
        }
    }

    pub(super) fn web_profiles(&self) -> Profiles {
        let items = self.ui.profiles().iter().map(|p| {
            let NamedProfile { name, profile } = encode(p);
            DeviceProfile {
                name,
                profile,
                missing: self.ui.profile_missing(p),
            }
        });
        Profiles {
            revision: self.profile_revision,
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
        if profile.engine != api::Engine::Vintage {
            // The machine chosen before stays, for the next vintage game.
            profile.vintage.clone_from(&base.vintage);
            profile.module.clone_from(&base.vintage_module);
            profile.level = base.vintage_level;
        }
        let p = decode(name, &profile).ok_or(WebError::NotOffered)?;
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
        match self.profile_revision {
            None => Err(WebError::UnreadableProfiles),
            Some(current) if current != revision => Err(WebError::StaleProfiles),
            Some(_) => Ok(self.ui.profiles().to_vec()),
        }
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
