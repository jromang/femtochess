//! What the interface computes, twenty times a second and at a change: every screen's view, and the
//! drawing of the game's.

use std::cell::Cell;
use std::hint::black_box;

use anyhow::{Context as _, Result};
use femtochess_ui::platform::{
    self, RenderingRotation, RepaintBufferType, Rgb565Pixel, SoftwarePlatform,
};
use femtochess_ui::{DeviceWindow, HEIGHT, Screen, WIDTH};
use femtochess_ui_model::samples::{self, Table};
use femtochess_ui_model::{Language, View};
use slint::ComponentHandle as _;

use crate::{Case, Needs, Round};

thread_local! {
    static INSTALLED: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn cases() -> Vec<Case> {
    vec![
        Case::new("view/every screen", Needs::Nothing, || {
            let tables: Vec<Table> = samples::names()
                .into_iter()
                .filter_map(|name| Table::sample(name, Language::En))
                .collect();
            Ok(Box::new(move || {
                for table in &tables {
                    black_box(table.view());
                }
                Ok(())
            }))
        }),
        Case::new(&format!("draw/{CHANGES} screens"), Needs::Nothing, || {
            drawn(sample("game")?, sample("analysis")?)
        }),
        Case::new(
            &format!("draw/{CHANGES} seconds of the clock"),
            Needs::Nothing,
            || {
                let game = sample("game")?;
                let mut second = game.clone();
                if let View::Game(view) = &mut second {
                    view.you.clock = "15:36".into();
                }
                drawn(game, second)
            },
        ),
    ]
}

fn sample(name: &str) -> Result<View> {
    let found = samples::views(Language::En).find(|(sample, _)| *sample == name);
    Ok(found.with_context(|| format!("no sample {name}"))?.1)
}

/// The changes of a round: what Slint does for one differs by a tenth from run to run.
const CHANGES: usize = 50;

/// Shows one view, then the other, each drawn over the last as on the board.
fn drawn(one: View, other: View) -> Result<Round> {
    // Slint takes one a process, and the tests run both cases in theirs.
    if !INSTALLED.get() {
        SoftwarePlatform::install()?;
        INSTALLED.set(true);
    }
    let window = DeviceWindow::new()?;
    platform::set_size(window.window(), WIDTH, HEIGHT);
    window.show()?;
    let screen = Screen::new(window, |_| {});
    platform::set_frames(
        screen.window().window(),
        RepaintBufferType::ReusedBuffer,
        RenderingRotation::NoRotation,
    );
    let mut frame = vec![Rgb565Pixel::default(); (WIDTH * HEIGHT) as usize];
    Ok(Box::new(move || {
        for view in [&one, &other].into_iter().cycle().take(CHANGES) {
            screen.show(view.clone());
            black_box(platform::render_if_needed(
                screen.window().window(),
                &mut frame,
            ));
        }
        Ok(())
    }))
}
