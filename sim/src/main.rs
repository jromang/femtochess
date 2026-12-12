//! FemtoChess on the desktop: the device's screen in a window, played on an emulated e-board
//! (a second window) or on a real one plugged into a serial port.
//!
//! Usage: `femtochess-sim [--port /dev/ttyACM0 | --snapshots DIR] [--engine NAME] [--elo N]`

mod demo;
mod eboard;
mod links;
mod render;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use femtochess_core::reader::{self, BoardEvent};
use femtochess_core::session::{Effect, Session, Settings};
use femtochess_core::shakmaty::Color;
use femtochess_eboard_proto::BoardEmulator;
use femtochess_engines::Engine;
use femtochess_engines::provisional::Provisional;
use femtochess_engines::worker::{EngineWorker, Reply};
use femtochess_maia3::{Maia3, Model};
use femtochess_ui_model::{self as ui_model, Command, View};
use slint::ComponentHandle;

mod ui {
    //! The code generated from `ui/*.slint`.
    #![allow(clippy::unwrap_used)]
    slint::include_modules!();
}
use ui::*;

/// How often the session is fed and the screen redrawn.
const TICK: Duration = Duration::from_millis(50);
/// The provisional engine answers at once; make it look like it thinks.
const MIN_THINKING: Duration = Duration::from_millis(800);

struct App {
    session: Session,
    engine: EngineWorker,
    opponent: String,
    started: Instant,
    board_events: Receiver<BoardEvent>,
    replies: Receiver<Reply>,
    link_status: String,
    shown: Option<View>,
}

impl App {
    fn now(&self) -> Duration {
        self.started.elapsed()
    }

    fn run(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Search {
                    id,
                    position,
                    history,
                } => self.engine.search(id, position, history),
                Effect::CancelSearch => self.engine.cancel(),
            }
        }
    }

    fn command(&mut self, command: Command) {
        let now = self.now();
        let effects = ui_model::apply(&mut self.session, command, now);
        self.run(effects);
    }

    /// Feeds everything that arrived since the last tick, then lets time pass.
    fn tick(&mut self) {
        while let Ok(event) = self.board_events.try_recv() {
            match event {
                BoardEvent::Pieces(codes) => {
                    let effects = self.session.on_board(&codes, self.now());
                    self.run(effects);
                }
                BoardEvent::Connected { trademark } => {
                    self.link_status = format!("Board: {trademark}")
                }
                BoardEvent::Disconnected(why) => self.link_status = format!("Board lost: {why}"),
            }
        }
        while let Ok(reply) = self.replies.try_recv() {
            if let Some(result) = reply.result {
                let effects = self
                    .session
                    .on_engine_move(reply.id, result.best, self.now());
                self.run(effects);
            }
        }
        let effects = self.session.on_tick(self.now());
        self.run(effects);
    }

    /// Redraws the device window when the view changed.
    fn draw(&mut self, device: &DeviceWindow) {
        let view = ui_model::view(&self.session, &self.opponent, self.now());
        if self.shown.as_ref() != Some(&view) {
            render::show(device, &view);
            self.shown = Some(view);
        }
        device.set_link_status(self.link_status.as_str().into());
    }
}

/// Where the pieces come from, and whether to run the scripted demo.
enum Mode {
    Emulated,
    Serial(String),
    Snapshots(std::path::PathBuf),
}

struct Args {
    mode: Mode,
    /// `provisional`, a Maia-3 model name (`maia3-5m`, `maia3-23m`) or a weights file.
    engine: Option<String>,
    elo: u32,
}

const USAGE: &str = "usage: femtochess-sim [--port /dev/ttyACM0 | --snapshots DIR] \
[--engine provisional|maia3-5m|maia3-23m|FILE.safetensors] [--elo 1500]";

fn parse_args() -> Result<Args, String> {
    let mut parsed = Args {
        mode: Mode::Emulated,
        engine: None,
        elo: 1500,
    };
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or_else(|| USAGE.to_string());
        match flag.as_str() {
            "--port" => parsed.mode = Mode::Serial(value()?),
            "--snapshots" => parsed.mode = Mode::Snapshots(value()?.into()),
            "--engine" => parsed.engine = Some(value()?),
            "--elo" => parsed.elo = value()?.parse().map_err(|_| USAGE.to_string())?,
            _ => return Err(USAGE.to_string()),
        }
    }
    Ok(parsed)
}

/// Where converted Maia-3 weights are looked for (see tools/maia3).
fn maia_dir() -> std::path::PathBuf {
    std::env::var_os("FEMTOCHESS_MAIA3_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache/femtochess"))
        })
        .unwrap_or_default()
}

/// The engine asked for; by default Maia-3 5M when its weights are there, else the provisional one.
fn make_engine(
    choice: Option<&str>,
    elo: u32,
    seed: u64,
) -> Result<Box<dyn Engine>, Box<dyn std::error::Error>> {
    let path = match choice {
        Some("provisional") => return Ok(Box::new(Provisional::new(seed))),
        Some(file) if file.ends_with(".safetensors") => std::path::PathBuf::from(file),
        Some(name) => maia_dir().join(format!("{name}.safetensors")),
        None => {
            let default = maia_dir().join("maia3-5m.safetensors");
            if !default.exists() {
                eprintln!(
                    "{} not found: playing the provisional engine (see tools/maia3)",
                    default.display()
                );
                return Ok(Box::new(Provisional::new(seed)));
            }
            default
        }
    };
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut maia = Maia3::new(Model::from_safetensors(&bytes)?, seed);
    maia.set_elo(elo);
    maia.set_opponent_elo(elo);
    Ok(Box::new(maia))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Args { mode, engine, elo } = parse_args()?;
    let device = DeviceWindow::new()?;

    let (board_tx, board_events) = mpsc::channel();
    let mut demo = None;
    let eboard_window = match &mode {
        Mode::Serial(path) => {
            reader::spawn(Box::new(links::SerialLink::open(path)?), board_tx)?;
            None
        }
        Mode::Emulated | Mode::Snapshots(_) => {
            let emulator = Arc::new(Mutex::new(BoardEmulator::new()));
            reader::spawn(
                Box::new(links::EmulatedLink::new(emulator.clone())),
                board_tx,
            )?;
            if let Mode::Snapshots(dir) = &mode {
                std::fs::create_dir_all(dir)?;
                demo = Some(demo::Demo::new(dir.clone(), emulator.clone()));
            }
            Some(eboard::open(emulator)?)
        }
    };

    let (reply_tx, replies) = mpsc::channel();
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64);
    let engine = EngineWorker::spawn(
        make_engine(engine.as_deref(), elo, seed)?,
        reply_tx,
        MIN_THINKING,
    )?;
    let app = Rc::new(RefCell::new(App {
        session: Session::new(Settings::default()),
        opponent: engine.name().to_string(),
        engine,
        started: Instant::now(),
        board_events,
        replies,
        link_status: match &mode {
            Mode::Serial(path) => format!("Waiting for the board on {path}…"),
            _ => String::new(),
        },
        shown: None,
    }));

    let on = |command: Command| {
        let app = app.clone();
        move || app.borrow_mut().command(command)
    };
    device.on_undo(on(Command::Undo));
    device.on_new_game(on(Command::NewGame {
        human: Color::White,
    }));
    device.on_new_game_black(on(Command::NewGame {
        human: Color::Black,
    }));

    let timer = slint::Timer::default();
    {
        let app = app.clone();
        let weak = device.as_weak();
        let eboard_weak = eboard_window.as_ref().map(|w| w.as_weak());
        timer.start(slint::TimerMode::Repeated, TICK, move || {
            let mut app = app.borrow_mut();
            app.tick();
            let Some(device) = weak.upgrade() else {
                return;
            };
            app.draw(&device);
            if let (Some(demo), Some(eboard)) = (
                demo.as_mut(),
                eboard_weak.as_ref().and_then(|w| w.upgrade()),
            ) && !demo.advance(&app.session, app.now(), &device, &eboard)
            {
                let _ = slint::quit_event_loop();
            }
        });
    }

    device.show()?;
    if let Some(w) = &eboard_window {
        w.show()?;
    }
    slint::run_event_loop()?;
    Ok(())
}
