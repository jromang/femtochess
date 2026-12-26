//! Shared playing profiles on the card. Names, pack IDs and clock text are
//! stable across restarts, book reordering and device language changes.
//!
//! `config/profiles.json` is a list of [`Kept`] in JSON. That is its version 1: another would be an
//! object with its `version`.
use super::kept::Reading;
use super::{App, Opponent, preferences, ui_model};
use femtochess_core::{
    clock::Cadence,
    personal::Problem,
    preferences::{CADENCES, ColorChoice, TutorLevel},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ui_model::{HostEvent, MAX_PROFILES, PlayingProfile, ProfileNews};

const PATH: &str = "config/profiles.json";
const MAX_BYTES: usize = 16 * 1024;
/// How deep the file goes at most: a list of profiles, in a later version's object. Reading deeper
/// costs stack.
const DEPTH: usize = 3;

fn name(v: &str) -> Option<String> {
    let n = v.trim();
    (!n.is_empty() && n.chars().count() <= 24 && !n.chars().any(char::is_control))
        .then(|| n.to_owned())
}

/// The name of a file of the card, or of a ROM set.
fn asset(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 255
        && !s.starts_with('.')
        && !s.contains(['/', '\\', ':'])
        && !s.chars().any(char::is_control)
}

/// The engines' names in the file and for the browser.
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

/// A profile in the file, and as the browser has it.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    /// Empty: none.
    book_file: String,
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
    /// The profile, when each value is one the device takes.
    fn profile(self) -> Option<PlayingProfile> {
        let named = |file: &String| file.is_empty() || asset(file);
        let levels = preferences::vintage_levels(&self.vintage).len().max(1);
        let good = (preferences::ELO_MIN..=preferences::ELO_MAX).contains(&self.elo)
            && asset(&self.vintage)
            && asset(&self.module)
            && named(&self.voice_pack)
            && named(&self.book_file)
            && self.level > 0
            && (self.engine != Opponent::Vintage || usize::from(self.level) <= levels)
            // Bound numeric fields before the minutes-to-seconds conversion.
            && self.clock.len() <= 48
            && self
                .clock
                .split(|c: char| !c.is_ascii_digit())
                .all(|n| n.len() <= 9);
        if !good {
            return None;
        }
        let chosen = |file: String| (!file.is_empty()).then_some(file);
        Some(PlayingProfile {
            name: name(&self.name)?,
            opponent: self.engine,
            color: self.color,
            elo: self.elo,
            vintage: self.vintage,
            level: self.level,
            module: self.module,
            cadence: Cadence::parse(&self.clock).filter(|c| c.text() == self.clock)?,
            tutor: TutorLevel::ALL
                .into_iter()
                .find(|t| t.name() == self.tutor)?,
            voice: chosen(self.voice_pack),
            book: chosen(self.book_file),
        })
    }
}

fn decode(data: Value) -> Option<PlayingProfile> {
    serde_json::from_value::<Kept>(data).ok()?.profile()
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
        let shown = entry.to_string();
        match decode(entry) {
            Some(p)
                if profiles.len() < MAX_PROFILES && profiles.iter().all(|o| o.name != p.name) =>
            {
                profiles.push(p);
            }
            _ => problems.push(Problem::value(format!("[{i}]"), shown)),
        }
    }
    (profiles, problems)
}

impl App {
    pub(super) fn load_profiles(&mut self, reading: &mut Reading) {
        if self.card && !self.scripted {
            let profiles = reading.read(PATH, read).unwrap_or_default();
            self.tell(HostEvent::Profiles(ProfileNews::Kept(profiles)));
            self.profile_revision = Some(0);
        }
    }

    fn keep_profiles(&mut self, profiles: Vec<PlayingProfile>) -> Option<()> {
        let revision = self.profile_revision?;
        if profiles.len() > MAX_PROFILES {
            return None;
        }
        let text = encode(&profiles).ok()?;
        // Only what the next start reads.
        if read(&text) != (profiles.clone(), Vec::new()) || !self.keep(PATH, &text) {
            return None;
        }
        self.tell(HostEvent::Profiles(ProfileNews::Kept(profiles)));
        self.profile_revision = Some(revision.wrapping_add(1));
        Some(())
    }

    pub(super) fn save_touch_profile(&mut self) {
        if let Some(profile) = self.ui.profile_to_save() {
            let mut list = self.ui.profiles().to_vec();
            list.push(profile);
            if self.keep_profiles(list).is_none() {
                self.tell(HostEvent::Profiles(ProfileNews::NotSaved));
            }
        }
    }

    pub(super) fn profile_list(&self) -> Value {
        let items: Vec<_> = self
            .ui
            .profiles()
            .iter()
            .map(|p| {
                let mut v = json!(Kept::from(p));
                v["missing"] = json!(self.ui.profile_missing(p));
                v
            })
            .collect();
        json!({"revision":self.profile_revision,"limit":MAX_PROFILES,"items":items})
    }

    /// Validate the complete draft before changing either the live UI or the card.
    pub(super) fn web_profile(&self, a: &Value, label: &str) -> Option<PlayingProfile> {
        let mut data = a.clone();
        let base = self.ui.preferences();
        data["name"] = json!(label);
        if data["engine"] != "Vintage" {
            data["vintage"] = json!(base.vintage);
            data["module"] = json!(base.vintage_module);
            data["level"] = json!(base.vintage_level);
        } else if data.get("module").is_none() {
            data["module"] = json!("auto");
        }
        if data.get("clock").is_none() {
            let cadence = if a["cadence"].is_null() {
                base.cadence
            } else {
                *CADENCES
                    .iter()
                    .flat_map(|group| group.iter())
                    .nth(usize::try_from(a["cadence"].as_u64()?).ok()?)?
            };
            data["clock"] = json!(cadence.text());
        }
        if data.get("voicePack").is_none() {
            data["voicePack"] = json!("");
        }
        if data.get("bookFile").is_none() {
            data["bookFile"] = json!("");
        }
        if data.get("tutor").is_none() {
            data["tutor"] = json!(base.tutor.name());
        }
        let p = decode(data)?;
        if p.cadence != base.cadence
            && !CADENCES.iter().any(|group| group.contains(&p.cadence))
            && !base.custom_times.contains(&Some(p.cadence))
            && !self
                .ui
                .profiles()
                .iter()
                .any(|other| other.cadence == p.cadence)
        {
            return None;
        }
        self.ui.profile_missing(&p).is_none().then_some(p)
    }

    pub(super) fn edit_profile(&mut self, a: &Value) -> Option<Value> {
        if a["revision"].as_u64()? != self.profile_revision? {
            return None;
        }
        let mut list = self.ui.profiles().to_vec();
        let label = name(a["value"].as_str()?)?;
        if a["op"] == "deleteProfile" {
            let i = list.iter().position(|p| p.name == label)?;
            list.remove(i);
        } else {
            let profile = self.web_profile(a, &label)?;
            let previous = a["previous"].as_str().unwrap_or("");
            if list.iter().any(|p| p.name == label && p.name != previous) {
                return None;
            }
            if previous.is_empty() {
                list.push(profile);
            } else {
                let i = list.iter().position(|p| p.name == previous)?;
                list[i] = profile;
            }
        }
        self.keep_profiles(list)?;
        Some(json!(true))
    }
}

#[cfg(test)]
mod tests;
