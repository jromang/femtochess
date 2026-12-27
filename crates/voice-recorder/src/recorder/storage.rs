//! What a reading leaves on the card: its folder, a file for each line, then the archive.

use std::fs::{self, File};
use std::io::{BufWriter, Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use femtochess_bounded::read_whole;
use femtochess_i18n::Language;
use femtochess_voice_commands::resample;
use log::warn;
use serde_json::{Value, json};

use super::Config;
use crate::lines::{Kind, LISTS, Line, Script, slug};
use crate::sound::{LONGEST_FILE, RATE, flac, unflac};
use crate::zip::{OVERHEAD, Zip};

/// The forum takes 10 MB a file.
const LIMIT: usize = 10_000_000;
/// In a reading's folder, the parts heard again and approved.
const REVIEWED: &str = "reviewed";
/// In a reading's folder and in its archive, what is told of the reader and of the device.
const ABOUT: &str = "session.json";
const AGES: [&str; 4] = ["0-12", "13-17", "18-59", "60+"];

/// What the reader answers.
#[derive(Clone, Copy, Debug)]
pub(super) struct Answers {
    pub(super) native: Option<bool>,
    /// Among [`AGES`].
    pub(super) age: Option<usize>,
    /// A woman, a man, or not told.
    pub(super) gender: usize,
    /// The recordings may be published.
    pub(super) publish: bool,
}

impl Answers {
    /// A parent agrees for the reader.
    pub(super) fn minor(&self) -> bool {
        self.age.is_some_and(|age| age < 2)
    }
}

/// A reading: who reads, what, and where it is kept.
#[derive(Clone, Debug)]
pub(super) struct Session {
    /// Where its own folder is, and the archive goes.
    parent: PathBuf,
    /// "fr-board-3F7A-B": the folder's name and the archive's.
    name: String,
    about: Value,
    pub(super) script: Script,
}

/// A file made for the forum.
#[derive(Clone, Debug)]
pub(super) struct Archive {
    pub(super) name: String,
    pub(super) size: u32,
}

/// What a reading's own file says of it.
fn read_about(path: &Path) -> Result<Value> {
    Ok(serde_json::from_str(&fs::read_to_string(path)?)?)
}

impl Session {
    /// The reader agreed: the reading's folder, with what they answered.
    pub(super) fn begin(config: &Config, answers: Answers) -> Result<Session> {
        let language = config.language;
        let list = LISTS[config.chance as usize % LISTS.len()];
        let number = format!("{:04X}", config.chance >> 16);
        let gender = ["woman", "man"].get(answers.gender);
        let about = json!({
            "version": 1,
            "language": language.code(),
            "list": list,
            "nickname": format!("board-{number}"),
            "native": answers.native,
            "age": answers.age.and_then(|i| AGES.get(i)),
            "gender": gender,
            "parentAgreed": answers.minor(),
            "publish": answers.publish,
            "device": config.device,
        });
        let session = Session {
            parent: config.folder.clone(),
            name: format!("{}-board-{number}-{list}", language.code()),
            about,
            script: Script::new(language, list),
        };
        fs::create_dir_all(session.folder())?;
        let about = format!("{:#}\n", session.about);
        fs::write(session.folder().join(ABOUT), about)?;
        session.approve(0);
        Ok(session)
    }

    /// The reading that has a folder on the card, in the device's language.
    pub(super) fn unfinished(config: &Config) -> Option<Session> {
        let entries = fs::read_dir(&config.folder).inspect_err(|e| {
            if e.kind() != ErrorKind::NotFound {
                warn!("recorder: {}: {e}", config.folder.display());
            }
        });
        entries.into_iter().flatten().flatten().find_map(|entry| {
            let name = entry.file_name().to_str()?.to_string();
            let about = read_about(&entry.path().join(ABOUT))
                .inspect_err(|e| warn!("recorder: the reading {name} is passed over: {e}"))
                .ok()?;
            let list = about["list"].as_str()?;
            if about["language"] != config.language.code() || !LISTS.contains(&list) {
                return None;
            }
            Some(Session {
                parent: config.folder.clone(),
                script: Script::new(config.language, list),
                name,
                about,
            })
        })
    }

    fn folder(&self) -> PathBuf {
        self.parent.join(&self.name)
    }

    /// How many of its lines are recorded, from the first.
    pub(super) fn recorded(&self) -> usize {
        let names: Vec<String> = fs::read_dir(self.folder())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        (0..self.script.lines.len())
            .take_while(|i| {
                let number = format!("{:03}-", i + 1);
                names.iter().any(|name| name.starts_with(&number))
            })
            .count()
    }

    /// The parts heard again and approved, if that was kept: else they are heard again.
    pub(super) fn reviewed(&self) -> Option<usize> {
        let kept = fs::read_to_string(self.folder().join(REVIEWED)).ok()?;
        kept.parse().ok()
    }

    /// The parts approved, kept for a next time.
    pub(super) fn approve(&self, parts: usize) {
        if let Err(e) = fs::write(self.folder().join(REVIEWED), parts.to_string()) {
            // They are heard again, no more.
            warn!("recorder: the parts approved not kept: {e}");
        }
    }

    fn file(&self, index: usize) -> Result<PathBuf> {
        let line = self.script.lines.get(index);
        let line = line.ok_or_else(|| Error::new(ErrorKind::NotFound, "no such line"))?;
        Ok(self.folder().join(file_name(index, line)))
    }

    /// Keeps a line's recording, at `rate`.
    pub(super) fn keep(&self, index: usize, samples: &[f32], rate: u32) -> Result<()> {
        fs::write(self.file(index)?, flac(&resample(samples, rate, RATE)))
    }

    /// A line's recording, from the card, at `rate`.
    pub(super) fn recording(&self, index: usize, rate: u32) -> Result<Arc<[i16]>> {
        let file = File::open(self.file(index)?)?;
        let bytes = read_whole(file, "a recording", LONGEST_FILE).map_err(|e| match e {
            femtochess_bounded::Error::Io(e) => e,
            e => Error::new(ErrorKind::InvalidData, e),
        })?;
        let samples = unflac(&bytes)
            .ok_or_else(|| Error::new(ErrorKind::InvalidData, "not a recording of ours"))?;
        let samples: Vec<f32> = samples.iter().map(|&x| f32::from(x) / 32_768.0).collect();
        let sound = resample(&samples, RATE, rate);
        Ok(sound.iter().map(|x| (x * 32_767.0) as i16).collect())
    }

    /// Removes a line's recording: the line is read again.
    pub(super) fn remove(&self, index: usize) {
        if let Err(e) = self.file(index).and_then(fs::remove_file) {
            // The next recording of the line takes its place.
            warn!("recorder: line {} not removed: {e}", index + 1);
        }
    }

    /// Removes the reading.
    pub(super) fn erase(self) {
        if let Err(e) = fs::remove_dir_all(self.folder()) {
            warn!("recorder: {} not erased: {e}", self.name);
        }
    }

    /// The agreement as the reader gave it.
    fn agreement(&self, language: Language) -> String {
        let yes = self.about["publish"] == true;
        let mut texts = Vec::new();
        if self.about["parentAgreed"] == true {
            texts.push(language.text("voice-parent"));
        }
        texts.extend(self.script.agreement.iter().take(2).cloned());
        texts.push(format!(
            "{} → {}",
            language.text("voice-publish"),
            language.text(if yes { "voice-yes" } else { "voice-no" })
        ));
        let nickname = self.about["nickname"].as_str();
        texts.push(nickname.unwrap_or_default().into());
        texts.join("\n\n") + "\n"
    }

    /// What goes with the recordings in every archive: the files' names and their texts.
    fn told(&self, language: Language) -> [(&'static str, String); 2] {
        let mut about = self.about.clone();
        let lines = self.script.lines.iter().enumerate();
        about["lines"] = lines
            .map(|(i, line)| {
                json!({
                    "file": file_name(i, line),
                    "part": line.part + 1,
                    "kind": line.kind.name(),
                    "text": line.text,
                })
            })
            .collect();
        [
            (ABOUT, format!("{about:#}\n")),
            ("agreement.txt", self.agreement(language)),
        ]
    }

    /// The recordings' files, in as many groups as the forum's limit asks for.
    fn groups(&self, told: &[(&str, String)]) -> Result<Vec<Vec<String>>> {
        let cost =
            |file: &str, size: usize| size + 2 * (self.name.len() + 1 + file.len()) + OVERHEAD;
        let least = 22 + told.iter().map(|(f, t)| cost(f, t.len())).sum::<usize>();
        let mut groups = Vec::new();
        let mut group = Vec::new();
        let mut size = least;
        for (i, line) in self.script.lines.iter().enumerate() {
            let file = file_name(i, line);
            let more = cost(
                &file,
                fs::metadata(self.folder().join(&file))?.len() as usize,
            );
            if size + more > LIMIT {
                groups.push(std::mem::take(&mut group));
                size = least;
            }
            size += more;
            group.push(file);
        }
        groups.push(group);
        Ok(groups)
    }

    /// Makes the archive of what was read, as the web page does (`session.js`), then removes the
    /// folder: several files when one would be too large for the forum.
    pub(super) fn archive(&self, language: Language) -> Result<Vec<Archive>> {
        let (name, folder) = (&self.name, self.folder());
        let told = self.told(language);
        let groups = self.groups(&told)?;
        let mut archives = Vec::new();
        for (i, group) in groups.iter().enumerate() {
            let file = if groups.len() > 1 {
                format!("{name}-{}.zip", i + 1)
            } else {
                format!("{name}.zip")
            };
            let out = File::create(self.parent.join(&file))?;
            let mut zip = Zip::new(BufWriter::with_capacity(32 * 1024, out));
            for (inside, text) in &told {
                zip.add(&format!("{name}/{inside}"), text.as_bytes())?;
            }
            for inside in group {
                zip.add(&format!("{name}/{inside}"), &fs::read(folder.join(inside))?)?;
            }
            archives.push(Archive {
                name: file,
                size: zip.finish()?,
            });
        }
        fs::remove_dir_all(folder)?;
        Ok(archives)
    }
}

/// "061-knight-takes-alpha-7.flac".
fn file_name(index: usize, line: &Line) -> String {
    let label = match line.kind {
        Kind::Line => slug(&line.text),
        kind => kind.name().to_string(),
    };
    format!("{:03}-{label}.flac", index + 1)
}
