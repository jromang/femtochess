//! "Lend your voice" (#104): its entry in the settings, and what its screens show. The recorder
//! itself (`crates/voice-recorder`) runs on its own, the board restarted: the microphones need
//! the room the engines take.

use femtochess_platform::Presence;

use crate::settings::{SettingsPage, SettingsRow};
use crate::{Choice, Command, Part, Qr, Ui, text};

/// A touch on the recorder's screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceTouch {
    Back,
    /// The blue button.
    Main,
    /// An option of a row of choices.
    Choose(usize, usize),
    /// The line with a switch.
    Switch,
    /// Hears a recording again.
    Listen(usize),
    /// A button of the bar at the bottom.
    Bar(usize),
}

/// A line of a part heard again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeardLine {
    pub text: String,
    pub mark: HeardMark,
    /// What seems wrong with it.
    pub why: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeardMark {
    /// Not heard yet.
    None,
    Heard,
    /// It sounds.
    Now,
    /// Something seems wrong with it.
    Bad,
}

/// One of its screens: what is empty is not there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VoiceView {
    pub title: String,
    /// In the place of the title and its arrow: the part, "61/89", and how far, 0 to 1.
    pub progress: Option<(String, String, f32)>,
    /// The line to read, large.
    pub line: String,
    /// How it is said.
    pub said: String,
    /// The text to read, whole: a touch anywhere pauses.
    pub talk: String,
    /// The voice's level, 0 to 1.
    pub level: Option<f32>,
    pub headline: String,
    pub text: String,
    /// Greyed, under it; or in red, what went wrong.
    pub note: String,
    pub problem: bool,
    pub choices: Vec<(String, Vec<Choice>)>,
    pub switch: Option<(String, bool)>,
    /// A part heard again: its lines, a touch on one reads it again; and the one to have in sight.
    pub heard: Vec<HeardLine>,
    pub heard_at: usize,
    /// The last lines, to hear again, and the word that does.
    pub recordings: Vec<String>,
    pub listen: String,
    /// A file, and a line under it.
    pub file: Option<(String, String)>,
    pub qr: Option<Qr>,
    pub main: String,
    pub bar: Vec<String>,
}

impl Ui {
    /// Its page, when its row is not greyed.
    pub(crate) fn voice_page(&self) -> Option<SettingsPage> {
        let row = self.voice_row()?;
        row.enabled.then_some(SettingsPage::Voice)
    }

    /// The settings' row; none on a device without microphones.
    pub(crate) fn voice_row(&self) -> Option<SettingsRow> {
        let lang = self.language();
        if self.capabilities.presence(Part::Microphone) == Presence::Absent {
            return None;
        }
        let why = self
            .missing(Part::Microphone)
            .or_else(|| self.missing(Part::Card));
        let row = SettingsRow::new(
            text::voice_title(lang),
            text::voice_summary(lang),
            Command::OpenVoiceRecorder,
        );
        Some(row.unless(why))
    }

    /// What it is, before the board restarts.
    pub(crate) fn voice_view(&self) -> VoiceView {
        let lang = self.language();
        VoiceView {
            title: text::voice_title(lang),
            text: text::voice_intro(lang),
            note: text::voice_restarts(lang),
            main: text::voice_go_on(lang),
            ..VoiceView::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Opponent, Power, View, view};
    use femtochess_core::preferences::Preferences;
    use femtochess_core::session::{Session, Settings};
    use std::time::Duration;

    #[test]
    fn from_the_settings_to_the_recorder() {
        let now = Duration::from_secs(1);
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        ui.apply(&mut s, Command::OpenSettings, now);
        let View::Settings(list) = view(&s, &ui, "Maia", now) else {
            panic!("the settings")
        };
        let row = &list.rows[list.rows.len() - 2];
        assert_eq!(row.command, Command::OpenVoiceRecorder);
        ui.apply(&mut s, Command::OpenVoiceRecorder, now);
        assert!(matches!(view(&s, &ui, "Maia", now), View::Voice(_)));
        let applied = ui.apply(&mut s, Command::Voice(VoiceTouch::Main), now);
        assert!(applied.voice_recorder);
        assert_eq!(applied.power, Some(Power::Restart));
        ui.apply(&mut s, Command::Voice(VoiceTouch::Back), now);
        assert!(matches!(view(&s, &ui, "Maia", now), View::Settings(_)));
        // Without the card, greyed; without microphones, not there.
        ui.capabilities.card = false;
        assert!(ui.voice_row().is_some_and(|row| !row.enabled));
        ui.apply(&mut s, Command::OpenVoiceRecorder, now);
        assert!(matches!(view(&s, &ui, "Maia", now), View::Settings(_)));
        ui.capabilities.microphone = false;
        assert!(ui.voice_row().is_none());
    }
}
