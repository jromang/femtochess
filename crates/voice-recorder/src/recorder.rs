//! The recorder: its screens in turn, the sound that comes, the files.

mod storage;
mod view;

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use femtochess_audio::listen::{Listener, Problem, level, noise};
use femtochess_i18n::Language;
use femtochess_ui_model::VoiceTouch;
use log::warn;
use serde_json::Value;

use self::storage::{Answers, Archive, Session};
use crate::lines::{Kind, Line};

/// The seconds listened to for the room's noise, and of silence recorded.
const TRY: f32 = 3.0;
const ROOM: f32 = 20.0;
/// What is thrown away once a button was touched: the finger's noise.
const TOUCH_NOISE: Duration = Duration::from_millis(400);
/// The recordings that can be heard again.
const RECENT: usize = 2;
/// The pause between two lines heard again.
const BETWEEN: Duration = Duration::from_millis(150);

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
    /// The files to send.
    Done(Vec<Archive>),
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

impl Review {
    fn playing(&self) -> bool {
        self.now.is_some() || !self.left.is_empty()
    }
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
    answers: Answers,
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
        let session = Session::unfinished(&config);
        let recorded = session.as_ref().map_or(0, Session::recorded);
        let reviewed = session.as_ref().map_or(0, |session| {
            let lines = &session.script.lines;
            let begun = lines.get(recorded).map_or(lines.len(), |line| line.part);
            session.reviewed().unwrap_or(begun)
        });
        Recorder {
            stage: match session {
                Some(_) => Stage::Paused,
                None => Stage::You,
            },
            answers: Answers {
                native: None,
                age: None,
                gender: 2,
                publish: false,
            },
            reviewed,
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
        let rate = self.config.rate;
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
        let recording = self.session.as_ref().map(|s| s.recording(index, rate));
        let sound = recording
            .transpose()
            .unwrap_or_else(|e| {
                warn!("recorder: line {} cannot be heard: {e}", index + 1);
                None
            })
            .unwrap_or_default();
        let length = Duration::from_secs_f32(sound.len() as f32 / rate as f32);
        if let Stage::Review(review) = &mut self.stage {
            review.until = now + length + BETWEEN;
        }
        self.to_play = Some(sound);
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
        let Some(session) = &self.session else {
            return;
        };
        let written = session.keep(index, samples, self.config.rate);
        self.problem = written.is_err();
        if let Err(e) = written {
            warn!("recorder: line {} not kept: {e}", index + 1);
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
            match session.archive(self.config.language) {
                Ok(files) => self.stage = Stage::Done(files),
                Err(e) => {
                    warn!("recorder: no archive: {e}");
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
                0 => self.answers.native = Some(i == 0),
                1 => self.answers.age = Some(i),
                _ => self.answers.gender = i,
            },
            (Stage::You, VoiceTouch::Main)
                if self.answers.native.is_some() && self.answers.age.is_some() =>
            {
                self.stage = Stage::Agree;
            }
            (Stage::Agree, VoiceTouch::Back) => self.stage = Stage::You,
            (Stage::Agree, VoiceTouch::Switch) => self.answers.publish = !self.answers.publish,
            (Stage::Agree, VoiceTouch::Main) => self.begin(now),
            (Stage::Part, VoiceTouch::Main) => self.listen(now, TOUCH_NOISE),
            (Stage::Part | Stage::Room(_), VoiceTouch::Back) => self.stage = Stage::Paused,
            // Redo: the line before, whose file goes.
            (Stage::Line(_), VoiceTouch::Bar(0)) if self.redo.is_some() => {
                self.listen(now, TOUCH_NOISE);
            }
            (Stage::Line(_), VoiceTouch::Bar(0)) => {
                self.take_back();
                self.listen(now, TOUCH_NOISE);
            }
            (Stage::Line(_), VoiceTouch::Bar(1)) => {
                self.redo = None;
                self.stage = Stage::Paused;
            }
            (Stage::Review(review), touch) => {
                let (part, playing) = (review.part, review.playing());
                self.touch_review(part, playing, touch, now);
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
                self.erase();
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

    /// A touch while a part is heard again (`playing`), or once it was.
    fn touch_review(&mut self, part: usize, playing: bool, touch: VoiceTouch, now: Duration) {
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
                self.reviewed = part + 1;
                if let Some(session) = &self.session {
                    session.approve(self.reviewed);
                }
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

    /// The reader agreed: the reading begins.
    fn begin(&mut self, now: Duration) {
        match Session::begin(&self.config, self.answers) {
            Ok(session) => {
                self.session = Some(session);
                self.recorded = 0;
                self.reviewed = 0;
                self.problems.clear();
                self.problem = false;
                self.room(now);
            }
            Err(e) => {
                warn!("recorder: the reading cannot begin: {e}");
                self.problem = true;
            }
        }
    }

    /// The line before is read again: its recording goes.
    fn take_back(&mut self) {
        let Some(before) = self.recorded.checked_sub(1) else {
            return;
        };
        if let Some(session) = &self.session {
            session.remove(before);
        }
        self.recorded = before;
        self.reviewed = self.reviewed.min(self.line().map_or(0, |l| l.part));
        self.recent.pop_front();
    }

    /// Forgets the reading, on the card too.
    fn erase(&mut self) {
        if let Some(session) = self.session.take() {
            session.erase();
        }
        self.recorded = 0;
        self.reviewed = 0;
        self.problems.clear();
        self.recent.clear();
        self.problem = false;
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
}
