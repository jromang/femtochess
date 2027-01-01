//! Away from a game: Gaia's analysis, the tutor's verdict, the recorded games, the trainings.

use femtochess_ui_model::{AnalysisView, GamesView, ReplayView, Tone, TrainingView, TutorView};

use super::board::fixes;
use super::{actions, choices, items, kept, list};
use crate::{
    AnalysisData, AnalysisLineData, DeviceWindow, GamesData, LichessRowData, ReplayData,
    ReplayTone, TrainingData, TutorData,
};

/// The analysis, which goes on: what did not change is not drawn again.
pub(super) fn show_analysis(d: &DeviceWindow, v: &AnalysisView) {
    let shown = d.get_analysis();
    let lines = list(&v.lines, |l| AnalysisLineData {
        score: l.score.as_str().into(),
        moves: l.moves.as_str().into(),
    });
    let lichess = v.lichess.as_ref();
    let known = lichess.map_or_default(|s| s.rows.as_slice());
    let rows = list(known, |r| LichessRowData {
        label: r.label.as_str().into(),
        text: r.text.as_str().into(),
        has_share: r.share.is_some(),
        share: r.share.unwrap_or_default(),
    });
    d.set_analysis(AnalysisData {
        eval: v.eval.as_str().into(),
        engine: v.engine.as_str().into(),
        to_move: v.to_move.as_str().into(),
        lines: kept(&shown.lines, lines),
        has_lichess: lichess.is_some(),
        lichess_title: lichess.map_or("", |s| s.title.as_str()).into(),
        lichess_rows: kept(&shown.lichess_rows, rows),
        actions: kept(&shown.actions, actions(&v.actions, None)),
    });
    d.set_white_share(v.white_share);
}

impl From<&TutorView> for TutorData {
    fn from(v: &TutorView) -> TutorData {
        TutorData {
            mark: v.mark.as_str().into(),
            name: v.name.as_str().into(),
            eval: v.eval.as_str().into(),
            board: (&v.board).into(),
            threat: v.threat,
            san: v.san.as_str().into(),
            reason: v.reason.as_str().into(),
            line: v.line.as_str().into(),
            players: v.players.as_str().into(),
            actions: actions(&v.actions, Some(0)),
        }
    }
}

impl From<&GamesView> for GamesData {
    fn from(v: &GamesView) -> GamesData {
        GamesData {
            title: v.title.as_str().into(),
            tabs: choices(&v.tabs),
            items: items(&v.items),
            key: v.key.as_str().into(),
        }
    }
}

impl From<&ReplayView> for ReplayData {
    fn from(v: &ReplayView) -> ReplayData {
        let (can_back, can_forward) = v.steps.unwrap_or_default();
        ReplayData {
            tone: match v.tone {
                Tone::Step => ReplayTone::Step,
                Tone::Play => ReplayTone::Play,
                Tone::Fix => ReplayTone::Fix,
                Tone::Good => ReplayTone::Good,
            },
            title: v.title.as_str().into(),
            status: v.status.as_str().into(),
            opening: v.opening.as_deref().unwrap_or_default().into(),
            board: (&v.board).into(),
            caption: v.caption.as_str().into(),
            headline: v.headline.as_str().into(),
            mark: v.mark.as_str().into(),
            from_to: v.from_to.as_str().into(),
            about: v.about.as_str().into(),
            text: v.text.as_str().into(),
            fixes: fixes(&v.fixes),
            steps: v.steps.is_some(),
            can_back,
            can_forward,
            actions: actions(&v.actions, v.main),
            note: v.note.as_str().into(),
        }
    }
}

impl From<&TrainingView> for TrainingData {
    fn from(v: &TrainingView) -> TrainingData {
        let [first, second] = &v.choices;
        TrainingData {
            title: v.title.as_str().into(),
            status: v.status.as_str().into(),
            subject_label: v.subject_label.as_str().into(),
            subject: v.subject.as_str().into(),
            first: first.into(),
            second: second.into(),
            start: v.start.as_str().into(),
            note: v.note.as_str().into(),
        }
    }
}
