//! FemtoChess on the desktop: the device's screen in a window, played on an emulated e-board
//! (a second window) or on a real board plugged into the PC: the e-board, a Certabo, a
//! Saitek OSA or a Millennium ChessLink on a serial port, a Chessnut on a USB HID device.
//!
//! The application is the boards' (`femtochess-app`); the simulator is one more board: the PC's
//! parts behind the platform's traits (`host`: folders for the SD card, the NVS and the secrets,
//! the sound card, BlueZ, serial ports and the emulated e-board), the windows, the command line
//! ([`Args`]) and the scripted runs (`script`).
//!
//! The updates (#58): the releases from `--update-base` (a test server; FemtoChess's by default),
//! signed by the release key, or by the test key too with `--update-test-key`. The firmware's
//! install is pretended: logged, and its version remembered for the next run
//! (`~/.local/share/femtochess/firmware-version`, which a simulator of another version ignores).

mod args;
mod battery;
#[cfg(target_os = "linux")]
mod ble;
mod board;
#[cfg(feature = "desktop-bundle")]
mod bundle;
mod chooser;
mod clock;
mod diagnostics;
mod eboard;
mod error;
mod host;
mod links;
mod localnet;
pub mod microphone;
mod net;
pub mod picture;
mod script;
mod secrets;
pub mod speaker;
mod storage;
mod store;
pub mod threads;
mod update;
mod wifi;

use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;
use std::rc::Rc;

use femtochess_app::App;
use femtochess_ui::platform::{self, SoftwarePlatform};
use femtochess_ui::{DeviceWindow, HEIGHT, WIDTH};
use femtochess_ui_model::Power;
use slint::ComponentHandle;

pub use args::Args;
pub use error::Error;

use board::{Board, Desk};
use script::{Script, Stage};

/// Runs the simulator as the command line says, until its window closes or its script ends.
pub fn run(args: &Args) -> Result<(), Error> {
    diagnostics::log_to_stderr();
    let script = Script::asked(args)?;
    let scripted = script.is_some();
    draw(scripted)?;
    let Some(board) = board(args, scripted)? else {
        return Ok(());
    };
    let card = host::Card::of(args, scripted)?;
    let window = DeviceWindow::new()?;
    if scripted {
        platform::set_size(window.window(), WIDTH, HEIGHT);
    }
    let desk = Desk::set(board, scripted)?;
    let config = host::config(args, scripted, &card, desk.link_status.clone());
    let parts = host::parts(args, scripted, card, desk.events, desk.requests)?;
    let app = Rc::new(RefCell::new(App::new(config, parts).map_err(Error::App)?));
    if let Some(state) = args.battery {
        app.borrow_mut().set_battery(state.into());
    }

    diagnostics::event("simulator ready");
    window.show()?;
    if let Some(eboard) = &desk.emulated {
        eboard.window.show()?;
    }
    until_closed(&app, &window, desk.emulated, script)?;
    let mut app = app.borrow_mut();
    app.close();
    diagnostics::event("simulator closed");
    // Restarted from the board (or for an update): the simulator starts again, with the same
    // arguments; never a scripted run.
    if !scripted && app.power() == Some(Power::Restart) {
        std::process::Command::new(std::env::current_exe()?)
            .args(std::env::args_os().skip(1))
            .spawn()?;
    }
    Ok(())
}

/// How Slint draws: without a window for the scripted runs, at scale 1 into RGB565, whose pictures
/// are then the board's pixels; else in windows, with the board's renderer.
fn draw(scripted: bool) -> Result<(), Error> {
    if scripted {
        SoftwarePlatform::install()?;
    } else if let Err(e) = slint::BackendSelector::new()
        .renderer_name("software".into())
        .select()
    {
        eprintln!("software renderer: {e}; drawing with the default one");
    }
    Ok(())
}

/// The board to play on: the command line's, or the one chosen in a first window (asked for, or
/// the desktop application started by a double click). None when that window is closed.
fn board(args: &Args, scripted: bool) -> Result<Option<Board>, Error> {
    let clicked = cfg!(any(windows, target_os = "macos")) && std::env::args_os().len() == 1;
    if !scripted && !args.names_a_board() && (args.chooser || clicked) {
        return Ok(chooser::choose(args.trace_board)?);
    }
    if !scripted && let Err(e) = diagnostics::start(args.trace_board) {
        eprintln!("Cannot start diagnostics: {e}");
    }
    Board::asked(args).map(Some)
}

/// The application's loop, a tick at a time: until its window closes, the device switches off or
/// the script ends.
fn until_closed(
    app: &Rc<RefCell<App>>,
    window: &DeviceWindow,
    emulated: Option<board::Emulated>,
    mut script: Option<Script>,
) -> Result<(), Error> {
    // The screen's touches become the model's commands.
    let screen = femtochess_app::screen(app, window.clone_strong());
    let failure = Rc::new(Cell::new(None));
    let failed = failure.clone();
    let app = app.clone();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        femtochess_app::TICK,
        move || {
            let mut app = app.borrow_mut();
            app.tick();
            if app.power_due().is_some() {
                quit();
            }
            app.draw(&screen);
            let Some(running) = script.as_mut() else {
                return;
            };
            let stage = Stage {
                app: &app,
                device: screen.window(),
                emulated: emulated.as_ref(),
            };
            if let ControlFlow::Break(end) = running.advance(&stage) {
                failed.set(end.err());
                script = None;
                quit();
            }
        },
    );
    slint::run_event_loop()?;
    failure.take().map_or(Ok(()), Err)
}

fn quit() {
    if let Err(e) = slint::quit_event_loop() {
        eprintln!("the windows do not close: {e}");
    }
}
