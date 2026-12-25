//! Away from a game: the analysis, the tutor's verdict, the recorded games, the trainings.

use femtochess_ui_model::{Command, View};
use slint::ComponentHandle as _;

use super::{Touches, action, row};
use crate::{
    AnalysisTouches, DeviceWindow, GamesTouches, ReplayTouches, TrainingTouches, TutorTouches,
};

pub(super) fn connect(d: &DeviceWindow, touches: &Touches) {
    let analysis = d.global::<AnalysisTouches>();
    analysis.on_pick_action(touches.pick_as_shown(|view, i| match view {
        View::Analysis(v) => action(&v.actions, i),
        _ => None,
    }));

    let tutor = d.global::<TutorTouches>();
    tutor.on_pick_action(touches.pick_as_shown(|view, i| match view {
        View::Tutor(v) => action(&v.actions, i),
        _ => None,
    }));

    let games = d.global::<GamesTouches>();
    games.on_back(touches.as_shown(back));
    games.on_pick_tab(touches.pick_as_shown(|view, i| match view {
        View::Games(v) => v.tab_commands.get(i).copied(),
        _ => None,
    }));
    games.on_pick_row(touches.pick_as_shown(|view, i| match view {
        View::Games(v) => row(&v.items, i),
        _ => None,
    }));

    let replay = d.global::<ReplayTouches>();
    replay.on_back(touches.as_shown(back));
    replay.on_step(touches.value(|forward| {
        if forward {
            Command::StepForward
        } else {
            Command::StepBack
        }
    }));
    replay.on_pick_action(touches.pick_as_shown(|view, i| match view {
        View::Replay(v) => action(&v.actions, i),
        _ => None,
    }));

    training(d, touches);
}

/// A training's first screen: the puzzles', the openings'.
fn training(d: &DeviceWindow, touches: &Touches) {
    let training = d.global::<TrainingTouches>();
    training.on_back(touches.as_shown(back));
    training.on_choose(touches.as_shown(|view| match view {
        View::Training(v) => Some(v.choose),
        _ => None,
    }));
    training.on_pick_first(touches.pick_as_shown(|view, i| match view {
        View::Training(v) => v.choices[0].commands.get(i).copied(),
        _ => None,
    }));
    training.on_pick_second(touches.pick_as_shown(|view, i| match view {
        View::Training(v) => v.choices[1].commands.get(i).copied(),
        _ => None,
    }));
    training.on_start(touches.as_shown(|view| match view {
        View::Training(v) => Some(v.begin),
        _ => None,
    }));
}

/// Back: where the view says.
fn back(view: &View) -> Option<Command> {
    match view {
        View::Games(v) => Some(v.back),
        View::Replay(v) => Some(v.back),
        View::Training(v) => Some(v.back),
        _ => None,
    }
}
