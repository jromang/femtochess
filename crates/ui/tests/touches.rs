//! What a touch does, all over every screen: the commands that taps give, and on how many places
//! of a grid each is found, compared with `tests/touches.txt`.
//!
//! A change meant to be: look at the difference with `target/touches.txt`, then write the file
//! again with `FEMTOCHESS_BLESS=1 cargo test -p femtochess-ui --test touches`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write as _;
use std::path::Path;
use std::rc::Rc;

use femtochess_ui::platform::{self, Rgb565Pixel, SoftwarePlatform};
use femtochess_ui::{DeviceWindow, HEIGHT, Screen, WIDTH, touch};
use femtochess_ui_model::{Command, Language, samples};
use slint::{ComponentHandle as _, LogicalPosition};

mod support;

/// The pixels between two taps: less than the smallest button.
const STEP: u16 = 24;

/// The middles of the grid's squares.
fn places() -> impl Iterator<Item = LogicalPosition> {
    let along = |size: u32| {
        (0..size)
            .step_by(usize::from(STEP))
            .filter_map(|at| u16::try_from(at).ok())
            .map(|at| f32::from(at + STEP / 2))
    };
    along(HEIGHT).flat_map(move |y| along(WIDTH).map(move |x| LogicalPosition::new(x, y)))
}

#[test]
fn every_touch_does_what_it_did() -> Result<(), Box<dyn Error>> {
    SoftwarePlatform::install()?;
    let window = DeviceWindow::new()?;
    platform::set_size(window.window(), WIDTH, HEIGHT);
    window.show()?;
    let given: Rc<RefCell<Vec<Command>>> = Rc::default();
    let received = Rc::clone(&given);
    let screen = Screen::new(window, move |command| received.borrow_mut().push(command));
    let mut frame = vec![Rgb565Pixel::default(); (WIDTH * HEIGHT) as usize];

    let mut found = String::new();
    let language = Language::En;
    for (name, view) in samples::views(language).chain(support::states(language)) {
        screen.show(view);
        let window = screen.window().window();
        platform::render(window, &mut frame).ok_or("not drawn")?;
        let mut commands: BTreeMap<String, usize> = BTreeMap::new();
        for place in places() {
            for event in touch::transitions(None, Some(place))
                .into_iter()
                .chain(touch::transitions(Some(place), None))
            {
                window.dispatch_event(event);
            }
            for command in given.borrow_mut().drain(..) {
                *commands.entry(format!("{command:?}")).or_default() += 1;
            }
        }
        writeln!(found, "{name}")?;
        for (command, places) in commands {
            writeln!(found, "    {command}: {places}")?;
        }
    }

    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let approved = folder.join("tests/touches.txt");
    if std::env::var_os("FEMTOCHESS_BLESS").is_some() {
        return Ok(std::fs::write(approved, found)?);
    }
    if std::fs::read_to_string(approved)? != found {
        let new = folder.join("../../target/touches.txt");
        std::fs::write(&new, found)?;
        return Err(format!("touches do otherwise, see {}", new.display()).into());
    }
    Ok(())
}
