//! What the recorder's screens show.

use femtochess_audio::listen::Problem;
use femtochess_i18n::Arg;
use femtochess_ui_model::{Choice, HeardLine, HeardMark, Qr, VoiceView};

use super::{ROOM, Recorder, Stage};
use crate::lines::Kind;

/// The topic of the forum where the volunteers come forward.
const FORUM: &str = "https://femtochess.discourse.group/t/22";

impl Recorder {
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
