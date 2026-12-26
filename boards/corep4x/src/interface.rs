//! The interface's loop, on the application's thread: the touches given to the window, a turn of
//! the program that has the screen, the screen drawn when it changed. The application is such a
//! program (`start.rs`), and the voice recorder another (`recorder.rs`).

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use femtochess_ui::slint::Window;
use femtochess_ui::slint::platform::{WindowEvent, update_timers_and_animations};
use femtochess_ui_model::Power;

use crate::display::Display;
use crate::ffi::watchdog::Watchdog;

/// What has the screen.
pub(crate) trait Program {
    fn window(&self) -> &Window;

    /// A turn begins.
    fn begin(&mut self) {}

    /// A finger was on the screen since the last turn. The window has had its events.
    fn touched(&mut self) {}

    /// Does what is to be done now: what the board is to do of its power, at the program's end.
    fn turn(&mut self) -> Option<Power>;

    /// Has the window show the program's state.
    fn show(&mut self);

    /// The screen changed: drawn, and shown, in that time.
    fn drawn(&mut self, _took: Duration) {}

    /// The turn that began at `began` ends.
    fn end(&mut self, _began: Instant) {}

    /// How long to wait for the next turn, after one that took `spent`.
    fn rest(&self, spent: Duration) -> Duration;
}

/// The screen, and what is touched on it.
pub(crate) struct Interface<'a> {
    pub display: &'a mut Display,
    /// `None` without a touch panel.
    pub touches: Option<&'a Receiver<WindowEvent>>,
    /// Fed at each turn. `None` for a program whose turns take as long as they need.
    pub watchdog: Option<&'a Watchdog>,
}

impl Interface<'_> {
    /// Runs `program` until its end.
    pub(crate) fn run(self, program: &mut impl Program) -> Power {
        let mut touching = false;
        loop {
            let began = Instant::now();
            if let Some(watchdog) = self.watchdog {
                watchdog.feed();
            }
            program.begin();
            update_timers_and_animations();
            // The touches read since the last turn, outside any borrow of the program's state
            // (their callbacks borrow it).
            let mut active = touching;
            for event in self.touches.into_iter().flat_map(Receiver::try_iter) {
                touching = matches!(
                    event,
                    WindowEvent::PointerPressed { .. } | WindowEvent::PointerMoved { .. }
                );
                active |= touching;
                program.window().dispatch_event(event);
            }
            if active {
                program.touched();
            }
            if let Some(power) = program.turn() {
                return power;
            }
            program.show();
            if let Some(took) = self.display.refresh(program.window()) {
                program.drawn(took);
            }
            program.end(began);
            std::thread::sleep(program.rest(began.elapsed()));
        }
    }
}
