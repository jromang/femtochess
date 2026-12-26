//! What the recorder's screens show.

use std::sync::OnceLock;

use femtochess_audio::listen::Problem;
use femtochess_i18n::Arg;
use femtochess_ui_model::{Choice, HeardLine, HeardMark, Qr, VoiceView};

use super::storage::Archive;
use super::{Hearing, ROOM, Recorder, Review, Stage};
use crate::lines::Kind;

/// The topic of the forum where the volunteers come forward.
const FORUM: &str = "https://femtochess.discourse.group/t/22";

/// Its code, made once.
fn forum() -> Option<Qr> {
    static CODE: OnceLock<Option<Qr>> = OnceLock::new();
    CODE.get_or_init(|| Qr::new(FORUM)).clone()
}

impl Recorder {
    /// What the screen shows.
    pub fn view(&self) -> VoiceView {
        match &self.stage {
            Stage::You => self.questions(),
            Stage::Agree => self.agreement(),
            Stage::Room(_) => VoiceView {
                title: self.text("voice-title"),
                headline: self.text("voice-table"),
                text: self.text("voice-distance"),
                ..VoiceView::default()
            },
            Stage::Part => self.part_to_come(),
            Stage::Line(hearing) => self.line_to_read(hearing),
            Stage::Review(review) => self.part_heard_again(review),
            Stage::Paused => self.paused(),
            Stage::Done(files) => self.thanks(files),
            Stage::Left => VoiceView::default(),
        }
    }

    fn text(&self, id: &str) -> String {
        self.config.language.text(id)
    }

    /// The card's failure, if there was one.
    fn failure(&self) -> Option<String> {
        self.problem.then(|| self.text("voice-problem"))
    }

    fn questions(&self) -> VoiceView {
        let row = |label: &str, options: &[&str], chosen: Option<usize>| {
            let options = options.iter().enumerate().map(|(i, id)| Choice {
                label: self.text(id),
                selected: chosen == Some(i),
                enabled: true,
            });
            (self.text(label), options.collect())
        };
        let native = self.answers.native.map(|yes| usize::from(!yes));
        let ages = ["voice-age-1", "voice-age-2", "voice-age-3", "voice-age-4"];
        let genders = ["voice-woman", "voice-man", "voice-skip"];
        VoiceView {
            title: self.text("voice-you"),
            choices: vec![
                row("voice-native", &["voice-yes", "voice-no"], native),
                row("voice-age", &ages, self.answers.age),
                row("voice-gender", &genders, Some(self.answers.gender)),
            ],
            main: self.text("voice-next"),
            ..VoiceView::default()
        }
    }

    fn agreement(&self) -> VoiceView {
        VoiceView {
            title: self.text("voice-agreement"),
            text: self.text(if self.answers.minor() {
                "voice-parent"
            } else {
                "voice-agree"
            }),
            note: self.failure().unwrap_or_default(),
            problem: true,
            switch: Some((self.text("voice-publish"), self.answers.publish)),
            main: self.text("voice-accept"),
            ..VoiceView::default()
        }
    }

    fn part_to_come(&self) -> VoiceView {
        let (headline, text) = self
            .line()
            .map(|line| {
                let hint = format!("voice-hint-{}", line.part + 1);
                (line.title.clone(), self.text(&hint))
            })
            .unwrap_or_default();
        VoiceView {
            title: self.text("voice-title"),
            headline,
            text,
            main: self.text("voice-go-on"),
            ..VoiceView::default()
        }
    }

    fn line_to_read(&self, hearing: &Hearing) -> VoiceView {
        let Some(line) = self.line() else {
            return VoiceView::default();
        };
        let progress = self.progress();
        let mut bar = vec![self.text("voice-redo"), self.text("voice-pause")];
        if hearing.stuck {
            bar.push(self.text("voice-next"));
        }
        match line.kind {
            Kind::Line => VoiceView {
                progress,
                line: line.text.clone(),
                said: line.said.clone(),
                level: Some((self.shown * 10.0).round() / 10.0),
                bar,
                ..VoiceView::default()
            },
            Kind::Talk => VoiceView {
                progress,
                talk: line.text.clone(),
                ..VoiceView::default()
            },
            Kind::Silence => {
                let seconds = hearing.samples.len() as f32 / self.config.rate as f32;
                VoiceView {
                    progress,
                    line: self.text("voice-quiet"),
                    said: format!("{:.0} s", (ROOM - seconds).max(0.0).ceil()),
                    bar,
                    ..VoiceView::default()
                }
            }
        }
    }

    fn part_heard_again(&self, review: &Review) -> VoiceView {
        let indexes = self.part(review.part);
        let bad = self.bad(review.part);
        let playing = review.playing();
        let (title, again) = if playing {
            ("voice-reviewing", "voice-stop")
        } else {
            ("voice-asked", "voice-again")
        };
        let mut bar = vec![self.text(again), self.text("voice-all-good")];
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
            title: self.text(title),
            heard_at: indexes
                .iter()
                .position(|&i| Some(i) == sight)
                .unwrap_or(if playing { 0 } else { indexes.len() }),
            heard: indexes
                .iter()
                .map(|&i| self.line_heard(review, i))
                .collect(),
            bar,
            ..VoiceView::default()
        }
    }

    /// A line of a part heard again.
    fn line_heard(&self, review: &Review, index: usize) -> HeardLine {
        let line = self
            .session
            .as_ref()
            .and_then(|s| s.script.lines.get(index));
        let problem = self.problems.get(&index);
        HeardLine {
            text: line.map(|line| line.text.clone()).unwrap_or_default(),
            mark: match problem {
                _ if review.now == Some(index) => HeardMark::Now,
                Some(_) => HeardMark::Bad,
                None if review.heard.contains(&index) => HeardMark::Heard,
                None => HeardMark::None,
            },
            why: match problem {
                Some(Problem::TooLoud) => self.text("voice-too-loud"),
                Some(Problem::Faint) => self.text("voice-faint"),
                Some(Problem::Short) => self.text("voice-short"),
                None => String::new(),
            },
        }
    }

    fn paused(&self) -> VoiceView {
        let erase = if self.sure {
            "voice-erase-sure"
        } else {
            "voice-erase"
        };
        VoiceView {
            progress: self.progress(),
            headline: self.text("voice-paused"),
            note: self
                .failure()
                .unwrap_or_else(|| self.text("voice-paused-text")),
            problem: self.problem,
            recordings: self.recent.iter().map(|(text, _)| text.clone()).collect(),
            listen: self.text("voice-listen"),
            bar: vec![
                self.text("voice-play"),
                self.text(erase),
                self.text("voice-carry-on"),
            ],
            ..VoiceView::default()
        }
    }

    fn thanks(&self, files: &[Archive]) -> VoiceView {
        let file = files.first().map(|Archive { name, .. }| {
            let size = files.iter().map(|file| f64::from(file.size)).sum::<f64>() / 1e6;
            let name = match files.len() {
                1 => format!("voice/{name}"),
                n => format!("voice/{name} (1-{n})"),
            };
            let size = [("size", Arg::Decimal(size, 1))];
            (name, self.config.language.format("voice-on-card", &size))
        });
        VoiceView {
            title: self.text("voice-thanks"),
            said: self.text("voice-send"),
            file,
            qr: forum(),
            main: self.text("voice-play"),
            ..VoiceView::default()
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
