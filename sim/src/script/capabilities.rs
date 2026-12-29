//! `--capabilities-demo DIR`: the screens that follow what the device has, with what
//! `--without` and `--failed` take away: the first screen (Home, its tiles greyed with the reason,
//! its card saying why there is no board), New game (its way to Lichess), the settings list,
//! scrolled to its end. The desktop packages are tried with it (`tools/desktop/package.py`).

use std::time::Duration;

use femtochess_ui::{HomeTouches, NewGameTouches, ScreenId, SettingsTouches};
use femtochess_ui_model::{Command, RowKind, View};
use slint::platform::WindowEvent;
use slint::{ComponentHandle, LogicalPosition};

use super::{Picture, Step};

const SETTLED: Duration = Duration::from_millis(400);

pub(super) const BATTERY: [Step; 4] = [
    STEPS[0],
    STEPS[1],
    Step {
        then: |stage| {
            if let View::Settings(list) = stage.app.view()
                && let Some(index) = list
                    .rows
                    .iter()
                    .position(|row| row.command == Command::OpenBattery)
            {
                stage.touch(move |d| d.global::<SettingsTouches>().invoke_pick_row(index as i32));
            }
        },
        ..STEPS[2]
    },
    Step {
        when: |stage| {
            matches!(stage.app.view(), View::Settings(page)
            if page.rows.first().is_some_and(|row| row.kind == RowKind::Reading))
        },
        picture: Picture::Device("battery"),
        ..STEPS[3]
    },
];

pub(super) const STEPS: [Step; 4] = [
    // The board read, or found missing.
    Step {
        after: Duration::from_millis(1500),
        when: |stage| stage.shows(ScreenId::Home),
        picture: Picture::Device("start"),
        then: |stage| stage.touch(|d| d.global::<HomeTouches>().invoke_play()),
    },
    Step {
        after: SETTLED,
        when: |stage| stage.shows(ScreenId::NewGame),
        picture: Picture::Device("new-game"),
        then: |stage| stage.touch(|d| d.global::<NewGameTouches>().invoke_open_settings()),
    },
    Step {
        after: SETTLED,
        when: |stage| stage.shows(ScreenId::Settings),
        picture: Picture::Device("settings"),
        then: |stage| {
            stage.touch(|d| {
                d.window().dispatch_event(WindowEvent::PointerScrolled {
                    position: LogicalPosition::new(240.0, 280.0),
                    delta_x: 0.0,
                    delta_y: -800.0,
                });
            });
        },
    },
    Step {
        after: SETTLED,
        when: |stage| stage.shows(ScreenId::Settings),
        picture: Picture::Device("settings-end"),
        then: |_| {},
    },
];
