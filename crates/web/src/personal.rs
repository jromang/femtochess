//! Optional personal data. Only named records and catalogue-verified chips
//! cross the network. The HTTP worker does the expensive parsing; the application, which writes
//! the same files, puts a record on the card.
use super::{PathBuf, Read, Value, invalid, io, json, library};
use femtochess_core::personal::Problem;
use femtochess_core::{estimate::Estimate, preferences::Preferences, puzzle, repertoire};
use femtochess_platform::Files;
use femtochess_retro::rom;
use femtochess_storage::Storage as _;
use std::{collections::HashSet, fs, path::Path};

pub(super) const MAX_RECORD: usize = 64 * 1024;
const RECORDS: [&str; 4] = [
    "settings.toml",
    "rating.toml",
    "puzzles.toml",
    "repertoires.toml",
];

#[derive(Debug)]
pub enum RecordData {
    Settings(Box<Preferences>),
    Rating(Estimate),
    Puzzles(puzzle::Progress),
    Openings(repertoire::Progress),
}

fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':', '"'])
        && !name.chars().any(char::is_control)
}

impl RecordData {
    fn parse(name: &str, text: &str) -> io::Result<Self> {
        // Device-generated TOML is shallow. Reject oversized/nested input before
        // asking the TOML reader to parse it on the firmware's limited stack.
        if text.is_empty()
            || text.len() > MAX_RECORD
            || text.lines().any(|line| {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    return false;
                }
                if line.starts_with('[') {
                    // Sections, [files."name.pgn"] and [[last]] only.
                    return line.matches('.').count() > 8 || line.matches('[').count() > 2;
                }
                let Some((key, value)) = line.split_once('=') else {
                    return true;
                };
                !key.trim()
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    || value.trim_start().starts_with('{')
                    || (value.trim_start().starts_with('[')
                        && (!value.contains(']')
                            || value.matches('[').count() > 1
                            || value.contains('{')))
            })
        {
            return Err(invalid());
        }
        // A damaged record stays where it is.
        fn whole<T>((record, problems): (T, Vec<Problem>)) -> io::Result<T> {
            problems.is_empty().then_some(record).ok_or_else(invalid)
        }
        Ok(match name {
            "settings.toml" => {
                let mut prefs = whole(Preferences::from_toml(text))?;
                if prefs.voice.iter().chain(&prefs.book).any(|s| !safe_name(s)) {
                    return Err(invalid());
                }
                prefs.computer = None;
                Self::Settings(Box::new(prefs))
            }
            "rating.toml" => {
                let e = whole(Estimate::from_toml(text))?;
                if e.games == u32::MAX || e.last.iter().any(|g| !(0.0..=1.0).contains(&g.score)) {
                    return Err(invalid());
                }
                Self::Rating(e)
            }
            "puzzles.toml" => {
                let p = whole(puzzle::Progress::from_toml(text, 1500))?;
                if p.streak > p.solved || p.solved.saturating_add(p.failed) == u32::MAX {
                    return Err(invalid());
                }
                Self::Puzzles(p)
            }
            "repertoires.toml" => {
                let p = whole(repertoire::Progress::from_toml(text))?;
                match &p.source {
                    Some(repertoire::Source::File(name)) if !library::allowed(name) => {
                        return Err(invalid());
                    }
                    Some(repertoire::Source::Book(name)) if !safe_name(name) => {
                        return Err(invalid());
                    }
                    _ => (),
                }
                Self::Openings(p)
            }
            _ => return Err(invalid()),
        })
    }

    fn text(&self) -> String {
        match self {
            Self::Settings(p) => p.to_toml(),
            Self::Rating(p) => p.to_toml(),
            Self::Puzzles(p) => p.to_toml(),
            Self::Openings(p) => p.to_toml(),
        }
    }
}

fn folder(root: Option<&Path>, kind: &str) -> io::Result<PathBuf> {
    match kind {
        "config" => library::directory(root, "config"),
        "roms" => library::directory(Some(&library::directory(root, "engines")?), "retro"),
        _ => Err(invalid()),
    }
}

fn known(set: &str) -> bool {
    rom::KNOWN.iter().any(|chip| chip.set == set)
}

pub(super) fn list(root: Option<&Path>, kind: &str) -> io::Result<Value> {
    let dir = folder(root, kind)?;
    let mut names = Vec::new();
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(json!([])),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if !entry.file_type()?.is_file() {
            continue;
        }
        if kind == "config" && RECORDS.contains(&name.as_str()) {
            names.push(name);
        } else if kind == "roms"
            && let Some(set) = name.strip_suffix(".zip").filter(|s| known(s))
        {
            names.push(format!("{set}.rom"));
        }
    }
    Ok(json!(names))
}

pub(super) fn export(root: Option<&Path>, kind: &str, name: &str) -> io::Result<Vec<u8>> {
    let dir = folder(root, kind)?;
    let (path, limit) = match kind {
        "config" if RECORDS.contains(&name) => (dir.join(name), MAX_RECORD),
        "roms" if known(name) => (dir.join(format!("{name}.zip")), 2 * 1024 * 1024),
        _ => return Err(invalid()),
    };
    if path.is_symlink() || !path.is_file() || path.metadata()?.len() > limit as u64 {
        return Err(invalid());
    }
    let mut data = Vec::new();
    fs::File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut data)?;
    if data.len() > limit {
        return Err(invalid());
    }
    if kind == "roms" {
        // Never send the source ZIP or any unrelated entries it contains.
        return rom::load_set(&data, name)
            .map(rom::VerifiedSet::into_bytes)
            .ok_or_else(invalid);
    }
    let text = std::str::from_utf8(&data).map_err(|_| invalid())?;
    Ok(RecordData::parse(name, text)?.text().into_bytes())
}

/// A record a browser gives back, checked, to put on the card where there is none.
#[derive(Debug)]
pub struct StagedRecord {
    /// On the card.
    path: String,
    record: RecordData,
}

impl StagedRecord {
    pub(super) fn prepare(root: Option<&Path>, name: &str, text: &str) -> io::Result<Self> {
        let record = RecordData::parse(name, text)?;
        // Nothing but what a device writes. An earlier release's record may lack some of the lines.
        let written = record.text();
        let lines: HashSet<&str> = written.lines().collect();
        if !text.lines().all(|line| lines.contains(line)) {
            return Err(invalid());
        }
        let dest = folder(root, "config")?.join(name);
        if dest.is_symlink() || dest.try_exists()? {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        Ok(Self {
            path: format!("config/{name}"),
            record,
        })
    }

    /// The app thread rechecks its idle state before committing. Local progress
    /// saves run on that same thread, so they cannot race the check.
    pub fn commit(self, card: &mut dyn Files) -> io::Result<RecordData> {
        if card.read_kept(&self.path)?.is_some() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        card.write_atomic(&self.path, self.record.text().as_bytes())?;
        Ok(self.record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key;
    use femtochess_storage::FolderFiles;

    #[test]
    fn only_known_records_are_exported_and_an_interrupted_transfer_leaves_no_files() {
        let root = std::env::temp_dir().join(key().expect("folder"));
        let src = root.join("source");
        let dst = root.join("target");
        fs::create_dir_all(src.join("config")).expect("folder");
        let p = Preferences {
            computer: Some(("private-id".into(), "my computer".into())),
            language: "nl".into(),
            ..Preferences::default()
        };
        let original = p.to_toml();
        fs::write(
            src.join("config/settings.toml"),
            format!("{original}\n# not in export"),
        )
        .expect("settings");
        fs::write(src.join("config/wifi.toml"), "private").expect("secret");
        assert_eq!(
            list(Some(&src), "config").expect("list"),
            json!(["settings.toml"])
        );
        for name in ["wifi.toml", "../config/settings.toml", "/settings.toml"] {
            assert!(export(Some(&src), "config", name).is_err());
        }
        let bytes = export(Some(&src), "config", "settings.toml").expect("settings");
        let text = std::str::from_utf8(&bytes).expect("utf8");
        assert!(
            !text.contains("private-id")
                && !text.contains("my computer")
                && !text.contains("not in export")
        );
        let stage = |text: &str| StagedRecord::prepare(Some(&dst), "settings.toml", text);
        assert!(stage(&original).is_err());
        assert!(stage("bad toml").is_err());
        assert!(stage("[game]\nmaia_follows = -2147483648\n").is_err());
        assert!(stage(&format!("{text}\n# extra")).is_err());
        drop(stage(text).expect("stage"));
        assert!(!dst.exists());
        let mut card = FolderFiles::new(dst.clone());
        let old = stage(text).expect("pending");
        let RecordData::Settings(saved) = stage(text)
            .expect("settings")
            .commit(&mut card)
            .expect("new")
        else {
            panic!("type")
        };
        assert_eq!(saved.language, "nl");
        assert_eq!(saved.computer, None);
        assert!(old.commit(&mut card).is_err());
        assert!(stage(text).is_err());
        assert_eq!(
            fs::read(dst.join("config/settings.toml")).expect("copy"),
            bytes
        );
        fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn validate_progress_and_never_serve_a_raw_zip() {
        let root = std::env::temp_dir().join(key().expect("folder"));
        let card = Some(root.as_path());
        let mut puzzles = puzzle::Progress::new(1550);
        puzzles.solved = 19;
        let rating = Estimate {
            games: 1,
            rating: Some(puzzles.rating),
            last: vec![femtochess_core::estimate::Counted {
                opponent: "MicroChess".into(),
                score: 0.5,
                change: 5,
            }],
        };
        for (name, text) in [
            ("puzzles.toml", puzzles.to_toml()),
            ("rating.toml", rating.to_toml()),
            (
                "repertoires.toml",
                repertoire::Progress::default().to_toml(),
            ),
        ] {
            StagedRecord::prepare(card, name, &text)
                .expect("valid")
                .commit(&mut FolderFiles::new(root.clone()))
                .expect("new");
            assert_eq!(
                export(card, "config", name).expect("export"),
                text.as_bytes()
            );
        }
        // As 0.2.7 wrote it, without the ratings' history.
        let earlier = puzzles.to_toml().replace("history = []\n", "");
        assert_ne!(earlier, puzzles.to_toml());
        fs::write(root.join("config/puzzles.toml"), &earlier).expect("written");
        assert_eq!(
            export(card, "config", "puzzles.toml").expect("export"),
            puzzles.to_toml().as_bytes()
        );
        assert!(StagedRecord::prepare(Some(&root.join("other")), "puzzles.toml", &earlier).is_ok());
        let mut bad = repertoire::Progress::default();
        bad.source = Some(repertoire::Source::Book("../other".into()));
        assert!(RecordData::parse("repertoires.toml", &bad.to_toml()).is_err());
        assert!(RecordData::parse("rating.toml", &"x".repeat(MAX_RECORD + 1)).is_err());
        let dir = root.join("engines/retro");
        fs::create_dir_all(&dir).expect("folder");
        fs::write(dir.join("unknown.zip"), b"private").expect("other");
        fs::write(dir.join("rebel5.zip"), b"private").expect("invalid");
        assert_eq!(list(card, "roms").expect("list"), json!(["rebel5.rom"]));
        for set in ["unknown", "rebel5", "../rebel5"] {
            assert!(export(card, "roms", set).is_err());
        }
        fs::remove_dir_all(root).expect("cleanup");
    }
}
