//! Lend your voice: its entry in the settings, and the recorder's screens.

use femtochess_ui_model::{HeardMark, VoiceView};

use super::{choice_row, count, kept, labels, list, qr};
use crate::{
    DeviceWindow, HeardLineData, HeardState, ReadingData, ReviewData, VoiceBody, VoiceData,
    VoicePageData,
};

/// The forum's code's side, in pixels at most.
const QR: usize = 164;

/// The screen, whose voice's level moves: what did not change is not drawn again.
pub(super) fn show(d: &DeviceWindow, v: &VoiceView) {
    let shown = d.get_voice();
    let body = if !v.line.is_empty() || !v.talk.is_empty() {
        VoiceBody::Reading
    } else if !v.heard.is_empty() {
        VoiceBody::Review
    } else {
        VoiceBody::Page
    };
    let (part, place, done) = match &v.progress {
        Some((part, place, done)) => (part.as_str(), place.as_str(), *done),
        None => ("", "", 0.0),
    };
    // Its last button goes on, but under a line to read.
    let main = v.bar.len().checked_sub(1).filter(|_| v.line.is_empty());
    d.set_voice(VoiceData {
        title: v.title.as_str().into(),
        has_progress: v.progress.is_some(),
        part: part.into(),
        place: place.into(),
        done,
        body,
        page: page(v, &shown.page),
        reading: ReadingData {
            line: v.line.as_str().into(),
            said: v.said.as_str().into(),
            talk: v.talk.as_str().into(),
            listening: v.level.is_some() && v.talk.is_empty(),
        },
        review: review(v, &shown.review),
        actions: kept(
            &shown.actions,
            labels(v.bar.iter().map(String::as_str), main),
        ),
    });
    d.set_voice_level(v.level.unwrap_or_default());
}

fn page(v: &VoiceView, shown: &VoicePageData) -> VoicePageData {
    let (switch, switch_on) = v.switch.as_ref().map_or(("", false), |(s, on)| (s, *on));
    let (file, file_detail) = v.file.as_ref().map_or(("", ""), |(f, d)| (f, d));
    VoicePageData {
        headline: v.headline.as_str().into(),
        text: v.text.as_str().into(),
        note: v.note.as_str().into(),
        problem: v.problem,
        choices: list(&v.choices, |(label, options)| choice_row(label, options)),
        has_switch: v.switch.is_some(),
        switch: switch.into(),
        switch_on,
        recordings: kept(
            &shown.recordings,
            list(&v.recordings, |name| name.as_str().into()),
        ),
        listen: v.listen.as_str().into(),
        has_file: v.file.is_some(),
        file: file.into(),
        file_detail: file_detail.into(),
        qr: qr::data(v.qr.as_ref(), QR),
        said: v.said.as_str().into(),
        main: v.main.as_str().into(),
    }
}

fn review(v: &VoiceView, shown: &ReviewData) -> ReviewData {
    let lines = list(&v.heard, |line| HeardLineData {
        text: line.text.as_str().into(),
        mark: match line.mark {
            HeardMark::None => HeardState::Unheard,
            HeardMark::Heard => HeardState::Heard,
            HeardMark::Now => HeardState::Sounding,
            HeardMark::Bad => HeardState::Bad,
        },
        why: line.why.as_str().into(),
    });
    ReviewData {
        lines: kept(&shown.lines, lines),
        at: count(v.heard_at),
    }
}
