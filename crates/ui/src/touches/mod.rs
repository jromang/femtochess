//! The window's touches, turned into the model's commands: each screen's own global
//! (`ui/screens/`) is connected here.

mod online;
mod play;
mod settings;
mod study;

use std::cell::RefCell;
use std::rc::Rc;

use femtochess_core::preferences::ColorChoice;
use femtochess_ui_model::{Action, Command, View, VintageItem};

use crate::DeviceWindow;

/// The colours offered, in the order of their buttons.
const COLORS: [ColorChoice; 3] = [ColorChoice::White, ColorChoice::Random, ColorChoice::Black];

/// Connects every screen: some buttons do what the view `shown` says.
pub(crate) fn connect(
    window: &DeviceWindow,
    shown: &Rc<RefCell<Option<View>>>,
    run: Rc<dyn Fn(Command)>,
) {
    let touches = Touches {
        shown: shown.clone(),
        run,
    };
    play::connect(window, &touches);
    online::connect(window, &touches);
    study::connect(window, &touches);
    settings::connect(window, &touches);
}

/// What a touch needs to become a command.
struct Touches {
    shown: Rc<RefCell<Option<View>>>,
    run: Rc<dyn Fn(Command)>,
}

impl Touches {
    /// A button that always does the same.
    fn on(&self, command: Command) -> impl Fn() + 'static {
        let run = self.run.clone();
        move || run(command)
    }

    /// A button of a row: its place says what it does, or nothing.
    fn pick(&self, command: fn(usize) -> Option<Command>) -> impl Fn(i32) + 'static {
        let run = self.run.clone();
        move |i| {
            if let Some(command) = index(i).and_then(command) {
                run(command);
            }
        }
    }

    /// A value, from the window.
    fn value<T: 'static>(&self, command: fn(T) -> Command) -> impl Fn(T) + 'static {
        let run = self.run.clone();
        move |value| run(command(value))
    }

    /// A button that does what the view on the screen says.
    fn as_shown(&self, command: fn(&View) -> Option<Command>) -> impl Fn() + 'static {
        let (run, shown) = (self.run.clone(), self.shown.clone());
        move || {
            // The command may change the view: it is read before.
            let command = shown.borrow().as_ref().and_then(command);
            if let Some(command) = command {
                run(command);
            }
        }
    }

    /// A button of a row that does what the view on the screen says.
    fn pick_as_shown(
        &self,
        command: fn(&View, usize) -> Option<Command>,
    ) -> impl Fn(i32) + 'static {
        let (run, shown) = (self.run.clone(), self.shown.clone());
        move |i| {
            let command = index(i).and_then(|i| {
                let view = shown.borrow();
                command(view.as_ref()?, i)
            });
            if let Some(command) = command {
                run(command);
            }
        }
    }
}

/// A button's place in its row, from the window.
fn index(i: i32) -> Option<usize> {
    usize::try_from(i).ok()
}

/// What a bar's button does.
fn action(actions: &[Action], i: usize) -> Option<Command> {
    actions.get(i).map(|action| action.command)
}

/// What a list's row does.
fn row(items: &[VintageItem], i: usize) -> Option<Command> {
    match items.get(i)? {
        VintageItem::Row(row) => Some(row.command),
        VintageItem::Heading(_) | VintageItem::Note(_) => None,
    }
}
