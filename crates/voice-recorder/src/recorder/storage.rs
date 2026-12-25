//! What a reading leaves on the card: its folder, a file for each line, then the archive.

use std::fs::{self, File};
use std::io::{BufWriter, Result};
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};

use super::{Config, Recorder};
use crate::lines::{Kind, LISTS, Line, Script, slug};
use crate::sound::{RATE, resample, unflac};
use crate::zip::{OVERHEAD, Zip};

/// The forum takes 10 MB a file.
const LIMIT: usize = 10_000_000;
/// In a reading's folder, the parts heard again and approved.
pub(super) const REVIEWED: &str = "reviewed";
const AGES: [&str; 4] = ["0-12", "13-17", "18-59", "60+"];

/// A reading: who reads, what, and where it is kept.
#[derive(Clone, Debug)]
pub(super) struct Session {
    /// "fr-board-3F7A-B": the folder's name and the archive's.
    pub(super) name: String,
    pub(super) about: Value,
    pub(super) script: Script,
}

impl Recorder {
    /// A line's recording, from the card, at the rate of the sound given.
    pub(super) fn recording(&self, index: usize) -> Option<Arc<[i16]>> {
        let line = self.session.as_ref()?.script.lines.get(index)?;
        let bytes = fs::read(self.folder()?.join(file_name(index, line))).ok()?;
        let samples: Vec<f32> = unflac(&bytes)?
            .iter()
            .map(|&x| f32::from(x) / 32_768.0)
            .collect();
        let sound = resample(&samples, RATE, self.config.rate);
        Some(sound.iter().map(|x| (x * 32_767.0) as i16).collect())
    }

    /// The parts approved, kept for a next time.
    pub(super) fn approve(&mut self, parts: usize) {
        self.reviewed = parts;
        if let Some(folder) = self.folder() {
            let _ = fs::write(folder.join(REVIEWED), parts.to_string());
        }
    }

    pub(super) fn folder(&self) -> Option<PathBuf> {
        let session = self.session.as_ref()?;
        Some(self.config.folder.join(&session.name))
    }

    /// The reader agreed: the reading's folder, with what they answered.
    pub(super) fn begin(&mut self) -> Result<()> {
        let language = self.config.language;
        let list = LISTS[self.config.chance as usize % LISTS.len()];
        let number = format!("{:04X}", self.config.chance >> 16);
        let name = format!("{}-board-{number}-{list}", language.code());
        let minor = self.age.is_some_and(|age| age < 2);
        let gender = ["woman", "man"].get(self.gender);
        let about = json!({
            "version": 1,
            "language": language.code(),
            "list": list,
            "nickname": format!("board-{number}"),
            "native": self.native,
            "age": self.age.and_then(|i| AGES.get(i)),
            "gender": gender,
            "parentAgreed": minor,
            "publish": self.publish,
            "device": self.config.device,
        });
        let folder = self.config.folder.join(&name);
        fs::create_dir_all(&folder)?;
        fs::write(folder.join("session.json"), format!("{about:#}\n"))?;
        self.session = Some(Session {
            script: Script::new(language, list),
            name,
            about,
        });
        self.recorded = 0;
        self.approve(0);
        self.problems.clear();
        self.problem = false;
        Ok(())
    }

    /// The agreement as the reader gave it.
    pub(super) fn agreement(&self, session: &Session) -> String {
        let language = self.config.language;
        let yes = session.about["publish"] == true;
        let mut texts = Vec::new();
        if session.about["parentAgreed"] == true {
            texts.push(language.text("voice-parent"));
        }
        texts.extend(session.script.agreement.iter().take(2).cloned());
        texts.push(format!(
            "{} → {}",
            language.text("voice-publish"),
            language.text(if yes { "voice-yes" } else { "voice-no" })
        ));
        texts.push(
            session.about["nickname"]
                .as_str()
                .unwrap_or_default()
                .into(),
        );
        texts.join("\n\n") + "\n"
    }

    /// Makes the archive of what was read, as the web page does (`session.js`), then removes the
    /// folder: the files' names and sizes, several when one would be too large for the forum.
    pub(super) fn archive(&self) -> Result<Vec<(String, u32)>> {
        let (Some(session), Some(folder)) = (&self.session, self.folder()) else {
            return Ok(Vec::new());
        };
        let name = &session.name;
        let lines = &session.script.lines;
        let mut about = session.about.clone();
        about["lines"] = lines
            .iter()
            .enumerate()
            .map(|(i, line)| {
                json!({
                    "file": file_name(i, line),
                    "part": line.part + 1,
                    "kind": line.kind.name(),
                    "text": line.text,
                })
            })
            .collect();
        let told = [
            ("session.json", format!("{about:#}\n")),
            ("agreement.txt", self.agreement(session)),
        ];
        let cost = |file: &str, size: usize| size + 2 * (name.len() + 1 + file.len()) + OVERHEAD;
        let least = 22 + told.iter().map(|(f, t)| cost(f, t.len())).sum::<usize>();
        let mut groups: Vec<Vec<String>> = vec![Vec::new()];
        let mut size = least;
        for (i, line) in lines.iter().enumerate() {
            let file = file_name(i, line);
            let more = cost(&file, fs::metadata(folder.join(&file))?.len() as usize);
            if size + more > LIMIT {
                groups.push(Vec::new());
                size = least;
            }
            size += more;
            if let Some(group) = groups.last_mut() {
                group.push(file);
            }
        }
        let several = groups.len() > 1;
        let mut files = Vec::new();
        for (i, group) in groups.iter().enumerate() {
            let file = if several {
                format!("{name}-{}.zip", i + 1)
            } else {
                format!("{name}.zip")
            };
            let out = File::create(self.config.folder.join(&file))?;
            let mut zip = Zip::new(BufWriter::with_capacity(32 * 1024, out));
            for (inside, text) in &told {
                zip.add(&format!("{name}/{inside}"), text.as_bytes())?;
            }
            for inside in group {
                zip.add(&format!("{name}/{inside}"), &fs::read(folder.join(inside))?)?;
            }
            files.push((file, zip.finish()?));
        }
        fs::remove_dir_all(folder)?;
        Ok(files)
    }
}

/// "061-knight-takes-alpha-7.flac".
pub(super) fn file_name(index: usize, line: &Line) -> String {
    let label = match line.kind {
        Kind::Line => slug(&line.text),
        kind => kind.name().to_string(),
    };
    format!("{:03}-{label}.flac", index + 1)
}

/// The reading that has a folder on the card, in the device's language.
pub(super) fn unfinished(config: &Config) -> Option<Session> {
    fs::read_dir(&config.folder)
        .ok()?
        .flatten()
        .find_map(|entry| {
            let name = entry.file_name().to_str()?.to_string();
            let text = fs::read_to_string(entry.path().join("session.json")).ok()?;
            let about: Value = serde_json::from_str(&text).ok()?;
            let list = about["list"].as_str()?;
            (about["language"] == config.language.code() && LISTS.contains(&list)).then(|| {
                Session {
                    script: Script::new(config.language, list),
                    name,
                    about: about.clone(),
                }
            })
        })
}

/// How many of its lines are recorded, from the first.
pub(super) fn count(folder: &std::path::Path, lines: usize) -> usize {
    let names: Vec<String> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    (0..lines)
        .take_while(|i| {
            names
                .iter()
                .any(|n| n.starts_with(&format!("{:03}-", i + 1)))
        })
        .count()
}
