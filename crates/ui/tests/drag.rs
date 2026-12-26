//! A finger that stays down while its own touch changes the screen.

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;

use femtochess_ui::platform::{self, Rgb565Pixel, SoftwarePlatform};
use femtochess_ui::{DeviceWindow, HEIGHT, Screen, WIDTH, touch};
use femtochess_ui_model::{Command, Language, View, samples};
use slint::{ComponentHandle as _, LogicalPosition};

/// New game's slider: a drag sets one Elo after another, each drawn before the next.
#[test]
fn a_drag_goes_on_while_the_screen_changes() -> Result<(), Box<dyn Error>> {
    SoftwarePlatform::install()?;
    let window = DeviceWindow::new()?;
    platform::set_size(window.window(), WIDTH, HEIGHT);
    window.show()?;
    let given: Rc<RefCell<Vec<Command>>> = Rc::default();
    let received = Rc::clone(&given);
    let screen = Screen::new(window, move |command| received.borrow_mut().push(command));
    let mut frame = vec![Rgb565Pixel::default(); (WIDTH * HEIGHT) as usize];

    let new_game = samples::views(Language::En).find(|(name, _)| *name == "new-game");
    let Some((_, View::NewGame(mut view))) = new_game else {
        return Err("no New game".into());
    };
    let mut finger = None;
    let mut elos = Vec::new();
    for x in [200.0, 240.0, 280.0, 320.0] {
        screen.show(View::NewGame(view.clone()));
        platform::render(screen.window().window(), &mut frame).ok_or("not drawn")?;
        let there = Some(LogicalPosition::new(x, 276.0));
        for event in touch::transitions(finger, there) {
            screen.window().window().dispatch_event(event);
        }
        finger = there;
        for command in given.borrow_mut().drain(..) {
            let Command::SetElo(elo) = command else {
                return Err(format!("{command:?}, not an Elo").into());
            };
            elos.push(elo);
            view.elo = elo.to_string();
            view.elo_fraction = x / 480.0;
        }
    }
    // The finger put down sets nothing: it is lifted, or it moves.
    assert_eq!(elos.len(), 3, "{elos:?}");
    assert!(elos.is_sorted_by(|a, b| a < b), "{elos:?}");
    Ok(())
}
