//! FemtoChess's bridge: serves a UCI engine of this computer (Gaia, Stockfish…) to the
//! FemtoChess boards of the local network, for deep analysis and a stronger opponent. Light: no
//! chess of its own, a process of the engine for each board that uses it.
//!
//!     femtochess-bridge --engine /path/to/engine [--option Threads=16 --option Hash=2048]
//!     femtochess-bridge                      (then: the engine and options of the last time)
//!
//! It announces itself over mDNS; a board finds it in Settings › Computer engine. The first time
//! a board asks, this terminal shows the board's name and a code: accept if the board shows the
//! same code. The board keeps its token, and comes back without asking.
//!
//! Options: `--name NAME` (as the boards show it; the computer's name by default), `--port N`
//! (8648), `--config FILE`, `--boards` (the paired boards), `--forget ID` (unpair one).
//! The configuration, with the paired boards' tokens, is in `bridge.toml` of the user's
//! configuration folder (`~/.config/femtochess/` on Linux).

use std::collections::BTreeMap;
use std::io::{BufReader, IsTerminal, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use femtochess_remote::server::{Admission, Program, admit, prepare, serve_program};
use femtochess_remote::{LineReader, PORT, SERVICE, random_hex, spaced};
use serde::{Deserialize, Serialize};

type Error = Box<dyn std::error::Error + Send + Sync>;

/// A paired board.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct PairedBoard {
    name: String,
    token: String,
}

/// The engine: its program, its arguments, and the options its owner sets.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct EngineConfig {
    command: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    options: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct Config {
    /// This bridge, for the boards: made once.
    #[serde(default)]
    id: String,
    /// As the boards show it.
    #[serde(default)]
    name: String,
    #[serde(default)]
    port: Option<u16>,
    #[serde(default)]
    engine: Option<EngineConfig>,
    #[serde(default)]
    boards: BTreeMap<String, PairedBoard>,
}

/// The user's configuration folder.
fn config_dir() -> PathBuf {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let base = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))
    };
    base.unwrap_or_default().join("femtochess")
}

/// The computer's name.
fn computer_name() -> String {
    let named = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty());
    named.unwrap_or_else(|| "FemtoChess bridge".to_string())
}

fn load(path: &Path) -> Result<Config, Error> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(format!("{}: {e}", path.display()).into()),
    }
}

/// Saves the configuration, readable by its owner only (it holds the boards' tokens).
fn save(path: &Path, config: &Config) -> Result<(), Error> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = format!(
        "# FemtoChess bridge: the engine it serves, and the boards paired with it.\n{}",
        toml::to_string_pretty(config)?
    );
    let mut file = std::fs::OpenOptions::new();
    file.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut file, 0o600);
    file.open(path)?.write_all(text.as_bytes())?;
    Ok(())
}

fn program(engine: &EngineConfig) -> Program {
    Program {
        command: engine.command.clone(),
        args: engine.args.clone(),
        options: engine
            .options
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    }
}

/// Starts the engine once, to check it and learn its name.
fn engine_name(program: &Program) -> Result<String, Error> {
    let mut child = Command::new(&program.command)
        .args(&program.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{}: {e}", program.command))?;
    let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
        return Err("the engine's pipes".into());
    };
    let name = prepare(&mut input, &mut BufReader::new(output), &program.options);
    let _ = writeln!(input, "quit");
    drop(input);
    let _ = child.wait();
    Ok(name.map_err(|e| format!("{}: not a UCI engine? {e}", program.command))?)
}

/// Asks this computer's owner whether `board` may pair: it shows `code`.
fn ask_owner(board: &str, code: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        println!("{board} asks to pair: run the bridge in a terminal to accept it.");
        return false;
    }
    print!(
        "\n{board} asks to use the engine. Its screen shows {}.\n\
         Accept it if this is the same code? [y/N] ",
        spaced(code)
    );
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    let _ = std::io::stdin().read_line(&mut answer);
    matches!(answer.trim(), "y" | "Y" | "yes" | "o" | "oui")
}

fn main() -> Result<(), Error> {
    let usage = "usage: femtochess-bridge [--engine PROGRAM [ARG…] --] [--option NAME=VALUE]… \
                 [--name NAME] [--port N] [--config FILE] [--boards] [--forget ID]";
    let mut path = config_dir().join("bridge.toml");
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(at) = args.iter().position(|a| a == "--config") {
        path = PathBuf::from(args.get(at + 1).ok_or(usage)?);
        args.drain(at..at + 2);
    }
    let mut config = load(&path)?;
    let mut changed = false;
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
            "--boards" => {
                for (id, board) in &config.boards {
                    println!("{id}  {}", board.name);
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
    if config.id.is_empty() {
        config.id = random_hex(8)?;
        changed = true;
    }
    if config.name.is_empty() {
        config.name = computer_name();
        changed = true;
    }
    let Some(engine) = config.engine.clone() else {
        return Err("no engine yet: femtochess-bridge --engine /path/to/engine".into());
    };
    let program = program(&engine);
    let engine_name = engine_name(&program)?;
    if changed {
        save(&path, &config)?;
    }
    let port = config.port.unwrap_or(PORT);
    let listener = TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("port {port}: {e}"))?;
    // Announced on the network, for the boards to find.
    let mdns = mdns_sd::ServiceDaemon::new()?;
    let service = mdns_sd::ServiceInfo::new(
        &format!("{SERVICE}.local."),
        &config.name,
        &format!("femtochess-{}.local.", config.id),
        "",
        port,
        &[
            ("id", config.id.as_str()),
            ("engine", engine_name.as_str()),
            ("v", "1"),
        ][..],
    )?
    .enable_addr_auto();
    mdns.register(service)?;
    println!(
        "Serving {engine_name} as \u{201c}{}\u{201d} on port {port}; {} paired board(s). \
         Boards on the network find it by themselves.",
        config.name,
        config.boards.len()
    );
    let (id, name) = (config.id.clone(), config.name.clone());
    let config = Arc::new(Mutex::new(config));
    let asking = Arc::new(Mutex::new(()));
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let (config, asking, path) = (config.clone(), asking.clone(), path.clone());
        let (id, name, program) = (id.clone(), name.clone(), program.clone());
        std::thread::spawn(move || {
            let mut reader = LineReader::default();
            let token_of = |board: &str| {
                let config = config.lock().ok()?;
                config.boards.get(board).map(|b| b.token.clone())
            };
            // One question at a time in the terminal.
            let mut accept = |board: &str, code: &str| {
                let _asking = asking.lock();
                ask_owner(board, code)
            };
            match admit(&mut stream, &mut reader, &id, &name, &token_of, &mut accept) {
                Ok(Admission::Admitted(board)) => {
                    let who = token_of(&board)
                        .and_then(|_| {
                            config
                                .lock()
                                .ok()?
                                .boards
                                .get(&board)
                                .map(|b| b.name.clone())
                        })
                        .unwrap_or(board);
                    println!("{who} connected.");
                    if let Err(e) = serve_program(&program, stream, reader) {
                        println!("{who}: {e}");
                    }
                    println!("{who} left.");
                }
                Ok(Admission::Paired { board, name, token }) => {
                    if let Ok(mut config) = config.lock() {
                        config.boards.insert(
                            board,
                            PairedBoard {
                                name: name.clone(),
                                token,
                            },
                        );
                        match save(&path, &config) {
                            Ok(()) => println!("Paired with {name}."),
                            Err(e) => println!("Paired with {name}, but not saved: {e}"),
                        }
                    }
                }
                Ok(Admission::Refused) => {}
                Err(e) => println!("a connection failed: {e}"),
            }
        });
    }
    Ok(())
}
