//! Optional personal data. Only named records and catalogue-verified chips
//! cross the network. The HTTP worker does the expensive parsing; the application, which writes
//! the same files, puts a record on the card.
use crate::api::WebError;
use crate::library;
use femtochess_core::personal::Problem;
use femtochess_core::{estimate::Estimate, preferences::Preferences, puzzle, repertoire};
use femtochess_platform::Files;
use femtochess_romset as rom;
use femtochess_storage::{Folder, FolderFiles, Opened, Storage as _};
use std::collections::HashSet;
use std::io::Read as _;

pub(super) const MAX_RECORD: usize = 64 * 1024;
/// The browser applies the same per-file limit to games and ROMs in a backup.
pub(super) const MAX_ROM: usize = library::MAX_FILE;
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
    fn parse(name: &str, text: &str) -> Result<Self, WebError> {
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
            return Err(WebError::InvalidRecord);
        }
        // A damaged record stays where it is.
        fn whole<T>((record, problems): (T, Vec<Problem>)) -> Result<T, WebError> {
            problems
                .is_empty()
                .then_some(record)
                .ok_or(WebError::InvalidRecord)
        }
        Ok(match name {
            "settings.toml" => {
                let mut prefs = whole(Preferences::from_toml(text))?;
                if prefs.voice.iter().chain(&prefs.book).any(|s| !safe_name(s)) {
                    return Err(WebError::InvalidRecord);
                }
                prefs.computer = None;
                Self::Settings(Box::new(prefs))
            }
            "rating.toml" => {
                let e = whole(Estimate::from_toml(text))?;
                if e.games == u32::MAX || e.last.iter().any(|g| !(0.0..=1.0).contains(&g.score)) {
                    return Err(WebError::InvalidRecord);
                }
                Self::Rating(e)
            }
            "puzzles.toml" => {
                let p = whole(puzzle::Progress::from_toml(text, 1500))?;
                if p.streak > p.solved || p.solved.saturating_add(p.failed) == u32::MAX {
                    return Err(WebError::InvalidRecord);
                }
                Self::Puzzles(p)
            }
            "repertoires.toml" => {
                let p = whole(repertoire::Progress::from_toml(text))?;
                match &p.source {
                    Some(repertoire::Source::File(name)) if !library::allowed(name) => {
                        return Err(WebError::InvalidRecord);
                    }
                    Some(repertoire::Source::Book(name)) if !safe_name(name) => {
                        return Err(WebError::InvalidRecord);
                    }
                    _ => (),
                }
                Self::Openings(p)
            }
            _ => return Err(WebError::InvalidRecord),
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

fn records_folder(card: Option<&FolderFiles>) -> Result<Folder, WebError> {
    library::directory(card, "config")
}

fn roms_folder(card: Option<&FolderFiles>) -> Result<Folder, WebError> {
    library::directory(card, library::ROMS)
}

fn known(set: &str) -> bool {
    rom::KNOWN.iter().any(|chip| chip.set == set)
}

/// What `wanted` makes of the names of a folder's files.
fn names(
    folder: &Folder,
    wanted: impl Fn(String) -> Option<String>,
) -> Result<Vec<String>, WebError> {
    let mut names = Vec::new();
    for name in folder.names()? {
        names.extend(wanted(name?));
    }
    Ok(names)
}

pub(super) fn records(card: Option<&FolderFiles>) -> Result<Vec<String>, WebError> {
    names(&records_folder(card)?, |name| {
        RECORDS.contains(&name.as_str()).then_some(name)
    })
}

/// The sets on the card, as `<set>.rom`.
pub(super) fn roms(card: Option<&FolderFiles>) -> Result<Vec<String>, WebError> {
    names(&roms_folder(card)?, |name| {
        let set = name.strip_suffix(".zip").filter(|set| known(set))?;
        Some(format!("{set}.rom"))
    })
}

/// A whole file of at most `limit` bytes.
fn bounded_file(folder: &Folder, name: &str, limit: usize) -> Result<Opened, WebError> {
    let file = library::opened(folder, name)?;
    if file.length() > limit as u64 {
        return Err(WebError::FileTooLarge);
    }
    Ok(file)
}

pub(super) fn export_record(card: Option<&FolderFiles>, name: &str) -> Result<Vec<u8>, WebError> {
    let dir = records_folder(card)?;
    if !RECORDS.contains(&name) {
        return Err(WebError::FileNotFound);
    }
    let mut file = bounded_file(&dir, name, MAX_RECORD)?;
    let mut data = vec![0; file.length() as usize];
    file.read_exact(&mut data)?;
    let text = str::from_utf8(&data).map_err(|_| WebError::InvalidRecord)?;
    Ok(RecordData::parse(name, text)?.text().into_bytes())
}

/// A set's chips. Never the archive itself, nor what else it holds.
pub(super) fn export_rom(card: Option<&FolderFiles>, set: &str) -> Result<Vec<u8>, WebError> {
    let dir = roms_folder(card)?;
    if !known(set) {
        return Err(WebError::FileNotFound);
    }
    // Holding a DOS archive and its uncompressed graphics together can
    // exhaust PSRAM while a game is running.
    let mut archive = bounded_file(&dir, &format!("{set}.zip"), MAX_ROM)?;
    rom::read_set(&mut archive, set)
        .map(rom::VerifiedSet::into_bytes)
        .map_err(|e| {
            log::warn!("engines/retro/{set}.zip: {e}");
            match e {
                rom::ReadError::Set(rom::SetError::NoMemory) => WebError::TransferFailed,
                _ => WebError::InvalidRom,
            }
        })
}

/// A record a browser gives back, checked, to put on the card where there is none.
#[derive(Debug)]
pub struct StagedRecord {
    /// On the card.
    path: String,
    record: RecordData,
}

impl StagedRecord {
    pub fn shared(&self) -> bool {
        matches!(self.record, RecordData::Settings(_))
    }

    pub(super) fn prepare(
        card: Option<&FolderFiles>,
        name: &str,
        text: &str,
    ) -> Result<Self, WebError> {
        let record = RecordData::parse(name, text)?;
        // Nothing but what a device writes. An earlier release's record may lack some of the lines.
        let written = record.text();
        let lines: HashSet<&str> = written.lines().collect();
        if !text.lines().all(|line| lines.contains(line)) {
            return Err(WebError::InvalidRecord);
        }
        if !records_folder(card)?.is_free(name)? {
            return Err(WebError::FileExists);
        }
        Ok(Self {
            path: format!("config/{name}"),
            record,
        })
    }

    /// The app thread rechecks its idle state before committing. Local progress
    /// saves run on that same thread, so they cannot race the check.
    pub fn commit(self, card: &mut dyn Files) -> Result<RecordData, WebError> {
        if card.read_kept(&self.path)?.is_some() {
            return Err(WebError::FileExists);
        }
        card.write_atomic(&self.path, self.record.text().as_bytes())?;
        Ok(self.record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key;
    use std::fs;

    #[test]
    fn only_known_records_are_exported_and_an_interrupted_transfer_leaves_no_files() {
        let root = std::env::temp_dir().join(key().expect("folder"));
        let src = root.join("source");
        let dst = root.join("target");
        fs::create_dir_all(src.join("config")).expect("folder");
        let source = FolderFiles::new(src.clone());
        let target = FolderFiles::new(dst.clone());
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
        assert_eq!(records(Some(&source)), Ok(vec!["settings.toml".into()]));
        for name in ["wifi.toml", "../config/settings.toml", "/settings.toml"] {
            assert_eq!(
                export_record(Some(&source), name),
                Err(WebError::FileNotFound)
            );
        }
        let bytes = export_record(Some(&source), "settings.toml").expect("settings");
        let text = std::str::from_utf8(&bytes).expect("utf8");
        assert!(
            !text.contains("private-id")
                && !text.contains("my computer")
                && !text.contains("not in export")
        );
        let stage = |text: &str| StagedRecord::prepare(Some(&target), "settings.toml", text);
        for bad in [
            original.as_str(),
            "bad toml",
            "[game]\nmaia_follows = -2147483648\n",
            &format!("{text}\n# extra"),
        ] {
            let refused = stage(bad).expect_err("it is no record of a device");
            assert_eq!(refused, WebError::InvalidRecord, "{bad}");
        }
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
        assert_eq!(
            old.commit(&mut card).expect_err("another came first"),
            WebError::FileExists
        );
        assert_eq!(stage(text).expect_err("there is one"), WebError::FileExists);
        assert_eq!(
            fs::read(dst.join("config/settings.toml")).expect("copy"),
            bytes
        );
        fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn every_set_of_roms_may_be_backed_up() {
        for chip in &rom::KNOWN {
            let size: usize = rom::set_files(chip.set).map(|chip| chip.size).sum();
            assert!(size <= MAX_ROM, "{}: {size}", chip.set);
        }
    }

    #[test]
    #[ignore = "needs the largest ROM set in the catalogue"]
    fn the_largest_set_can_be_exported_after_restoring_it() {
        let set = rom::KNOWN
            .iter()
            .map(|chip| chip.set)
            .max_by_key(|set| rom::set_files(set).map(|chip| chip.size).sum::<usize>())
            .expect("the catalogue contains at least one set");
        let archive = femtochess_test_support::rom_archive(set);
        let chips = rom::load_set(&archive, set).expect("catalogued chips");
        let root = tempfile::tempdir().expect("temporary card");
        let files = FolderFiles::new(root.path().to_owned());
        library::install_rom(
            Some(&files),
            set,
            chips.bytes().len(),
            &mut chips.bytes(),
            &std::sync::atomic::AtomicBool::new(false),
        )
        .expect("restore the set");
        let exported = export_rom(Some(&files), set).expect("export the restored ZIP");
        assert!(exported == chips.bytes());
    }

    #[test]
    fn validate_progress_and_never_serve_a_raw_zip() {
        let root = std::env::temp_dir().join(key().expect("folder"));
        let files = FolderFiles::new(root.clone());
        let card = Some(&files);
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
            assert_eq!(export_record(card, name).expect("export"), text.as_bytes());
        }
        // As 0.2.7 wrote it, without the ratings' history.
        let earlier = puzzles.to_toml().replace("history = []\n", "");
        assert_ne!(earlier, puzzles.to_toml());
        fs::write(root.join("config/puzzles.toml"), &earlier).expect("written");
        assert_eq!(
            export_record(card, "puzzles.toml").expect("export"),
            puzzles.to_toml().as_bytes()
        );
        let other = FolderFiles::new(root.join("other"));
        assert!(StagedRecord::prepare(Some(&other), "puzzles.toml", &earlier).is_ok());
        let mut bad = repertoire::Progress::default();
        bad.source = Some(repertoire::Source::Book("../other".into()));
        assert!(RecordData::parse("repertoires.toml", &bad.to_toml()).is_err());
        assert!(RecordData::parse("rating.toml", &"x".repeat(MAX_RECORD + 1)).is_err());
        let dir = root.join("engines/retro");
        fs::create_dir_all(&dir).expect("folder");
        fs::write(dir.join("unknown.zip"), b"private").expect("other");
        fs::write(dir.join("rebel5.zip"), b"private").expect("invalid");
        assert_eq!(roms(card), Ok(vec!["rebel5.rom".into()]));
        for (set, code) in [
            ("unknown", WebError::FileNotFound),
            ("rebel5", WebError::InvalidRom),
            ("../rebel5", WebError::FileNotFound),
        ] {
            assert_eq!(export_rom(card, set), Err(code), "{set}");
        }
        fs::remove_dir_all(root).expect("cleanup");
    }
}
