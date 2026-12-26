//! What Home says after a crash: one notice after the other, after the start's other news.

use std::time::Duration;

use femtochess_i18n::message;
use femtochess_platform::{CRASH_REPORT, Cause, Content, Recovery};

use crate::{Language, Ui};

/// How long each notice stays.
const EACH: Duration = Duration::from_secs(10);

/// The notices of a crash.
#[derive(Clone, Debug, Default)]
pub(crate) struct News {
    from: Duration,
    texts: Vec<String>,
}

impl News {
    /// The notice of this moment.
    pub(crate) fn at(&self, now: Duration) -> Option<&str> {
        let since = now.checked_sub(self.from)?;
        let turn = usize::try_from(since.as_secs() / EACH.as_secs()).unwrap_or(usize::MAX);
        self.texts.get(turn).map(String::as_str)
    }
}

impl Ui {
    /// Says on Home that the last start crashed, why, and what this one does about it.
    pub(crate) fn recovered(&mut self, recovery: &Recovery, now: Duration) {
        let from = self
            .notice
            .as_ref()
            .map_or(now, |(_, until)| now.max(*until));
        self.crash_news = News {
            from,
            texts: texts(self.language(), recovery),
        };
    }
}

fn texts(lang: Language, recovery: &Recovery) -> Vec<String> {
    let mut texts = Vec::new();
    if recovery.content == Content::LeftOut {
        texts.push(message!(lang, "crash-card-left-out"));
    }
    texts.push(match &recovery.cause {
        Cause::Error(message) => message!(lang, "crash-error", message = message.as_str()),
        Cause::Frozen => message!(lang, "crash-frozen"),
        Cause::Unknown => message!(lang, "crash-unknown"),
    });
    if recovery.reported {
        texts.push(message!(lang, "crash-report", path = CRASH_REPORT));
    }
    texts
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_core::preferences::Preferences;

    fn said(recovery: &Recovery) -> Vec<String> {
        let mut ui = Ui::new(Preferences::default(), Vec::new(), 1);
        ui.recovered(recovery, Duration::ZERO);
        (0..60)
            .step_by(10)
            .map_while(|s| ui.notice(Duration::from_secs(s + 5)).map(str::to_owned))
            .collect()
    }

    #[test]
    fn a_crash_is_said_then_where_its_report_is() {
        let lang = Language::En;
        let recovery = Recovery {
            cause: Cause::Error("no table".into()),
            reported: true,
            content: Content::Read,
        };
        let error = message!(lang, "crash-error", message = "no table");
        assert!(error.contains("no table"));
        let report = message!(lang, "crash-report", path = CRASH_REPORT);
        assert_eq!(said(&recovery), [error, report]);
    }

    #[test]
    fn a_start_without_the_cards_content_says_so_first() {
        let lang = Language::En;
        let recovery = Recovery {
            cause: Cause::Frozen,
            reported: false,
            content: Content::LeftOut,
        };
        assert_eq!(
            said(&recovery),
            [
                message!(lang, "crash-card-left-out"),
                message!(lang, "crash-frozen")
            ]
        );
    }

    #[test]
    fn other_news_come_first() {
        let mut ui = Ui::new(Preferences::default(), Vec::new(), 1);
        ui.updated("0.3.0", Duration::ZERO);
        let recovery = Recovery {
            cause: Cause::Unknown,
            reported: false,
            content: Content::Read,
        };
        ui.recovered(&recovery, Duration::ZERO);
        let said = |s| ui.notice(Duration::from_secs(s));
        let updated = crate::text::updates_updated(Language::En, "0.3.0");
        assert_eq!(said(0), Some(updated.as_str()));
        assert_eq!(
            said(10),
            Some(message!(Language::En, "crash-unknown").as_str())
        );
        assert_eq!(said(20), None);
    }
}
