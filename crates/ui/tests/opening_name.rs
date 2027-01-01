//! The opening can change while the player is still on the same screen. Advance Slint's clock
//! explicitly, including a late frame as on a busy board.

use std::cell::Cell;
use std::error::Error;
use std::rc::Rc;
use std::time::Duration;

use femtochess_ui::platform::{RepaintBufferType, Rgb565Pixel, set_size};
use femtochess_ui::{DeviceWindow, HEIGHT, Screen, WIDTH};
use femtochess_ui_model::{Language, View, samples};
use slint::platform::software_renderer::MinimalSoftwareWindow;
use slint::platform::{Platform, WindowAdapter, set_platform, update_timers_and_animations};
use slint::{ComponentHandle as _, PlatformError};

struct Display {
    time: Rc<Cell<Duration>>,
    window: Rc<MinimalSoftwareWindow>,
}

impl Platform for Display {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.window.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.time.get()
    }
}

#[test]
fn only_an_overflowing_name_moves_and_each_name_starts_at_the_left() -> Result<(), Box<dyn Error>> {
    let time = Rc::new(Cell::new(Duration::ZERO));
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    set_platform(Box::new(Display {
        time: time.clone(),
        window: window.clone(),
    }))?;
    let device = DeviceWindow::new()?;
    set_size(device.window(), WIDTH, HEIGHT);
    device.show()?;
    let screen = Screen::new(device, |_| {});
    let mut frame = vec![Rgb565Pixel::default(); (WIDTH * HEIGHT) as usize];
    let mut draw = |ms| {
        time.set(Duration::from_millis(ms));
        update_timers_and_animations();
        window.draw_if_needed(|renderer| {
            renderer.render(&mut frame, WIDTH as usize);
        });
        frame.clone()
    };
    let sample = samples::Table::sample("opening-named", Language::Fr).ok_or("missing sample")?;
    let View::Replay(mut view) = sample.view() else {
        return Err("expected replay".into());
    };
    let short = view.opening.clone().ok_or("expected an opening")?;
    screen.show(View::Replay(view.clone()));
    let still = draw(0);
    assert_eq!(still, draw(3000));

    let long = short.repeat(4);
    view.opening = Some(long.clone());
    screen.show(View::Replay(view.clone()));
    let start = draw(3100);
    assert_ne!(start, still);
    assert_eq!(start, draw(4200));
    let moving = draw(5300);
    let changed = start
        .iter()
        .zip(&moving)
        .enumerate()
        .filter_map(|(i, (a, b))| (a != b).then_some(i))
        .collect::<Vec<_>>();
    assert!(!changed.is_empty());
    for pixel in changed {
        assert!((76..464).contains(&(pixel % WIDTH as usize)));
        assert!((40..72).contains(&(pixel / WIDTH as usize)));
    }
    view.opening = Some(format!("{long} {short}"));
    screen.show(View::Replay(view.clone()));
    assert_eq!(start, draw(5400));
    assert_eq!(start, draw(6400));
    view.opening = Some(short);
    screen.show(View::Replay(view));
    assert_eq!(still, draw(7000));
    assert_eq!(still, draw(9700));
    Ok(())
}
