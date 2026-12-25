//! The recorder: its screens in turn, the sound that comes, the files.

use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::{BufWriter, Result};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use femtochess_audio::listen::{Listener, Problem, level, noise};
use femtochess_bounded::read_whole;
use femtochess_i18n::{Arg, Language};
use femtochess_ui_model::{Choice, HeardLine, HeardMark, Qr, VoiceTouch, VoiceView};
use serde_json::{Value, json};

use crate::lines::{Kind, LISTS, Line, Script, slug};
use crate::sound::{LONGEST_FILE, RATE, flac, resample, unflac};
use crate::zip::{OVERHEAD, Zip};

/// The topic of the forum where the volunteers come forward.
const FORUM: &str = "https://femtochess.discourse.group/t/22";
/// The forum takes 10 MB a file.
const LIMIT: usize = 10_000_000;
/// The seconds listened to for the room's noise, and of silence recorded.
const TRY: f32 = 3.0;
const ROOM: f32 = 20.0;
/// What is thrown away once a button was touched: the finger's noise.
const TOUCH_NOISE: Duration = Duration::from_millis(400);
/// The recordings that can be heard again.
const RECENT: usize = 2;
/// The pause between two lines heard again.
const BETWEEN: Duration = Duration::from_millis(150);
/// In a reading's folder, the parts heard again and approved.
const REVIEWED: &str = "reviewed";
const AGES: [&str; 4] = ["0-12", "13-17", "18-59", "60+"];

/// How the host runs it.
#[derive(Clone, Debug)]
pub struct Config {
    pub language: Language,
    /// Where the files go: `voice` on the card.
    pub folder: PathBuf,
    /// The rate of the sound it is given.
    pub rate: u32,
    /// Draws the reader's number and the list of moves.
    pub chance: u32,
    /// Told with the recordings: the device, its firmware, its microphone.
    pub device: Value,
}

/// A reading: who reads, what, and where it is kept.
#[derive(Clone, Debug)]
struct Session {
    /// "fr-board-3F7A-B": the folder's name and the archive's.
    name: String,
    about: Value,
    script: Script,
}

#[derive(Debug)]
enum Stage {
    You,
    Agree,
    /// Listens to the room: the levels heard.
    Room(Vec<f32>),
    /// Announces the part of the next line.
    Part,
    Line(Box<Hearing>),
    /// A part heard again.
    Review(Review),
    Paused,
    Done(Vec<(String, u32)>),
    Left,
}

/// A line being read.
#[derive(Debug)]
struct Hearing {
    listener: Listener,
    samples: Vec<f32>,
    /// It lasts: its end may not be heard, a button says it.
    stuck: bool,
}

/// A part heard again.
#[derive(Debug)]
struct Review {
    part: usize,
    /// The lines still to hear, the one that sounds and until when, those heard.
    left: VecDeque<usize>,
    now: Option<usize>,
    until: Duration,
    heard: Vec<usize>,
}

/// A line of a part read again, those after it, and all of them, to be heard then.
#[derive(Debug)]
struct Redo {
    index: usize,
    left: VecDeque<usize>,
    all: Vec<usize>,
}

/// The recorder's state.
#[derive(Debug)]
pub struct Recorder {
    config: Config,
    stage: Stage,
    native: Option<bool>,
    age: Option<usize>,
    gender: usize,
    publish: bool,
    session: Option<Session>,
    /// The lines recorded, from the first.
    recorded: usize,
    /// The parts heard again and approved.
    reviewed: usize,
    redo: Option<Redo>,
    problems: HashMap<usize, Problem>,
    /// The room's noise, in dBFS.
    floor: f32,
    /// The voice's level shown, 0 to 1, and the loudest since it was.
    shown: f32,
    loudest: f32,
    quiet_until: Duration,
    recent: VecDeque<(String, Arc<[i16]>)>,
    to_play: Option<Arc<[i16]>>,
    hush: bool,
    /// Erase was touched once.
    sure: bool,
    problem: bool,
}

impl Recorder {
    /// Opens it: on the reading left unfinished on the card, if any, else on the questions.
    pub fn open(config: Config) -> Recorder {
        let session = unfinished(&config);
        let recorded = session.as_ref().map_or(0, |s| {
            count(&config.folder.join(&s.name), s.script.lines.len())
        });
        Recorder {
            stage: match session {
                Some(_) => Stage::Paused,
                None => Stage::You,
            },
            native: None,
            age: None,
            gender: 2,
            publish: false,
            reviewed: session.as_ref().map_or(0, |s| {
                let kept = fs::read_to_string(config.folder.join(&s.name).join(REVIEWED));
                let lines = &s.script.lines;
                let begun = lines.get(recorded).map_or(lines.len(), |line| line.part);
                kept.ok().and_then(|n| n.parse().ok()).unwrap_or(begun)
            }),
            redo: None,
            problems: HashMap::new(),
            config,
            session,
            recorded,
            floor: -60.0,
            shown: 0.0,
            loudest: -100.0,
            quiet_until: Duration::ZERO,
            recent: VecDeque::new(),
            to_play: None,
            hush: false,
            sure: false,
            problem: false,
        }
    }

    /// The reader is done with it: the application's turn.
    pub fn left(&self) -> bool {
        matches!(self.stage, Stage::Left)
    }

    /// A recording to play, at the rate of the sound given.
    pub fn take_sound(&mut self) -> Option<Arc<[i16]>> {
        self.to_play.take()
    }

    /// Whether what plays must stop: before [`Recorder::take_sound`].
    pub fn take_hush(&mut self) -> bool {
        std::mem::take(&mut self.hush)
    }

    /// Lets time pass: the next line of the part heard again.
    pub fn tick(&mut self, now: Duration) {
        let Stage::Review(review) = &mut self.stage else {
            return;
        };
        if now < review.until {
            return;
        }
        review.heard.extend(review.now.take());
        let Some(index) = review.left.pop_front() else {
            return;
        };
        review.now = Some(index);
        let sound = self.recording(index).unwrap_or_default();
        let length = Duration::from_secs_f32(sound.len() as f32 / self.config.rate as f32);
        if let Stage::Review(review) = &mut self.stage {
            review.until = now + length + BETWEEN;
        }
        self.to_play = Some(sound);
    }

    /// A line's recording, from the card, at the rate of the sound given.
    fn recording(&self, index: usize) -> Option<Arc<[i16]>> {
        let line = self.session.as_ref()?.script.lines.get(index)?;
        let bytes = fs::File::open(self.folder()?.join(file_name(index, line)))
            .map_err(femtochess_bounded::Error::from)
            .and_then(|file| read_whole(file, "a recording", LONGEST_FILE))
            .ok()?;
        let samples: Vec<f32> = unflac(&bytes)?
            .iter()
            .map(|&x| f32::from(x) / 32_768.0)
            .collect();
        let sound = resample(&samples, RATE, self.config.rate);
        Some(sound.iter().map(|x| (x * 32_767.0) as i16).collect())
    }

    /// Hears a part again, or some of its lines.
    fn review(&mut self, part: usize, only: Option<Vec<usize>>) {
        let left = only.unwrap_or_else(|| self.part(part));
        self.stage = Stage::Review(Review {
            part,
            left: left.into(),
            now: None,
            until: Duration::ZERO,
            heard: Vec::new(),
        });
    }

    /// The lines of a part, of those recorded.
    fn part(&self, part: usize) -> Vec<usize> {
        let lines = self.session.iter().flat_map(|s| &s.script.lines);
        let of_it = lines.enumerate().take(self.recorded);
        of_it
            .filter(|(_, l)| l.part == part)
            .map(|(i, _)| i)
            .collect()
    }

    /// Reads lines again, one after the other.
    fn again(&mut self, lines: Vec<usize>, now: Duration) {
        let mut left = VecDeque::from(lines.clone());
        self.hush = true;
        if let Some(index) = left.pop_front() {
            self.redo = Some(Redo {
                index,
                left,
                all: lines,
            });
            self.listen(now, TOUCH_NOISE);
        }
    }

    /// The parts approved, kept for a next time.
    fn approve(&mut self, parts: usize) {
        self.reviewed = parts;
        if let Some(folder) = self.folder() {
            let _ = fs::write(folder.join(REVIEWED), parts.to_string());
        }
    }

    /// The line being read, or read next.
    fn at(&self) -> usize {
        self.redo.as_ref().map_or(self.recorded, |redo| redo.index)
    }

    /// The lines recorded so far.
    pub fn recorded(&self) -> usize {
        self.recorded
    }

    fn line(&self) -> Option<&Line> {
        self.session.as_ref()?.script.lines.get(self.at())
    }

    /// A block of the microphone's sound, −1 to 1.
    pub fn sound(&mut self, block: &[f32], now: Duration) {
        if now < self.quiet_until {
            return;
        }
        let rate = self.config.rate;
        let heard = level(block);
        let at = self.at();
        match &mut self.stage {
            Stage::Room(levels) => {
                levels.push(heard);
                if levels.len() as f32 * block.len() as f32 >= TRY * rate as f32 {
                    self.floor = noise(levels);
                    self.next(now);
                }
            }
            Stage::Line(hearing) => {
                let kind = match self.session.as_ref() {
                    Some(session) => session.script.lines[at].kind,
                    None => return,
                };
                hearing.samples.extend_from_slice(block);
                let over = hearing.listener.push(block.len(), heard);
                let seconds = hearing.samples.len() as f32 / rate as f32;
                let voice = hearing.listener.heard();
                hearing.stuck |= kind == Kind::Line && seconds > 8.0;
                // The level shown four times a second.
                self.loudest = self.loudest.max(heard);
                if hearing.samples.len() % (rate as usize / 4) < block.len() {
                    self.shown = ((self.loudest - self.floor) / 40.0).clamp(0.0, 1.0);
                    self.loudest = -100.0;
                }
                match kind {
                    Kind::Silence if seconds >= ROOM => self.keep(now),
                    Kind::Silence => {}
                    _ if over => self.keep(now),
                    // Nobody reads any more.
                    Kind::Line if seconds > 20.0 && !voice => self.stage = Stage::Paused,
                    Kind::Line if seconds > 20.0 => self.keep(now),
                    Kind::Talk if seconds > 60.0 && !voice => self.stage = Stage::Paused,
                    Kind::Talk if seconds > 60.0 => self.keep(now),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// Keeps the line heard on the card, and goes on to the next.
    fn keep(&mut self, now: Duration) {
        let Stage::Line(hearing) = std::mem::replace(&mut self.stage, Stage::Paused) else {
            return;
        };
        let Some(line) = self.line().cloned() else {
            return;
        };
        let phrase = match line.kind {
            Kind::Silence => 0..hearing.samples.len(),
            _ => {
                self.floor = hearing.listener.room();
                hearing.listener.phrase()
            }
        };
        let samples = &hearing.samples[phrase];
        let index = self.at();
        let file = self.folder().map(|f| f.join(file_name(index, &line)));
        let written =
            file.map(|path| fs::write(path, flac(&resample(samples, self.config.rate, RATE))));
        self.problem = !matches!(written, Some(Ok(())));
        if self.problem {
            return;
        }
        if line.kind == Kind::Line {
            self.recent.truncate(RECENT - 1);
            let sound = samples.iter().map(|x| (x * 32_767.0) as i16).collect();
            self.recent.push_front((line.text.clone(), sound));
        }
        let peak = samples.iter().fold(0f32, |most, x| most.max(x.abs()));
        let letters = [&line.said, &line.text]
            .into_iter()
            .find(|text| !text.is_empty())
            .map_or(0, |text| text.chars().count());
        self.problems.remove(&index);
        if line.kind == Kind::Line
            && let Some(problem) = hearing.listener.problem(peak, letters)
        {
            self.problems.insert(index, problem);
        }
        match self.redo.take() {
            Some(mut redo) => match redo.left.pop_front() {
                Some(index) => {
                    redo.index = index;
                    self.redo = Some(redo);
                    self.listen(now, Duration::ZERO);
                }
                None => self.review(line.part, Some(redo.all)),
            },
            None => {
                self.recorded += 1;
                self.next(now);
            }
        }
    }

    /// A part just read is heard again; else the next line, its part announced first; or the end.
    fn next(&mut self, now: Duration) {
        let Some(session) = &self.session else {
            return;
        };
        let lines = &session.script.lines;
        if let Some(before) = self.recorded.checked_sub(1) {
            let (part, kind) = (lines[before].part, lines[before].kind);
            let ended = lines.get(self.recorded).is_none_or(|l| l.part != part);
            // The silence has nothing to hear.
            if ended && part >= self.reviewed && kind != Kind::Silence {
                self.review(part, None);
                return;
            }
        }
        let Some(line) = lines.get(self.recorded) else {
            match self.archive() {
                Ok(files) => self.stage = Stage::Done(files),
                Err(_) => {
                    self.problem = true;
                    self.stage = Stage::Paused;
                }
            }
            return;
        };
        let begins = self.recorded == 0 || lines[self.recorded - 1].part != line.part;
        // On the way from a line of the same part only: after a pause, it is announced again.
        if begins && !matches!(self.stage, Stage::Part) {
            self.stage = Stage::Part;
        } else {
            self.listen(now, Duration::ZERO);
        }
    }

    fn listen(&mut self, now: Duration, after: Duration) {
        let Some(line) = self.line() else {
            return;
        };
        let silence = match line.kind {
            Kind::Line => 1.0,
            _ => 4.0,
        };
        let seconds = match line.kind {
            Kind::Line => 6,
            Kind::Talk => 61,
            Kind::Silence => 21,
        };
        self.stage = Stage::Line(Box::new(Hearing {
            listener: Listener::new(self.config.rate, self.floor, silence),
            // Its room at once: growing, it would take twice its size for a moment.
            samples: Vec::with_capacity(self.config.rate as usize * seconds),
            stuck: false,
        }));
        self.shown = 0.0;
        self.quiet_until = now + after;
    }

    /// A touch on the screen.
    pub fn touch(&mut self, touch: VoiceTouch, now: Duration) {
        let sure = std::mem::take(&mut self.sure);
        match (&self.stage, touch) {
            (Stage::You, VoiceTouch::Back) => self.stage = Stage::Left,
            (Stage::You, VoiceTouch::Choose(row, i)) => match row {
                0 => self.native = Some(i == 0),
                1 => self.age = Some(i),
                _ => self.gender = i,
            },
            (Stage::You, VoiceTouch::Main) if self.native.is_some() && self.age.is_some() => {
                self.stage = Stage::Agree;
            }
            (Stage::Agree, VoiceTouch::Back) => self.stage = Stage::You,
            (Stage::Agree, VoiceTouch::Switch) => self.publish = !self.publish,
            (Stage::Agree, VoiceTouch::Main) => match self.begin() {
                Ok(()) => self.room(now),
                Err(_) => self.problem = true,
            },
            (Stage::Part, VoiceTouch::Main) => self.listen(now, TOUCH_NOISE),
            (Stage::Part | Stage::Room(_), VoiceTouch::Back) => self.stage = Stage::Paused,
            // Redo: the line before, whose file goes.
            (Stage::Line(_), VoiceTouch::Bar(0)) if self.redo.is_some() => {
                self.listen(now, TOUCH_NOISE);
            }
            (Stage::Line(_), VoiceTouch::Bar(0)) => {
                if let Some(before) = self.recorded.checked_sub(1) {
                    let line = self.session.as_ref().map(|s| &s.script.lines[before]);
                    if let (Some(line), Some(folder)) = (line, self.folder()) {
                        let _ = fs::remove_file(folder.join(file_name(before, line)));
                    }
                    self.recorded = before;
                    self.reviewed = self.reviewed.min(self.line().map_or(0, |l| l.part));
                    self.recent.pop_front();
                }
                self.listen(now, TOUCH_NOISE);
            }
            (Stage::Line(_), VoiceTouch::Bar(1)) => {
                self.redo = None;
                self.stage = Stage::Paused;
            }
            (Stage::Review(review), touch) => {
                let part = review.part;
                let playing = review.now.is_some() || !review.left.is_empty();
                match touch {
                    VoiceTouch::Listen(row) => {
                        if let Some(&index) = self.part(part).get(row) {
                            self.again(vec![index], now);
                        }
                    }
                    VoiceTouch::Bar(0) if playing => {
                        self.hush = true;
                        self.review(part, Some(Vec::new()));
                    }
                    VoiceTouch::Bar(0) => self.review(part, None),
                    VoiceTouch::Bar(1) => {
                        self.hush = true;
                        self.approve(part + 1);
                        self.next(now);
                    }
                    VoiceTouch::Bar(_) => self.again(self.bad(part), now),
                    VoiceTouch::Back => {
                        self.hush = true;
                        self.stage = Stage::Paused;
                    }
                    _ => {}
                }
            }
            (Stage::Line(hearing), VoiceTouch::Bar(_)) if hearing.listener.heard() => {
                self.keep(now);
            }
            (Stage::Paused, VoiceTouch::Listen(i)) => {
                self.to_play = self.recent.get(i).map(|(_, sound)| Arc::clone(sound));
            }
            (Stage::Paused, VoiceTouch::Bar(0)) | (Stage::Done(_), VoiceTouch::Main) => {
                self.stage = Stage::Left;
            }
            (Stage::Done(_), VoiceTouch::Back) => self.stage = Stage::Left,
            (Stage::Paused, VoiceTouch::Bar(1)) if sure => {
                if let Some(folder) = self.folder() {
                    let _ = fs::remove_dir_all(folder);
                }
                self.session = None;
                self.recorded = 0;
                self.reviewed = 0;
                self.problems.clear();
                self.recent.clear();
                self.problem = false;
                self.stage = Stage::You;
            }
            (Stage::Paused, VoiceTouch::Bar(1)) => self.sure = true,
            (Stage::Paused, VoiceTouch::Bar(_)) => {
                self.problem = false;
                self.room(now);
            }
            _ => {}
        }
    }

    /// The lines of a part that something seems wrong with.
    fn bad(&self, part: usize) -> Vec<usize> {
        let mut lines = self.part(part);
        lines.retain(|i| self.problems.contains_key(i));
        lines
    }

    /// The room is listened to, then the lines go on.
    fn room(&mut self, now: Duration) {
        self.stage = Stage::Room(Vec::new());
        self.quiet_until = now + TOUCH_NOISE;
    }

    fn folder(&self) -> Option<PathBuf> {
        let session = self.session.as_ref()?;
        Some(self.config.folder.join(&session.name))
    }

    /// The reader agreed: the reading's folder, with what they answered.
    fn begin(&mut self) -> Result<()> {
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
    fn agreement(&self, session: &Session) -> String {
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
    fn archive(&self) -> Result<Vec<(String, u32)>> {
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

    /// What the screen shows.
    #[expect(clippy::too_many_lines, reason = "to be split by #303")]
    pub fn view(&self) -> VoiceView {
        let t = |id: &str| self.config.language.text(id);
        let problem = if self.problem {
            t("voice-problem")
        } else {
            String::new()
        };
        let blank = VoiceView::default();
        match &self.stage {
            Stage::You => {
                let row = |label: &str, options: &[&str], chosen: Option<usize>| {
                    let options = options.iter().enumerate().map(|(i, id)| Choice {
                        label: t(id),
                        selected: chosen == Some(i),
                        enabled: true,
                    });
                    (t(label), options.collect())
                };
                let native = self.native.map(|yes| usize::from(!yes));
                let ages = ["voice-age-1", "voice-age-2", "voice-age-3", "voice-age-4"];
                let genders = ["voice-woman", "voice-man", "voice-skip"];
                VoiceView {
                    title: t("voice-you"),
                    choices: vec![
                        row("voice-native", &["voice-yes", "voice-no"], native),
                        row("voice-age", &ages, self.age),
                        row("voice-gender", &genders, Some(self.gender)),
                    ],
                    main: t("voice-next"),
                    ..blank
                }
            }
            Stage::Agree => VoiceView {
                title: t("voice-agreement"),
                text: match self.age {
                    Some(0 | 1) => t("voice-parent"),
                    _ => t("voice-agree"),
                },
                note: problem,
                problem: true,
                switch: Some((t("voice-publish"), self.publish)),
                main: t("voice-accept"),
                ..blank
            },
            Stage::Room(_) => VoiceView {
                title: t("voice-title"),
                headline: t("voice-table"),
                text: t("voice-distance"),
                ..blank
            },
            Stage::Part => VoiceView {
                title: t("voice-title"),
                headline: self.line().map(|l| l.title.clone()).unwrap_or_default(),
                text: self
                    .line()
                    .map(|l| t(&format!("voice-hint-{}", l.part + 1)))
                    .unwrap_or_default(),
                main: t("voice-go-on"),
                ..blank
            },
            Stage::Line(hearing) => {
                let Some(line) = self.line() else {
                    return blank;
                };
                let progress = self.progress();
                let mut bar = vec![t("voice-redo"), t("voice-pause")];
                if hearing.stuck {
                    bar.push(t("voice-next"));
                }
                match line.kind {
                    Kind::Line => VoiceView {
                        progress,
                        line: line.text.clone(),
                        said: line.said.clone(),
                        level: Some((self.shown * 10.0).round() / 10.0),
                        bar,
                        ..blank
                    },
                    Kind::Talk => VoiceView {
                        progress,
                        talk: line.text.clone(),
                        ..blank
                    },
                    Kind::Silence => {
                        let seconds = hearing.samples.len() as f32 / self.config.rate as f32;
                        VoiceView {
                            progress,
                            line: t("voice-quiet"),
                            said: format!("{:.0} s", (ROOM - seconds).max(0.0).ceil()),
                            bar,
                            ..blank
                        }
                    }
                }
            }
            Stage::Review(review) => {
                let lines = self.session.as_ref().map(|s| s.script.lines.as_slice());
                let lines = lines.unwrap_or_default();
                let indexes = self.part(review.part);
                let bad = self.bad(review.part);
                let playing = review.now.is_some() || !review.left.is_empty();
                let mut bar = vec![
                    t(if playing { "voice-stop" } else { "voice-again" }),
                    t("voice-all-good"),
                ];
                if !playing && !bad.is_empty() {
                    let n = Arg::Number(bad.len() as i64);
                    bar.push(self.config.language.format("voice-redo-red", &[("n", n)]));
                }
                let sight = if playing {
                    review.now
                } else {
                    bad.first().copied()
                };
                VoiceView {
                    title: t(if playing {
                        "voice-reviewing"
                    } else {
                        "voice-asked"
                    }),
                    heard_at: indexes
                        .iter()
                        .position(|&i| Some(i) == sight)
                        .unwrap_or(if playing { 0 } else { indexes.len() }),
                    heard: indexes
                        .iter()
                        .map(|i| {
                            let problem = self.problems.get(i);
                            HeardLine {
                                text: lines[*i].text.clone(),
                                mark: match problem {
                                    _ if review.now == Some(*i) => HeardMark::Now,
                                    Some(_) => HeardMark::Bad,
                                    None if review.heard.contains(i) => HeardMark::Heard,
                                    None => HeardMark::None,
                                },
                                why: match problem {
                                    Some(Problem::TooLoud) => t("voice-too-loud"),
                                    Some(Problem::Faint) => t("voice-faint"),
                                    Some(Problem::Short) => t("voice-short"),
                                    None => String::new(),
                                },
                            }
                        })
                        .collect(),
                    bar,
                    ..blank
                }
            }
            Stage::Paused => VoiceView {
                progress: self.progress(),
                headline: t("voice-paused"),
                note: if self.problem {
                    problem
                } else {
                    t("voice-paused-text")
                },
                problem: self.problem,
                recordings: self.recent.iter().map(|(text, _)| text.clone()).collect(),
                listen: t("voice-listen"),
                bar: vec![
                    t("voice-play"),
                    t(if self.sure {
                        "voice-erase-sure"
                    } else {
                        "voice-erase"
                    }),
                    t("voice-carry-on"),
                ],
                ..blank
            },
            Stage::Done(files) => VoiceView {
                title: t("voice-thanks"),
                said: t("voice-send"),
                file: files.first().map(|(name, _)| {
                    let size = files.iter().map(|(_, size)| f64::from(*size)).sum::<f64>() / 1e6;
                    let name = match files.len() {
                        1 => format!("voice/{name}"),
                        n => format!("voice/{name} (1-{n})"),
                    };
                    let size = Arg::Decimal(size, 1);
                    (
                        name,
                        self.config
                            .language
                            .format("voice-on-card", &[("size", size)]),
                    )
                }),
                qr: Qr::new(FORUM),
                main: t("voice-play"),
                ..blank
            },
            Stage::Left => blank,
        }
    }

    fn progress(&self) -> Option<(String, String, f32)> {
        let lines = &self.session.as_ref()?.script.lines;
        let at = self.at().min(lines.len() - 1);
        Some((
            lines[at].title.clone(),
            format!("{}/{}", at + 1, lines.len()),
            self.recorded as f32 / lines.len() as f32,
        ))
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

/// The reading that has a folder on the card, in the device's language.
fn unfinished(config: &Config) -> Option<Session> {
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
fn count(folder: &std::path::Path, lines: usize) -> usize {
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

#[cfg(test)]
mod tests {
    use super::*;

    const RATE_IN: u32 = 24_000;

    /// A reader in a room: the recorder is given a voice when it shows a line.
    struct Reader {
        recorder: Recorder,
        now: Duration,
    }

    impl Reader {
        fn new(name: &str) -> Reader {
            let folder = std::env::temp_dir()
                .join(format!("femtochess-voice-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            Reader {
                recorder: Recorder::open(config(folder)),
                now: Duration::ZERO,
            }
        }

        fn hear(&mut self, seconds: f32, loud: f32) {
            let block = 256;
            for b in 0..(seconds * RATE_IN as f32) as usize / block {
                let samples: Vec<f32> = (0..block)
                    .map(|i| {
                        let t = (b * block + i) as f32 / RATE_IN as f32;
                        loud * (t * 1500.0).sin() + 0.001 * (t * 9000.0).sin()
                    })
                    .collect();
                self.now += Duration::from_secs_f32(block as f32 / RATE_IN as f32);
                self.recorder.sound(&samples, self.now);
            }
        }

        fn touch(&mut self, touch: VoiceTouch) {
            self.recorder.touch(touch, self.now);
        }

        /// Answers the questions, and lets the room be listened to.
        fn start(&mut self, age: usize) {
            self.touch(VoiceTouch::Main);
            assert!(!self.recorder.view().choices.is_empty(), "answers needed");
            self.touch(VoiceTouch::Choose(0, 0));
            self.touch(VoiceTouch::Choose(1, age));
            self.touch(VoiceTouch::Main);
            self.touch(VoiceTouch::Main);
            self.hear(3.6, 0.0);
        }

        /// Hears a part again, to its end: the lines played.
        fn review(&mut self) -> usize {
            let mut played = 0;
            for _ in 0..100_000 {
                self.now += Duration::from_millis(10);
                self.recorder.tick(self.now);
                played += usize::from(self.recorder.take_sound().is_some());
                if self.recorder.view().title == "Tout est bon ?" {
                    break;
                }
            }
            played
        }

        fn read(&mut self, lines: usize) {
            for _ in 0..lines {
                if !self.recorder.view().heard.is_empty() {
                    self.review();
                    self.touch(VoiceTouch::Bar(1));
                }
                if !self.recorder.view().main.is_empty() {
                    self.touch(VoiceTouch::Main);
                    self.hear(0.5, 0.0);
                }
                let kind = self.recorder.line().expect("a line").kind;
                match kind {
                    Kind::Silence => self.hear(20.2, 0.0),
                    _ => {
                        self.hear(0.3, 0.0);
                        self.hear(0.5, 0.3);
                        self.hear(if kind == Kind::Talk { 4.1 } else { 1.05 }, 0.0);
                    }
                }
            }
        }
    }

    fn config(folder: PathBuf) -> Config {
        Config {
            language: Language::from_code("fr").expect("French"),
            folder,
            rate: RATE_IN,
            chance: 0x3f7a_0001,
            device: json!("test"),
        }
    }

    #[test]
    fn a_whole_reading_in_two_times() {
        let mut reader = Reader::new("whole");
        reader.start(2);
        reader.read(40);
        assert_eq!(reader.recorder.recorded(), 40);
        // The last one again.
        reader.touch(VoiceTouch::Bar(0));
        assert_eq!(reader.recorder.recorded(), 39);
        reader.hear(0.5, 0.0);
        reader.read(1);
        reader.touch(VoiceTouch::Bar(1));
        let view = reader.recorder.view();
        assert_eq!(view.progress.expect("the place").1, "41/89");
        assert_eq!(view.recordings.len(), RECENT);
        reader.touch(VoiceTouch::Listen(0));
        let sound = reader.recorder.take_sound().expect("a sound");
        let seconds = sound.len() as f32 / RATE_IN as f32;
        assert!((1.2..1.6).contains(&seconds), "{seconds}");
        // Switched off; the next time, it carries on.
        let folder = reader.recorder.config.folder.clone();
        reader.recorder = Recorder::open(config(folder.clone()));
        assert_eq!(reader.recorder.recorded(), 40);
        reader.touch(VoiceTouch::Bar(2));
        reader.hear(3.6, 0.0);
        reader.read(49);
        assert!(
            reader.recorder.view().heard.is_empty(),
            "the silence is not heard again"
        );
        let view = reader.recorder.view();
        assert_eq!(view.file.expect("the file").0, "voice/fr-board-3F7A-B.zip");
        assert!(view.qr.is_some());
        let left: Vec<_> = fs::read_dir(&folder)
            .expect("the folder")
            .flatten()
            .collect();
        assert_eq!(left.len(), 1, "the archive alone");
        let archive = fs::read(left[0].path()).expect("read");
        let text = String::from_utf8_lossy(&archive);
        for part in [
            "001-roi.flac",
            "088-talk.flac",
            "089-silence.flac",
            "\"nickname\": \"board-3F7A\"",
            "→ Non",
        ] {
            assert!(text.contains(part), "{part}");
        }
        reader.touch(VoiceTouch::Main);
        assert!(reader.recorder.left());
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn a_part_heard_again() {
        let mut reader = Reader::new("again");
        reader.start(2);
        reader.read(33);
        let view = reader.recorder.view();
        assert_eq!((view.heard.len(), view.bar.len()), (33, 2));
        assert_eq!(view.title, "Touchez une ratée");
        reader.recorder.tick(reader.now);
        let sound = reader.recorder.take_sound().expect("the first line");
        let seconds = sound.len() as f32 / RATE_IN as f32;
        assert!((1.2..1.6).contains(&seconds), "{seconds}");
        assert!(sound.iter().any(|&x| x > 8000), "as loud as it was read");
        assert_eq!(reader.recorder.view().heard[0].mark, HeardMark::Now);
        // One read again, too short this time: heard alone, then pointed out.
        reader.touch(VoiceTouch::Listen(4));
        assert!(reader.recorder.take_hush());
        let view = reader.recorder.view();
        assert_eq!(view.line, "cavalier");
        assert_eq!(view.progress.expect("the place").1, "5/89");
        reader.hear(0.5, 0.0);
        reader.hear(0.12, 0.3);
        reader.hear(1.1, 0.0);
        assert_eq!(reader.review(), 1);
        let view = reader.recorder.view();
        assert_eq!(view.heard[4].mark, HeardMark::Bad);
        assert_eq!(view.heard[4].why, "très court");
        assert_eq!((view.heard_at, view.bar.len()), (4, 3));
        assert_eq!(reader.recorder.recorded(), 33);
        // Those in red once more, well read.
        reader.touch(VoiceTouch::Bar(2));
        reader.hear(0.5, 0.0);
        reader.hear(0.6, 0.3);
        reader.hear(1.1, 0.0);
        reader.review();
        assert_eq!(reader.recorder.view().heard[4].mark, HeardMark::Heard);
        // The arrow pauses.
        reader.touch(VoiceTouch::Back);
        assert!(matches!(reader.recorder.stage, Stage::Paused));
        // Switched off before it is approved: heard again the next time, then no more.
        let folder = reader.recorder.config.folder.clone();
        for heard in [33, 0] {
            reader.recorder = Recorder::open(config(folder.clone()));
            reader.touch(VoiceTouch::Bar(2));
            reader.hear(3.6, 0.0);
            assert_eq!(reader.recorder.view().heard.len(), heard);
            if heard > 0 {
                reader.touch(VoiceTouch::Bar(1));
            }
        }
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn left_alone_erased_and_a_parent() {
        let mut reader = Reader::new("alone");
        reader.start(1);
        reader.read(2);
        // Nobody reads: it pauses, and keeps what was read.
        reader.hear(21.0, 0.0);
        assert!(matches!(reader.recorder.stage, Stage::Paused));
        assert_eq!(reader.recorder.recorded(), 2);
        let session = reader.recorder.session.clone().expect("a session");
        assert_eq!(session.about["parentAgreed"], true);
        assert!(reader.recorder.agreement(&session).starts_with("Parent"));
        // Erased: asked for twice.
        let folder = reader.recorder.folder().expect("its folder");
        reader.touch(VoiceTouch::Bar(1));
        assert!(folder.exists());
        reader.touch(VoiceTouch::Bar(1));
        assert!(!folder.exists());
        assert!(matches!(reader.recorder.stage, Stage::You));
        let _ = fs::remove_dir_all(&reader.recorder.config.folder);
    }

    #[test]
    fn a_card_that_cannot_be_written() {
        let mut reader = Reader::new("full");
        reader.start(2);
        reader.read(1);
        let folder = reader.recorder.folder().expect("its folder");
        fs::remove_dir_all(&folder).expect("removed");
        reader.read(1);
        let view = reader.recorder.view();
        assert!(view.problem && !view.note.is_empty());
        assert_eq!(reader.recorder.recorded(), 1);
        let _ = fs::remove_dir_all(&reader.recorder.config.folder);
    }
}
