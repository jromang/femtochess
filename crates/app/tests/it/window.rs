//! The application on its window: what it draws there, a finger on it.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use femtochess_core::board::Orientation;
use femtochess_core::reader::{BoardEvent, Lost};
use femtochess_core::shakmaty::Board;
use femtochess_platform::{BoardKind, Uptime};
use femtochess_ui::slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use femtochess_ui::slint::platform::{
    self, Platform, PointerEventButton, WindowAdapter, WindowEvent,
};
use femtochess_ui::slint::{ComponentHandle, LogicalPosition, PhysicalSize, PlatformError};
use femtochess_ui::{DeviceWindow, HEIGHT, Screen, WIDTH};
use femtochess_ui_model::{Command, LinkStatus, View, text};

use crate::support::{Card, Device, Setup, Time};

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
