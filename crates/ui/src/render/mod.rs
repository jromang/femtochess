//! Draws a `View` on the device's window: each view becomes its screen's data (`ui/screens/`),
//! which the window is given with the screen to show. Presentation only: no game logic here.

mod board;
mod home;
mod online;
mod play;
mod qr;
mod settings;
mod study;
mod voice;

use std::rc::Rc;

use femtochess_ui_model::{
    Action, Choice, Command, RowSide, TrainingChoice, View, VintageItem, VintageRow, VintageScreen,
};
use slint::{Model as _, ModelRc, SharedString, VecModel};

use crate::{
    ActionData, ChoiceData, ChoiceRowData, DeviceWindow, ItemData, ItemKind, RowEnd, ScreenId,
};

pub(crate) fn show(d: &DeviceWindow, view: &View) {
    let screen = match view {
        View::Panel(v) => fill(v, |data| d.set_panel(data), ScreenId::Panel),
        View::Home(v) => fill(v, |data| d.set_home(data), ScreenId::Home),
        View::SetUp(v) => fill(v, |data| d.set_set_up(data), ScreenId::SetUpPieces),
        View::Rest(v) => fill(v, |data| d.set_rest(data), ScreenId::Rest),
        View::Game(v) => {
            play::show_game(d, v);
            ScreenId::Game
        }
        View::EngineMove(v) => fill(v, |data| d.set_engine_move(data), ScreenId::EngineMove),
        View::FixBoard(v) => fill(v, |data| d.set_fix_board(data), ScreenId::FixBoard),
        View::Interrupted(v) => fill(v, |data| d.set_interrupted(data), ScreenId::Interrupted),
        View::NewGame(v) => fill(v, |data| d.set_new_game(data), ScreenId::NewGame),
        View::Clock(v) => fill(v, |data| d.set_clock(data), ScreenId::Clock),
        View::Custom(v) => fill(v, |data| d.set_set_value(data), ScreenId::SetValue),
        View::SetTime(v) => fill(v, |data| d.set_set_value(data), ScreenId::SetValue),
        View::Vintage(v) => match v.screen {
            VintageScreen::Tabs => fill(v, |data| d.set_vintage_tabs(data), ScreenId::VintageTabs),
            VintageScreen::Maker => {
                fill(v, |data| d.set_vintage_maker(data), ScreenId::VintageMaker)
            }
            VintageScreen::Versions => fill(
                v,
                |data| d.set_vintage_versions(data),
                ScreenId::VintageVersions,
            ),
        },
        View::Setup(v) => fill(
            v,
            |data| d.set_position_setup(data),
            ScreenId::PositionSetup,
        ),
        View::PhoneApp(v) => fill(v, |data| d.set_phone_app(data), ScreenId::PhoneApp),
        View::Lichess(v) => fill(v, |data| d.set_lichess(data), ScreenId::Lichess),
        View::Lobby(v) => fill(v, |data| d.set_lobby(data), ScreenId::Lobby),
        View::Ai(v) => fill(v, |data| d.set_ai(data), ScreenId::Ai),
        View::Seeking(v) => fill(v, |data| d.set_seeking(data), ScreenId::Seeking),
        View::Challenge(v) => fill(v, |data| d.set_challenge(data), ScreenId::Challenge),
        View::Analysis(v) => {
            study::show_analysis(d, v);
            ScreenId::Analysis
        }
        View::Tutor(v) => fill(v, |data| d.set_tutor(data), ScreenId::Tutor),
        View::Games(v) => fill(v, |data| d.set_games(data), ScreenId::Games),
        View::Replay(v) => fill(v.as_ref(), |data| d.set_replay(data), ScreenId::Replay),
        View::Training(v) => fill(v, |data| d.set_training(data), ScreenId::Training),
        View::Settings(v) => fill(v, |data| d.set_settings(data), ScreenId::Settings),
        View::ProfileName(v) => fill(v, |data| d.set_profile_name(data), ScreenId::ProfileName),
        View::Sound(v) => fill(v, |data| d.set_sound(data), ScreenId::Sound),
        View::Books(v) => fill(v, |data| d.set_books(data), ScreenId::Books),
        View::Wifi(v) => fill(v, |data| d.set_wifi(data), ScreenId::Wifi),
        View::Updates(v) => {
            settings::show_updates(d, v);
            ScreenId::Updates
        }
        View::TimeZones(v) => fill(v, |data| d.set_time_zones(data), ScreenId::TimeZones),
        View::Rating(v) => fill(v, |data| d.set_rating(data), ScreenId::Rating),
        View::Sayings(v) => fill(v, |data| d.set_sayings(data), ScreenId::Sayings),
        View::Voice(v) => {
            voice::show(d, v);
            ScreenId::Voice
        }
    };
    d.set_screen(screen);
}

/// Gives a screen its data, made from its view; the screen to show.
fn fill<'a, V, D: From<&'a V>>(view: &'a V, set: impl Fn(D), screen: ScreenId) -> ScreenId {
    set(D::from(view));
    screen
}

/// The rows of a Slint list, each made from one of `items`.
fn list<T, U: Clone + 'static>(items: &[T], row: impl Fn(&T) -> U) -> ModelRc<U> {
    let rows: Vec<U> = items.iter().map(row).collect();
    ModelRc::from(Rc::new(VecModel::from(rows)))
}

/// `new`, or the list already `shown` when it says the same. Two lists are never equal for Slint,
/// which draws a new one again: a screen that changes every second keeps those that did not.
fn kept<T: Clone + PartialEq + 'static>(shown: &ModelRc<T>, new: ModelRc<T>) -> ModelRc<T> {
    if shown.iter().eq(new.iter()) {
        shown.clone()
    } else {
        new
    }
}

/// A place in a list, as Slint counts.
fn count(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

fn choice(c: &Choice) -> ChoiceData {
    ChoiceData {
        label: c.label.as_str().into(),
        selected: c.selected,
        enabled: c.enabled,
    }
}

fn choices(options: &[Choice]) -> ModelRc<ChoiceData> {
    list(options, choice)
}

fn choice_row(label: &str, options: &[Choice]) -> ChoiceRowData {
    ChoiceRowData {
        label: label.into(),
        options: choices(options),
    }
}

impl From<&TrainingChoice> for ChoiceRowData {
    fn from(row: &TrainingChoice) -> ChoiceRowData {
        choice_row(&row.label, &row.options)
    }
}

/// A bar's buttons, `main` the place of the one in blue.
fn actions(actions: &[Action], main: Option<usize>) -> ModelRc<ActionData> {
    let buttons = actions.iter().enumerate().map(|(i, action)| ActionData {
        label: action.label.as_str().into(),
        main: main == Some(i),
        grave: action.command == Command::SureOfIt,
    });
    ModelRc::from(Rc::new(VecModel::from_iter(buttons)))
}

/// The same, of buttons that are known by their places alone.
fn labels<'a>(labels: impl Iterator<Item = &'a str>, main: Option<usize>) -> ModelRc<ActionData> {
    let buttons = labels.enumerate().map(|(i, label)| ActionData {
        label: label.into(),
        main: main == Some(i),
        grave: false,
    });
    ModelRc::from(Rc::new(VecModel::from_iter(buttons)))
}

/// The name of the tab chosen.
fn chosen(tabs: &[Choice]) -> &str {
    tabs.iter()
        .find(|tab| tab.selected)
        .map_or("", |tab| tab.label.as_str())
}

/// A machine of the vintage picker, New game's card, a game, a city.
impl From<&VintageRow> for ItemData {
    fn from(row: &VintageRow) -> ItemData {
        let (end, versions) = match row.side {
            RowSide::None => (RowEnd::None, None),
            RowSide::Star { on: false, .. } => (RowEnd::StarOff, None),
            RowSide::Star { on: true, .. } => (RowEnd::StarOn, None),
            RowSide::Chosen => (RowEnd::Chosen, None),
            RowSide::Versions(n) => (RowEnd::Versions, Some(n)),
            RowSide::More => (RowEnd::More, None),
        };
        ItemData {
            kind: ItemKind::Row,
            name: row.name.as_str().into(),
            detail: row.detail.as_str().into(),
            elo: row.elo.as_str().into(),
            end,
            count: versions.map_or_else(SharedString::new, |n| n.to_string().into()),
            selected: row.selected,
            missing: row.missing,
        }
    }
}

/// A list's rows, headings and paragraphs.
fn items(items: &[VintageItem]) -> ModelRc<ItemData> {
    let text = |kind, text: &str| ItemData {
        kind,
        name: text.into(),
        ..ItemData::default()
    };
    list(items, |item| match item {
        VintageItem::Row(row) => row.into(),
        VintageItem::Heading(heading) => text(ItemKind::Heading, heading),
        VintageItem::Note(note) => text(ItemKind::Note, note),
    })
}
