//! The player's own time controls (#219): one a mode, set field by field from the clock screen and
//! kept in the preferences.

use std::time::Duration;

use femtochess_core::clock::{Cadence, TimeControl};
use femtochess_core::shakmaty::Color;

use crate::cadence::summary;
use crate::command::CustomCommand;
use crate::navigation::Touch;
use crate::new_game::Over;
use crate::{Choice, Command, Language, Ui, text};

/// The steps of a field: from its least value, each step up to the value beside it.
type Steps = &'static [(u32, u32)];

const MINUTES: Steps = &[(1, 60), (5, 180)];
const INCREMENT: Steps = &[(1, 30), (5, 60)];
const MOVES: Steps = &[(1, 99)];
const SECONDS: Steps = &[(1, 30), (5, 120), (30, 600)];
const DEPTH: Steps = &[(1, 40)];
const NODES: Steps = &[
    (1, 10),
    (10, 100),
    (100, 1000),
    (1000, 10_000),
    (10_000, 100_000),
    (100_000, 1_000_000),
];

/// The value after `value`, or before it, from `least`; the same at an end.
fn next(steps: Steps, least: u32, value: u32, up: bool) -> u32 {
    let mut before = least;
    let mut at = least;
    for &(step, to) in steps {
        while at < to {
            // From 1, by fives: 5, 10…
            let after = (at / step + 1) * step;
            if up && after > value {
                return after;
            }
            if !up && after >= value {
                return if at < value { at } else { before };
            }
            before = at;
            at = after;
        }
    }
    if up { value.max(at) } else { at.min(value) }
}

/// A time control being set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Custom {
    cadence: Cadence,
    /// The field that − and + change.
    field: usize,
}

/// The screen that sets one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomView {
    pub title: String,
    /// "25+10".
    pub headline: String,
    /// What it gives, in words.
    pub words: String,
    /// The fields, or the way a time a move is kept to; each one's command beside it.
    pub choices: Vec<Choice>,
    pub commands: Vec<Command>,
    pub value: String,
    pub unit: String,
    /// "Use 25+10".
    pub save: String,
}

const fn seconds(s: u32) -> Duration {
    Duration::from_secs(s as u64)
}

const fn minutes(m: u32) -> Duration {
    Duration::from_secs(m as u64 * 60)
}

fn whole(time: Duration, unit: u64) -> u32 {
    u32::try_from(time.as_secs() / unit).unwrap_or(u32::MAX)
}

impl Custom {
    /// From the one kept, else the time control chosen if it is of this mode, else a first
    /// guess.
    pub(crate) fn new(mode: usize, kept: Option<Cadence>, chosen: Cadence) -> Custom {
        let guess = match mode {
            0 => Cadence::Game(TimeControl::fischer(25, 10)),
            1 => Cadence::tournament(40, 75, 15, 30),
            2 => Cadence::MoveAverage(seconds(20)),
            3 => Cadence::Depth(8),
            _ => Cadence::Nodes(1000),
        };
        let chosen = Some(chosen).filter(|c| c.mode() == mode);
        Custom {
            cadence: kept.or(chosen).unwrap_or(guess),
            field: 0,
        }
    }

    fn black_field(&self) -> bool {
        matches!((self.cadence.mode(), self.field), (0, 2) | (1, 4))
    }

    /// The field's value, its steps and its least.
    fn field(&self) -> (u32, Steps, u32) {
        match (self.cadence, self.field) {
            (Cadence::Odds(odds), _) => {
                let side = if self.black_field() {
                    Color::Black
                } else {
                    Color::White
                };
                Self {
                    cadence: odds.for_side(side),
                    ..*self
                }
                .field()
            }
            (Cadence::Game(tc), 0 | 2) => (whole(tc.base, 60), MINUTES, 1),
            (Cadence::Game(tc), _) => (whole(tc.increment, 1), INCREMENT, 0),
            (Cadence::Tournament { moves, .. }, 0) => (moves, MOVES, 1),
            (Cadence::Tournament { base, .. }, 1 | 4) => (whole(base, 60), MINUTES, 1),
            (Cadence::Tournament { then, .. }, 2) => (whole(then, 60), MINUTES, 1),
            (Cadence::Tournament { increment, .. }, _) => (whole(increment, 1), INCREMENT, 0),
            (Cadence::MoveTime(time) | Cadence::MoveAverage(time), _) => {
                (whole(time, 1), SECONDS, 1)
            }
            (Cadence::Depth(depth), _) => (depth, DEPTH, 1),
            (Cadence::Nodes(nodes), _) => (nodes, NODES, 1),
        }
    }

    pub(crate) fn step(&mut self, up: bool) {
        let (value, steps, least) = self.field();
        let to = next(steps, least, value, up);
        if self.black_field() {
            self.cadence = self.cadence.with_black_minutes(to.into());
            return;
        }
        match (&mut self.cadence, self.field) {
            (Cadence::Odds(odds), _) => {
                let mut white = Self {
                    cadence: odds.for_side(Color::White),
                    field: self.field,
                };
                white.step(up);
                self.cadence = white.cadence.with_black_minutes(odds.black_minutes);
            }
            (Cadence::Game(tc), 0) => tc.base = minutes(to),
            (Cadence::Game(tc), _) => tc.increment = seconds(to),
            (Cadence::Tournament { moves, .. }, 0) => *moves = to,
            (Cadence::Tournament { base, .. }, 1) => *base = minutes(to),
            (Cadence::Tournament { then, .. }, 2) => *then = minutes(to),
            (Cadence::Tournament { increment, .. }, _) => *increment = seconds(to),
            (Cadence::MoveTime(time) | Cadence::MoveAverage(time), _) => *time = seconds(to),
            (Cadence::Depth(depth), _) => *depth = to,
            (Cadence::Nodes(nodes), _) => *nodes = to,
        }
    }

    pub(crate) fn pick(&mut self, field: usize) {
        self.field = field;
    }

    /// A time a move kept to on average, or never overrun.
    pub(crate) fn average(&mut self, average: bool) {
        if let Cadence::MoveTime(time) | Cadence::MoveAverage(time) = self.cadence {
            self.cadence = if average {
                Cadence::MoveAverage(time)
            } else {
                Cadence::MoveTime(time)
            };
        }
    }

    fn words(&self, lang: Language) -> String {
        match self.cadence {
            Cadence::Odds(odds) => text::custom_odds(lang, odds),
            Cadence::Game(tc) => {
                text::custom_game(lang, whole(tc.base, 60), whole(tc.increment, 1))
            }
            Cadence::Tournament {
                moves,
                base,
                then,
                increment,
            } => text::custom_tournament(
                lang,
                moves,
                whole(base, 60),
                whole(then, 60),
                whole(increment, 1),
            ),
            Cadence::MoveTime(time) => text::custom_exact(lang, whole(time, 1)),
            Cadence::MoveAverage(time) => text::custom_average(lang, whole(time, 1)),
            Cadence::Depth(depth) => text::custom_depth(lang, depth),
            Cadence::Nodes(nodes) => text::custom_nodes(lang, nodes),
        }
    }

    pub(crate) fn view(&self, lang: Language) -> CustomView {
        let label = summary(lang, self.cadence).1;
        let of = |labels: Vec<String>, chosen: usize, command: fn(usize) -> Command| {
            let commands = (0..labels.len()).map(command).collect();
            let choices = labels
                .into_iter()
                .enumerate()
                .map(|(i, label)| Choice {
                    label,
                    selected: i == chosen,
                    enabled: true,
                })
                .collect();
            (choices, commands)
        };
        let (choices, commands): (Vec<Choice>, Vec<Command>) = match self.cadence {
            Cadence::Game(_)
            | Cadence::Odds(femtochess_core::clock::TimeOdds { period: None, .. }) => of(
                vec![
                    if matches!(self.cadence, Cadence::Odds(_)) {
                        text::white(lang)
                    } else {
                        text::field_minutes(lang)
                    },
                    text::field_increment(lang),
                    text::black(lang),
                ],
                self.field,
                Command::CustomField,
            ),
            Cadence::Tournament { .. } | Cadence::Odds(_) => of(
                vec![
                    text::field_moves(lang),
                    if matches!(self.cadence, Cadence::Odds(_)) {
                        text::white(lang)
                    } else {
                        text::unit_minutes(lang)
                    },
                    text::field_then(lang),
                    format!("+ {}", text::unit_seconds(lang)),
                    text::black(lang),
                ],
                self.field,
                Command::CustomField,
            ),
            Cadence::MoveTime(_) | Cadence::MoveAverage(_) => of(
                vec![text::custom_exactly(lang), text::custom_on_average(lang)],
                usize::from(matches!(self.cadence, Cadence::MoveAverage(_))),
                |i| Command::CustomAverage(i == 1),
            ),
            Cadence::Depth(_) | Cadence::Nodes(_) => (Vec::new(), Vec::new()),
        };
        let unit = match (self.cadence.mode(), self.field) {
            (0, 0 | 2) | (1, 1 | 2 | 4) => text::unit_minutes(lang),
            (1, 0) | (3 | 4, _) => String::new(),
            _ => text::unit_seconds(lang),
        };
        CustomView {
            title: text::custom_clock(lang),
            words: self.words(lang),
            choices,
            commands,
            value: self.field().0.to_string(),
            unit,
            save: text::custom_use(lang, &label),
            headline: label,
        }
    }
}

impl Ui {
    pub(crate) fn custom_command(&mut self, command: CustomCommand, touch: &mut Touch<'_>) {
        let Some(new_game) = self.stack.new_game.as_mut() else {
            return;
        };
        let Over::Custom(custom) = &mut new_game.over else {
            return;
        };
        match command {
            CustomCommand::CloseCustom => {
                new_game.over = Over::Clock(custom.cadence.mode());
            }
            CustomCommand::CustomField(field) => custom.pick(field),
            CustomCommand::CustomAverage(average) => custom.average(average),
            CustomCommand::CustomDown => custom.step(false),
            CustomCommand::CustomUp => custom.step(true),
            // Kept, and chosen for the new game.
            CustomCommand::UseCustom => {
                let cadence = custom.cadence;
                self.prefs.custom_times[cadence.mode()] = Some(cadence);
                new_game.draft.custom_times = self.prefs.custom_times;
                new_game.draft.cadence = cadence;
                new_game.over = Over::Nothing;
                touch.applied.preferences_changed = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Opponent, View, view};
    use femtochess_core::preferences::Preferences;
    use femtochess_core::session::{Session, Settings};

    const T: Duration = Duration::ZERO;
    const EN: Language = Language::En;

    #[test]
    fn values_step_by_step() {
        let all = |steps, least| {
            let mut values = vec![least];
            loop {
                let last = values[values.len() - 1];
                let after = next(steps, least, last, true);
                if after == last {
                    break values;
                }
                assert_eq!(next(steps, least, after, false), last, "{after} and back");
                values.push(after);
            }
        };
        let minutes = all(MINUTES, 1);
        assert_eq!((minutes[0], minutes[59], minutes[60]), (1, 60, 65));
        assert_eq!(minutes.last(), Some(&180));
        assert_eq!(all(INCREMENT, 0).len(), 31 + 6);
        assert_eq!(all(NODES, 1).len(), 10 + 5 * 9);
        assert_eq!(next(MINUTES, 1, 1, false), 1);
        // A value set by hand in the preferences, between two steps or beyond the last.
        assert_eq!(next(MINUTES, 1, 62, true), 65);
        assert_eq!(next(MINUTES, 1, 62, false), 60);
        assert_eq!(next(MINUTES, 1, 500, true), 500);
        assert_eq!(next(MINUTES, 1, 500, false), 180);
    }

    fn clock(mode: usize) -> (Session, Ui) {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        ui.apply(&mut s, Command::OpenNewGame, T);
        ui.apply(&mut s, Command::OpenClock, T);
        ui.apply(&mut s, Command::ClockMode(mode), T);
        (s, ui)
    }

    fn shown(s: &Session, ui: &Ui) -> CustomView {
        match view(s, ui, "Maia", T) {
            View::Custom(v) => v,
            other => panic!("not the custom clock: {other:?}"),
        }
    }

    /// The chip of the clock screen: its label, and whether it is in use.
    fn chip(s: &Session, ui: &Ui) -> (String, bool) {
        match view(s, ui, "Maia", T) {
            View::Clock(v) => (v.custom.label, v.custom.selected),
            other => panic!("not the clock: {other:?}"),
        }
    }

    /// A game's: set, used, kept, and there again the next time.
    #[test]
    fn a_game_of_ones_own() {
        let (mut s, mut ui) = clock(0);
        assert_eq!(chip(&s, &ui), (text::custom(EN), false));
        ui.apply(&mut s, Command::OpenCustom, T);
        // From the clock chosen, 15+10.
        assert_eq!(shown(&s, &ui).headline, "15+10");
        for _ in 0..10 {
            ui.apply(&mut s, Command::CustomUp, T);
        }
        ui.apply(&mut s, Command::CustomField(1), T);
        ui.apply(&mut s, Command::CustomDown, T);
        let v = shown(&s, &ui);
        assert_eq!((v.headline.as_str(), v.value.as_str()), ("25+9", "9"));
        assert_eq!(v.words, text::custom_game(EN, 25, 9));
        assert_eq!(
            (v.save, v.unit),
            (text::custom_use(EN, "25+9"), text::unit_seconds(EN))
        );
        assert!(v.choices[1].selected && v.commands.len() == 3);
        let applied = ui.apply(&mut s, Command::UseCustom, T);
        assert!(applied.preferences_changed, "kept at once");
        let View::NewGame(v) = view(&s, &ui, "Maia", T) else {
            panic!("New game")
        };
        assert_eq!(v.time_control, "25+9");
        ui.apply(&mut s, Command::OpenClock, T);
        assert_eq!(chip(&s, &ui), ("25+9".into(), true));
        ui.apply(&mut s, Command::PickClock(9), T);
        ui.apply(&mut s, Command::OpenClock, T);
        assert_eq!(chip(&s, &ui), ("25+9".into(), false));
        ui.apply(&mut s, Command::OpenCustom, T);
        assert_eq!(shown(&s, &ui).headline, "25+9");
        ui.apply(&mut s, Command::CloseCustom, T);
        assert!(matches!(view(&s, &ui, "Maia", T), View::Clock(_)));
        ui.apply(&mut s, Command::CloseClock, T);
        ui.apply(&mut s, Command::CloseNewGame, T);
        let kept = ui.preferences().custom_times;
        assert_eq!(kept[0].map(|c| c.text()), Some("25+9".into()));
        assert_eq!(ui.preferences().cadence.text(), "15+10", "not started");
    }

    #[test]
    fn black_can_have_a_shorter_first_period_and_rejoin_white() {
        for (mode, field, odds, linked) in [
            (0, 2, "15:14+10", "15+10"),
            (1, 4, "40/75:70/15+30", "40/75/15+30"),
        ] {
            let (mut s, mut ui) = clock(mode);
            for command in [
                Command::OpenCustom,
                Command::CustomField(field),
                Command::CustomDown,
                Command::UseCustom,
            ] {
                ui.apply(&mut s, command, T);
            }
            assert_eq!(
                ui.preferences().custom_times[mode]
                    .map(|c| c.text())
                    .as_deref(),
                Some(odds)
            );
            let View::NewGame(v) = view(&s, &ui, "Maia", T) else {
                panic!("game setup")
            };
            assert_eq!(v.time_control, odds);
            for command in [
                Command::OpenClock,
                Command::OpenCustom,
                Command::CustomField(field),
                Command::CustomUp,
                Command::UseCustom,
            ] {
                ui.apply(&mut s, command, T);
            }
            assert_eq!(
                ui.preferences().custom_times[mode]
                    .map(|c| c.text())
                    .as_deref(),
                Some(linked)
            );
        }
    }

    #[test]
    fn the_other_modes() {
        let (mut s, mut ui) = clock(1);
        ui.apply(&mut s, Command::OpenCustom, T);
        ui.apply(&mut s, Command::CustomField(1), T);
        ui.apply(&mut s, Command::CustomUp, T);
        let v = shown(&s, &ui);
        assert_eq!((v.headline.as_str(), v.choices.len()), ("40/80+15", 5));
        assert_eq!(v.words, text::custom_tournament(EN, 40, 80, 15, 30));

        let (mut s, mut ui) = clock(2);
        ui.apply(&mut s, Command::OpenCustom, T);
        assert_eq!(shown(&s, &ui).headline, "~20 s");
        ui.apply(&mut s, Command::CustomAverage(false), T);
        ui.apply(&mut s, Command::CustomUp, T);
        let v = shown(&s, &ui);
        assert_eq!((v.headline.as_str(), v.choices[0].selected), ("21 s", true));
        ui.apply(&mut s, Command::CustomAverage(true), T);
        ui.apply(&mut s, Command::UseCustom, T);
        ui.apply(&mut s, Command::Start, T);
        assert_eq!(s.settings().cadence.text(), "~21s");

        for (mode, headline, up) in [(3, "8", "9"), (4, "1000", "2000")] {
            let (mut s, mut ui) = clock(mode);
            ui.apply(&mut s, Command::OpenCustom, T);
            let v = shown(&s, &ui);
            assert_eq!((v.headline.as_str(), v.choices.len()), (headline, 0));
            ui.apply(&mut s, Command::CustomUp, T);
            assert_eq!(shown(&s, &ui).headline, up);
        }
    }
}
