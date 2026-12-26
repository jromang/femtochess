//! The device's window with the view it shows: a `View` drawn on it when it changes, and its
//! touches turned into the model's commands. The same on every board and in the simulator.

use std::cell::RefCell;
use std::rc::Rc;

use femtochess_ui_model::{Command, View};

use crate::{DeviceWindow, render, touches};

/// The device's window and the view on it.
pub struct Screen {
    window: DeviceWindow,
    shown: Rc<RefCell<Option<View>>>,
}

impl std::fmt::Debug for Screen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Screen")
            .field("shown", &self.shown)
            .finish_non_exhaustive()
    }
}

impl Screen {
    /// The window, whose touches become commands for `run`. Some buttons do what the view on
    /// the screen says (a settings row, a game's action): they are read from the view shown.
    pub fn new(window: DeviceWindow, run: impl Fn(Command) + 'static) -> Screen {
        let shown = Rc::new(RefCell::new(None));
        touches::connect(&window, &shown, Rc::new(run));
        Screen { window, shown }
    }

    /// The window, for the platform (its size, its drawing) and for scripted touches.
    pub fn window(&self) -> &DeviceWindow {
        &self.window
    }

    /// Draws `view`, when it is not the one on the screen already.
    pub fn show(&self, view: View) {
        if self.shown.borrow().as_ref() == Some(&view) {
            return;
        }
        render::show(&self.window, &view);
        *self.shown.borrow_mut() = Some(view);
    }
}
