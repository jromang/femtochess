//! The application on its window: what it draws there, a finger on it.

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;
use std::time::Duration;

use femtochess_core::board::Orientation;
use femtochess_core::eboard::{BoardEvent, Lost};
use femtochess_core::preferences::{Preferences, TimeFormat};
use femtochess_core::shakmaty::Board;
use femtochess_platform::{BoardKind, Uptime, WallClock};
use femtochess_ui::slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use femtochess_ui::slint::platform::{
    self, Platform, PointerEventButton, WindowAdapter, WindowEvent,
};
use femtochess_ui::slint::{ComponentHandle, LogicalPosition, PhysicalSize, PlatformError};
use femtochess_ui::{DeviceWindow, HEIGHT, Screen, WIDTH};
use femtochess_ui_model::{Command, LinkStatus, View, text};

use crate::support::{Card, DEC_15_2330, Device, Setup, TestClock, Time};

/// Slint in memory, its timers on the device's time.
struct InMemory(Time);

impl Platform for InMemory {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }

    fn duration_since_start(&self) -> Duration {
        self.0.elapsed()
    }
}

/// A device and its window.
struct Shown {
    device: Device,
    screen: Screen,
    touched: Rc<RefCell<Vec<Command>>>,
}

impl Shown {
    fn new(device: Device) -> Shown {
        platform::set_platform(Box::new(InMemory(device.time.clone())))
            .expect("one platform a thread");
        let window = DeviceWindow::new().expect("a window");
        window.window().set_size(PhysicalSize::new(WIDTH, HEIGHT));
        window.show().expect("shown");
        let touched = Rc::<RefCell<Vec<Command>>>::default();
        let received = touched.clone();
        let screen = Screen::new(window, move |command| received.borrow_mut().push(command));
        let mut shown = Shown {
            device,
            screen,
            touched,
        };
        shown.tick();
        shown
    }

    /// A tick, as a host's loop does it: Slint's timers, the touches, the application, its screen.
    fn tick(&mut self) {
        self.device.tick();
        platform::update_timers_and_animations();
        for command in self.touched.take() {
            self.device.touch(command);
        }
        self.device.draw(&self.screen);
    }

    fn wait_for_rest(&mut self) {
        self.device.time.pass(Duration::from_secs(120));
        self.tick();
        assert!(self.device.ui().resting());
    }

    /// A finger put down on the screen, or lifted from it.
    fn finger(&mut self, down: bool, x: f32, y: f32) {
        let position = LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        self.screen.window().window().dispatch_event(if down {
            WindowEvent::PointerPressed { position, button }
        } else {
            WindowEvent::PointerReleased { position, button }
        });
        self.tick();
    }
}

/// Both halves of a blink, including the pixels around the time.
fn blink(shown: &Shown) -> Result<Vec<usize>, PlatformError> {
    let window = shown.screen.window().window();
    platform::update_timers_and_animations();
    let first = window.take_snapshot()?;
    let half = Duration::from_millis(500);
    shown.device.time.pass(half);
    platform::update_timers_and_animations();
    let second = window.take_snapshot()?;
    shown.device.time.pass(half);
    platform::update_timers_and_animations();
    let restored = window.take_snapshot()?;
    let changed = first
        .as_slice()
        .iter()
        .zip(restored.as_slice())
        .position(|(a, b)| a != b);
    assert_eq!(
        changed, None,
        "first pixel still changed after a full blink"
    );

    // The timer keeps its phase when Home gives way to the clock at rest.
    let ground = first.as_slice()[0];
    let mut dots = Vec::new();
    for (i, (&a, &b)) in first.as_slice().iter().zip(second.as_slice()).enumerate() {
        if a != b {
            assert!(a == ground || b == ground, "a digit moved at pixel {i}");
            dots.push(i);
        }
    }
    Ok(dots)
}

fn local_clocks(format: TimeFormat) -> Result<(), Box<dyn Error>> {
    let card = Card::new(format.name());
    card.prefer(&Preferences {
        time_format: format,
        ..Preferences::default()
    });
    let mut setup = Setup::on(&card);
    // One digit for the hour in the 12-hour format, two in the 24-hour format.
    let mut time = DEC_15_2330 + 3600;
    setup.clock = TestClock::at(Some(time));
    let mut clock = setup.clock.clone();
    let mut shown = Shown::new(setup.start());
    for resting in [false, true] {
        if resting {
            shown.wait_for_rest();
        }
        let dots = blink(&shown)?;
        // The colon occupies two separate bands of rows.
        let bands = dots.chunk_by(|a, b| b / WIDTH as usize <= a / WIDTH as usize + 1);
        assert_eq!(bands.count(), 2);
        time += 60;
        clock.set(time)?;
        shown.tick();
        assert_eq!(blink(&shown)?, dots);
    }
    shown.device.time.pass(Duration::from_secs(600));
    shown.tick();
    assert!(shown.device.ui().screen_off());
    assert!(blink(&shown)?.is_empty());
    assert!(platform::duration_until_next_timer_update().is_none());
    Ok(())
}

#[test]
fn local_clocks_in_twelve_hours() -> Result<(), Box<dyn Error>> {
    local_clocks(TimeFormat::H12)
}

#[test]
fn local_clocks_in_twenty_four_hours() -> Result<(), Box<dyn Error>> {
    local_clocks(TimeFormat::H24)
}

#[test]
fn unset_clocks_stay_still() -> Result<(), PlatformError> {
    let card = Card::new("unset-clocks");
    let mut setup = Setup::on(&card);
    setup.clock = TestClock::at(None);
    let mut shown = Shown::new(setup.start());
    assert!(blink(&shown)?.is_empty());
    shown.wait_for_rest();
    assert!(blink(&shown)?.is_empty());
    Ok(())
}

#[test]
fn time_settings_and_game_clocks_stay_still() -> Result<(), PlatformError> {
    let card = Card::new("steady-clocks");
    let mut shown = Shown::new(Setup::on(&card).play());
    shown.device.touch(Command::OpenSettings);
    shown.device.touch(Command::OpenDateTime);
    shown.tick();
    assert!(matches!(shown.device.view(), View::Settings(_)));
    assert!(blink(&shown)?.is_empty());
    shown.device.touch(Command::CloseSettings);
    shown.device.touch(Command::CloseSettings);
    shown.device.touch(Command::OpenNewGame);
    shown.device.touch(Command::Start);
    shown.tick();
    assert!(matches!(shown.device.view(), View::Game(_)));
    assert!(blink(&shown)?.is_empty());
    Ok(())
}

#[test]
fn the_set_up_screen_says_why_there_is_no_board() {
    let card = Card::new("link");
    let mut shown = Shown::new(Setup::on(&card).start());
    shown.device.touch(Command::SetUpPieces);
    for why in [
        Lost::Unanswered(vec![BoardKind::Certabo, BoardKind::ChessLink]),
        Lost::NotSupported(BoardKind::Unidentified),
        Lost::Failed("input/output error".into()),
        Lost::Unplugged,
    ] {
        shown.device.send(BoardEvent::Disconnected(why.clone()));
        shown.tick();
        let language = shown.device.ui().language();
        let said = text::link_status(language, &LinkStatus::Lost(why.clone()));
        assert!(!said.is_empty());
        let device = shown.screen.window();
        assert_eq!(device.get_link_status(), said, "{why:?}");
    }
    shown.device.send(BoardEvent::Connected {
        trademark: "Chessnut Air".into(),
    });
    shown.tick();
    let said = shown.screen.window().get_link_status();
    assert!(said.contains("Chessnut Air"), "{said}");
}

/// The next move's arrow, held: the moves follow one another until it is let go, which adds none;
/// touched, one move.
#[test]
fn a_recorded_game_goes_on_while_its_arrow_is_held() {
    /// The arrow's place on the screen.
    const NEXT: (f32, f32) = (120.0, 416.0);
    let card = Card::new("arrow");
    card.write(
        "games/2026-12-23-101500.pgn",
        "1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. O-O Be7 6. Re1 b5 7. Bb3 d6 *\n",
    );
    let mut shown = Shown::new(Setup::on(&card).start());
    shown
        .device
        .show_from(&Board::new(), Orientation::WhiteBottom);
    shown.device.touch(Command::OpenGames);
    shown.device.touch(Command::PickGame(0));
    shown.tick();
    let step = |shown: &Shown| match shown.device.view() {
        View::Replay(replay) => replay.caption,
        other => panic!("the game: {other:?}"),
    };
    let start = step(&shown);
    shown.finger(true, NEXT.0, NEXT.1);
    assert_eq!(step(&shown), start, "not yet");
    let mut seen = vec![start];
    for _ in 0..30 {
        shown.tick();
        if seen.last() != Some(&step(&shown)) {
            seen.push(step(&shown));
        }
    }
    assert!(seen.len() > 3, "{seen:?}");
    shown.finger(false, NEXT.0, NEXT.1);
    let there = step(&shown);
    assert_eq!(seen.last(), Some(&there), "letting go adds none");
    for _ in 0..30 {
        shown.tick();
    }
    assert_eq!(step(&shown), there, "let go");

    shown.finger(true, NEXT.0, NEXT.1);
    shown.finger(false, NEXT.0, NEXT.1);
    let next = step(&shown);
    assert_ne!(next, there);
    for _ in 0..30 {
        shown.tick();
    }
    assert_eq!(step(&shown), next, "one touch, one move");
}
