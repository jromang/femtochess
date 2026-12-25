//! Shared playing profiles on the card. Names, pack IDs and clock text are
//! stable across restarts, book reordering and device language changes.
use super::{App, Files, Opponent, preferences, ui_model, warn};
use femtochess_core::{
    clock::Cadence,
    preferences::{CADENCES, ColorChoice, TutorLevel},
};
use serde_json::{Value, json};
use ui_model::{MAX_PROFILES, PlayingProfile};

const PATH: &str = "config/profiles.json";
const MAX_BYTES: usize = 16 * 1024;

fn name(v: &Value) -> Option<String> {
    let n = v.as_str()?.trim();
    (!n.is_empty()
        && n.chars().count() <= 24
        && !n.chars().any(char::is_control)
        && !n.contains(['{', '[']))
    .then(|| n.to_owned())
}

#[expect(
    clippy::option_option,
    reason = "asked or not, and what for: a type of its own comes with #285"
)]
fn asset(v: &Value) -> Option<Option<String>> {
    let s = v.as_str()?;
    if s.is_empty() {
        return Some(None);
    }
    (s.len() <= 255
        && !s.starts_with('.')
        && !s.contains(['/', '\\', ':', '[', '{'])
        && !s.chars().any(char::is_control))
    .then(|| Some(s.to_owned()))
}

fn encode(p: &PlayingProfile) -> Value {
    json!({"name":p.name,"engine":format!("{:?}",p.opponent),"color":format!("{:?}",p.color),
        "elo":p.elo,"vintage":p.vintage,"level":p.level,"module":p.module,
        "clock":p.cadence.text(),"voicePack":p.voice.as_deref().unwrap_or(""),
        "bookFile":p.book.as_deref().unwrap_or(""),"tutor":p.tutor.name()})
}

fn decode(data: &Value) -> Option<PlayingProfile> {
    let opponent = match data["engine"].as_str()? {
        "HumanLike" => Opponent::HumanLike,
        "Strong" => Opponent::Strong,
        "Vintage" => Opponent::Vintage,
        _ => return None,
    };
    let color = match data["color"].as_str()? {
        "White" => ColorChoice::White,
        "Black" => ColorChoice::Black,
        "Random" => ColorChoice::Random,
        _ => return None,
    };
    let elo = u32::try_from(data["elo"].as_u64()?).ok()?;
    if !(preferences::ELO_MIN..=preferences::ELO_MAX).contains(&elo) {
        return None;
    }
    let vintage = asset(&data["vintage"])??;
    let module = asset(&data["module"])??;
    let level = u8::try_from(data["level"].as_u64()?).ok()?;
    if level == 0
        || (opponent == Opponent::Vintage
            && usize::from(level) > preferences::vintage_levels(&vintage).len().max(1))
    {
        return None;
    }
    let clock = data["clock"].as_str()?;
    // Bound numeric fields before the minutes-to-seconds conversion.
    if clock.len() > 48
        || clock
            .split(|c: char| !c.is_ascii_digit())
            .any(|n| n.len() > 9)
    {
        return None;
    }
    let cadence = Cadence::parse(clock)?;
    if cadence.text() != clock {
        return None;
    }
    let tutor = TutorLevel::ALL
        .into_iter()
        .find(|t| Some(t.name()) == data["tutor"].as_str())?;
    Some(PlayingProfile {
        name: name(&data["name"])?,
        opponent,
        color,
        elo,
        vintage,
        module,
        level,
        cadence,
        tutor,
        voice: asset(&data["voicePack"])?,
        book: asset(&data["bookFile"])?,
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
    let entries: Vec<Value> = serde_json::from_slice(&bytes).ok()?;
    if entries.len() > MAX_PROFILES {
        return None;
    }
    let mut profiles = Vec::new();
    for entry in entries {
        let p = decode(&entry)?;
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

    fn keep_profiles(&mut self, profiles: Vec<PlayingProfile>) -> Option<()> {
        let revision = self.profile_revision?;
        if !self.card || self.scripted || profiles.len() > MAX_PROFILES {
            return None;
        }
        let data = profiles.iter().map(encode).collect::<Vec<_>>();
        let bytes = serde_json::to_vec(&data).ok()?;
        if bytes.len() > MAX_BYTES
            || data
                .iter()
                .zip(&profiles)
                .any(|(v, p)| decode(v).as_ref() != Some(p))
        {
            return None;
        }
        let dir = self.files.root().join("config");
        if dir.is_symlink() || dir.join("profiles.json").is_symlink() {
            return None;
        }
        std::fs::create_dir_all(&dir).ok()?;
        let temp = "config/profiles.json.part";
        // An interrupted save may leave the staging file behind. Never follow it.
        if self.files.root().join(temp).is_symlink() {
            return None;
        }
        self.files.remove(temp).ok()?;
        let mut f = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(self.files.root().join(temp))
            .ok()?;
        use std::io::Write;
        let result = f.write_all(&bytes).and_then(|()| f.flush());
        drop(f);
        if result.and_then(|()| self.files.rename(temp, PATH)).is_err() {
            let _ = self.files.remove(temp);
            return None;
        }
        self.ui.set_profiles(profiles);
        self.profile_revision = Some(revision.wrapping_add(1));
        Some(())
    }

    pub(super) fn save_touch_profile(&mut self) {
        if let Some(profile) = self.ui.profile_to_save() {
            let mut list = self.ui.profiles().to_vec();
            list.push(profile);
            if self.keep_profiles(list).is_none() {
                self.ui.profile_save_failed();
            }
        }
    }

    pub(super) fn profile_list(&self) -> Value {
        let items: Vec<_> = self
            .ui
            .profiles()
            .iter()
            .map(|p| {
                let mut v = encode(p);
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
        let p = decode(&data)?;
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
        let label = name(&a["value"])?;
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
