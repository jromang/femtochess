//! A reader in a room, with the recorder: what its screens show, what it plays, what it leaves on
//! the card. A change of a screen meant to be seen: look at the difference, then
//! `INSTA_UPDATE=always cargo test -p femtochess-voice-recorder --test reading`, and look at the files in
//! `tests/snapshots/`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use femtochess_i18n::Language;
use femtochess_ui_model::{HeardMark, VoiceTouch, VoiceView};
use femtochess_voice_recorder::{Config, Recorder};
use serde_json::json;

const RATE: u32 = 24_000;

fn french() -> Language {
    Language::from_code("fr").expect("French")
}

fn config(folder: &Path) -> Config {
    Config {
        language: french(),
        folder: folder.to_path_buf(),
        rate: RATE,
        chance: 0x3f7a_0001,
        device: json!("test"),
    }
}

/// The recorder is given a voice when it shows a line.
struct Reader {
    recorder: Recorder,
    /// The card's folder of recordings.
    folder: PathBuf,
    now: Duration,
}

impl Reader {
    fn new(name: &str) -> Reader {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("reading-{name}-{}", std::process::id()));
        if folder.exists() {
            fs::remove_dir_all(&folder).expect("an old run's folder removed");
        }
        Reader {
            recorder: Recorder::open(config(&folder)),
            folder,
            now: Duration::ZERO,
        }
    }

    fn view(&self) -> VoiceView {
        self.recorder.view()
    }

    fn hear(&mut self, seconds: f32, loud: f32) {
        let block = 256;
        for b in 0..(seconds * RATE as f32) as usize / block {
            let samples: Vec<f32> = (0..block)
                .map(|i| {
                    let t = (b * block + i) as f32 / RATE as f32;
                    loud * (t * 1500.0).sin() + 0.001 * (t * 9000.0).sin()
                })
                .collect();
            self.now += Duration::from_secs_f32(block as f32 / RATE as f32);
            self.recorder.sound(&samples, self.now);
        }
    }

    fn touch(&mut self, touch: VoiceTouch) {
        self.recorder.touch(touch, self.now);
    }

    /// Answers the questions, and lets the room be listened to.
    fn start(&mut self, age: usize) {
        self.touch(VoiceTouch::Main);
        assert!(!self.view().choices.is_empty(), "answers needed");
        self.touch(VoiceTouch::Choose(0, 0));
        self.touch(VoiceTouch::Choose(1, age));
        self.touch(VoiceTouch::Main);
        self.touch(VoiceTouch::Main);
        self.hear(3.6, 0.0);
    }

    /// Carries on after a pause.
    fn carry_on(&mut self) {
        self.touch(VoiceTouch::Bar(2));
        self.hear(3.6, 0.0);
    }

    /// Switched off, then on again.
    fn restart(&mut self) {
        self.recorder = Recorder::open(config(&self.folder));
    }

    /// Hears a part again, to its end: the lines played.
    fn review(&mut self) -> usize {
        let asked = french().text("voice-asked");
        let mut played = 0;
        for _ in 0..100_000 {
            self.now += Duration::from_millis(10);
            self.recorder.tick(self.now);
            played += usize::from(self.recorder.take_sound().is_some());
            if self.view().title == asked {
                break;
            }
        }
        played
    }

    /// Goes to the next line: the part before heard again and approved, its own announced.
    fn reach_line(&mut self) {
        if !self.view().heard.is_empty() {
            self.review();
            self.touch(VoiceTouch::Bar(1));
        }
        if !self.view().main.is_empty() {
            self.touch(VoiceTouch::Main);
            self.hear(0.5, 0.0);
        }
    }

    fn read(&mut self, lines: usize) {
        for _ in 0..lines {
            self.reach_line();
            let view = self.view();
            if view.line == french().text("voice-quiet") {
                self.hear(20.2, 0.0);
            } else {
                self.hear(0.3, 0.0);
                self.hear(0.5, 0.3);
                self.hear(if view.talk.is_empty() { 1.05 } else { 4.1 }, 0.0);
            }
        }
    }

    /// The reading's own folder.
    fn session(&self) -> PathBuf {
        self.folder.join("fr-board-3F7A-B")
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        // Only room taken in `target/`, and gone already when nothing was written.
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn paused(view: &VoiceView) -> bool {
    view.headline == french().text("voice-paused")
}

/// The names and texts of an archive's files, stored as they are.
fn archive_text(path: &Path) -> String {
    String::from_utf8_lossy(&fs::read(path).expect("the archive")).into_owned()
}

#[test]
fn every_screen_shows_what_it_did() {
    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_omit_expression(true);
    let _bound = settings.bind_to_scope();
    let mut reader = Reader::new("screens");
    macro_rules! shows {
        ($name:literal) => {
            insta::assert_debug_snapshot!($name, reader.view());
        };
    }
    shows!("you");
    reader.touch(VoiceTouch::Choose(0, 1));
    reader.touch(VoiceTouch::Choose(1, 1));
    reader.touch(VoiceTouch::Choose(2, 0));
    shows!("you-answered");
    reader.touch(VoiceTouch::Main);
    shows!("agreement-of-a-parent");
    reader.touch(VoiceTouch::Back);
    reader.touch(VoiceTouch::Choose(1, 3));
    reader.touch(VoiceTouch::Main);
    reader.touch(VoiceTouch::Switch);
    shows!("agreement");
    reader.touch(VoiceTouch::Main);
    shows!("room");
    reader.hear(3.6, 0.0);
    shows!("part");
    reader.reach_line();
    shows!("line");
    reader.hear(0.5, 0.3);
    shows!("line-heard");
    reader.hear(9.0, 0.3);
    shows!("line-that-lasts");
    // The reader says that it is over.
    reader.touch(VoiceTouch::Bar(2));
    reader.hear(0.3, 0.0);
    reader.hear(0.05, 0.3);
    reader.hear(0.3, 0.3);
    reader.hear(1.1, 0.0);
    reader.touch(VoiceTouch::Bar(1));
    shows!("paused");
    reader.touch(VoiceTouch::Bar(1));
    shows!("paused-erase-asked");
    reader.carry_on();
    reader.read(31);
    shows!("review-begins");
    for _ in 0..3 {
        reader.now += Duration::from_secs(3);
        reader.recorder.tick(reader.now);
    }
    shows!("review");
    reader.review();
    shows!("review-asked");
    // One read again, too short.
    reader.touch(VoiceTouch::Listen(4));
    reader.hear(0.5, 0.0);
    reader.hear(0.12, 0.3);
    reader.hear(1.1, 0.0);
    reader.review();
    shows!("review-asked-one-in-red");
    reader.touch(VoiceTouch::Bar(1));
    shows!("next-part");
    reader.read(54);
    reader.reach_line();
    shows!("talk");
    reader.read(1);
    reader.reach_line();
    reader.hear(5.0, 0.0);
    shows!("silence");
    reader.hear(15.2, 0.0);
    shows!("thanks");
    let archive = archive_text(&reader.folder.join("fr-board-3F7A-B.zip"));
    let from = archive.find("{\n").expect("what is told");
    let to = archive[from..].find("PK").expect("the next file");
    insta::assert_snapshot!("told", &archive[from..from + to]);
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
    let view = reader.view();
    assert_eq!(view.progress.expect("the place").1, "41/89");
    assert_eq!(view.recordings.len(), 2);
    reader.touch(VoiceTouch::Listen(0));
    let sound = reader.recorder.take_sound().expect("a sound");
    let seconds = sound.len() as f32 / RATE as f32;
    assert!((1.2..1.6).contains(&seconds), "{seconds}");
    // Switched off; the next time, it carries on.
    reader.restart();
    assert_eq!(reader.recorder.recorded(), 40);
    reader.carry_on();
    reader.read(49);
    let view = reader.view();
    assert!(view.heard.is_empty(), "the silence is not heard again");
    assert_eq!(view.file.expect("the file").0, "voice/fr-board-3F7A-B.zip");
    assert!(view.qr.is_some());
    let left: Vec<_> = fs::read_dir(&reader.folder)
        .expect("the folder")
        .flatten()
        .collect();
    assert_eq!(left.len(), 1, "the archive alone");
    let text = archive_text(&left[0].path());
    let no = format!("→ {}", french().text("voice-no"));
    for part in [
        "001-roi.flac",
        "088-talk.flac",
        "089-silence.flac",
        "\"nickname\": \"board-3F7A\"",
        &no,
    ] {
        assert!(text.contains(part), "{part}");
    }
    reader.touch(VoiceTouch::Main);
    assert!(reader.recorder.left());
}

#[test]
fn a_part_heard_again() {
    let mut reader = Reader::new("again");
    reader.start(2);
    reader.read(33);
    let view = reader.view();
    assert_eq!((view.heard.len(), view.bar.len()), (33, 2));
    assert_eq!(view.title, french().text("voice-reviewing"));
    reader.recorder.tick(reader.now);
    let sound = reader.recorder.take_sound().expect("the first line");
    let seconds = sound.len() as f32 / RATE as f32;
    assert!((1.2..1.6).contains(&seconds), "{seconds}");
    assert!(sound.iter().any(|&x| x > 8000), "as loud as it was read");
    assert_eq!(reader.view().heard[0].mark, HeardMark::Now);
    // One read again, too short this time: heard alone, then pointed out.
    reader.touch(VoiceTouch::Listen(4));
    assert!(reader.recorder.take_hush());
    let view = reader.view();
    assert_eq!(view.line, "cavalier");
    assert_eq!(view.progress.expect("the place").1, "5/89");
    reader.hear(0.5, 0.0);
    reader.hear(0.12, 0.3);
    reader.hear(1.1, 0.0);
    assert_eq!(reader.review(), 1);
    let view = reader.view();
    assert_eq!(view.heard[4].mark, HeardMark::Bad);
    assert_eq!(view.heard[4].why, french().text("voice-short"));
    assert_eq!((view.heard_at, view.bar.len()), (4, 3));
    assert_eq!(reader.recorder.recorded(), 33);
    // Those in red once more, well read.
    reader.touch(VoiceTouch::Bar(2));
    reader.hear(0.5, 0.0);
    reader.hear(0.6, 0.3);
    reader.hear(1.1, 0.0);
    reader.review();
    assert_eq!(reader.view().heard[4].mark, HeardMark::Heard);
    // The arrow pauses.
    reader.touch(VoiceTouch::Back);
    assert!(paused(&reader.view()));
    // Switched off before it is approved: heard again the next time, then no more.
    for heard in [33, 0] {
        reader.restart();
        reader.carry_on();
        assert_eq!(reader.view().heard.len(), heard);
        if heard > 0 {
            reader.touch(VoiceTouch::Bar(1));
        }
    }
}

#[test]
fn left_alone_erased_and_a_parent() {
    let mut reader = Reader::new("alone");
    reader.start(1);
    reader.read(2);
    // Nobody reads: it pauses, and keeps what was read.
    reader.hear(21.0, 0.0);
    assert!(paused(&reader.view()));
    assert_eq!(reader.recorder.recorded(), 2);
    let told = fs::read_to_string(reader.session().join("session.json")).expect("what is told");
    let told: serde_json::Value = serde_json::from_str(&told).expect("JSON");
    assert_eq!(told["parentAgreed"], true);
    // Erased: asked for twice.
    reader.touch(VoiceTouch::Bar(1));
    assert!(reader.session().exists());
    reader.touch(VoiceTouch::Bar(1));
    assert!(!reader.session().exists());
    assert!(!reader.view().choices.is_empty(), "the questions again");
}

#[test]
fn a_parents_agreement_goes_with_the_files() {
    let mut reader = Reader::new("parent");
    reader.start(1);
    reader.read(89);
    let text = archive_text(&reader.folder.join("fr-board-3F7A-B.zip"));
    let agreement = text.find("agreement.txt").expect("the agreement") + "agreement.txt".len();
    let parent = french().text("voice-parent");
    assert!(text[agreement..].starts_with(&parent));
}

#[test]
fn a_card_that_cannot_be_written() {
    let mut reader = Reader::new("full");
    reader.start(2);
    reader.read(1);
    fs::remove_dir_all(reader.session()).expect("removed");
    reader.read(1);
    let view = reader.view();
    assert!(view.problem && !view.note.is_empty());
    assert_eq!(reader.recorder.recorded(), 1);
}
