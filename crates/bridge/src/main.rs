//! FemtoChess's bridge: serves a UCI engine of this computer (Gaia, Stockfish…) to the
//! FemtoChess boards of the local network, for deep analysis and a stronger opponent. Light: no
//! chess of its own, a process of the engine for each board that uses it.
//!
//!     femtochess-bridge                        (a window: the engine, the boards, pairing)
//!     femtochess-bridge --engine /path/to/engine [--option Threads=16 --option Hash=2048]
//!     femtochess-bridge --no-gui               (in the terminal, as a service would)
//!
//! It announces itself over mDNS; a board finds it in Settings › Computer engine. The first time
//! a board asks, the window (or the terminal) shows the board's name and a code: accept if the
//! board shows the same code. Both keep what they agreed on, and the board comes back without
//! asking.
//!
//! Options: `--name NAME` (as the boards show it; the computer's name by default), `--port N`
//! (8648), `--config FILE`, `--boards` (the paired boards), `--forget ID` (unpair one),
//! `--no-gui`. The configuration, with the paired boards' secrets, is in `bridge.toml` of the
//! user's configuration folder (`~/.config/femtochess/` on Linux).

mod bridge;
mod config;
mod gui;
mod visitors;

use std::path::PathBuf;

use bridge::{Bridge, Owner, Reach};
use config::{EngineConfig, config_dir, load, save};

pub(crate) type Error = Box<dyn std::error::Error + Send + Sync>;

/// A screen to open a window on.
fn has_display() -> bool {
    if cfg!(any(target_os = "linux", target_os = "freebsd")) {
        std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some()
    } else {
        true
    }
}

fn main() -> Result<(), Error> {
    let usage = "usage: femtochess-bridge [--engine PROGRAM [ARG…] --] [--option NAME=VALUE]… \
                 [--name NAME] [--port N] [--config FILE] [--boards] [--forget ID] [--no-gui]";
    let mut path = config_dir().join("bridge.toml");
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(at) = args.iter().position(|a| a == "--config") {
        path = PathBuf::from(args.get(at + 1).ok_or(usage)?);
        args.drain(at..at + 2);
    }
    let mut config = load(&path)?;
    let mut changed = false;
    let mut window = has_display();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--engine" => {
                let command = args.next().ok_or(usage)?;
                let mut engine_args = Vec::new();
                for a in args.by_ref() {
                    if a == "--" {
                        break;
                    }
                    engine_args.push(a);
                }
                let options = config.engine.take().map(|e| e.options).unwrap_or_default();
                config.engine = Some(EngineConfig {
                    command,
                    args: engine_args,
                    options,
                });
                changed = true;
            }
            "--option" => {
                let option = args.next().ok_or(usage)?;
                let (name, value) = option.split_once('=').ok_or(usage)?;
                let engine = config.engine.as_mut().ok_or("--engine PROGRAM first")?;
                engine
                    .options
                    .insert(name.trim().into(), value.trim().into());
                changed = true;
            }
            "--name" => {
                config.name = args.next().ok_or(usage)?;
                changed = true;
            }
            "--port" => {
                config.port = Some(args.next().ok_or(usage)?.parse()?);
                changed = true;
            }
            "--no-gui" => window = false,
            "--boards" => {
                for (id, board) in &config.boards {
                    let again = match board.token() {
                        Some(_) => "",
                        None => "  (must pair again)",
                    };
                    println!("{id}  {}{again}", board.name);
                }
                return Ok(());
            }
            "--forget" => {
                let id = args.next().ok_or(usage)?;
                match config.boards.remove(&id) {
                    Some(board) => println!("{} forgotten: it must pair again.", board.name),
                    None => println!("no board {id}"),
                }
                save(&path, &config)?;
                return Ok(());
            }
            "-h" | "--help" => {
                println!("{usage}");
                return Ok(());
            }
            _ => return Err(usage.into()),
        }
    }
    if changed {
        save(&path, &config)?;
    }
    if !window && config.engine.is_none() {
        return Err("no engine yet: femtochess-bridge --engine /path/to/engine".into());
    }
    let boards = config.boards.len();
    let owner = if window {
        Owner::Window
    } else {
        Owner::Terminal
    };
    let bridge = Bridge::start(config, path, owner, Reach::Network)?;
    println!(
        "Listening on port {}; {boards} paired board(s).",
        bridge.state().port
    );
    if window {
        return gui::run(bridge);
    }
    // The terminal: the threads serve, this one waits.
    loop {
        std::thread::park();
    }
}
