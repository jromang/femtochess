//! The bridge at work: its configuration, its engine, the boards that come, the pairings it
//! asks its owner about, and its announcement on the network. Shared by the window and the
//! terminal.

use std::collections::{BTreeMap, VecDeque};
use std::io::{BufReader, IsTerminal, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use femtochess_remote::server::{Admission, Program, admit, prepare, serve_program};
use femtochess_remote::{LineReader, PORT, SERVICE, random_hex, spaced};
use serde::{Deserialize, Serialize};

pub(crate) type Error = Box<dyn std::error::Error + Send + Sync>;

/// The owner answers a pairing within this; the board waits a little longer.
const ASKING: Duration = Duration::from_secs(110);

/// A paired board.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct PairedBoard {
    pub name: String,
    pub token: String,
}

/// The engine: its program, its arguments, and the options its owner sets.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) struct EngineConfig {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub options: BTreeMap<String, String>,
}

impl EngineConfig {
    pub(crate) fn program(&self) -> Program {
        Program {
            command: self.command.clone(),
            args: self.args.clone(),
            options: self
                .options
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(crate) struct Config {
    /// This bridge, for the boards: made once.
    #[serde(default)]
    pub id: String,
    /// As the boards show it.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub engine: Option<EngineConfig>,
    #[serde(default)]
    pub boards: BTreeMap<String, PairedBoard>,
}

/// The user's configuration folder.
pub(crate) fn config_dir() -> PathBuf {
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
pub(crate) fn computer_name() -> String {
    let named = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty());
    named.unwrap_or_else(|| "FemtoChess bridge".to_string())
}

pub(crate) fn load(path: &Path) -> Result<Config, Error> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(format!("{}: {e}", path.display()).into()),
    }
}

/// Saves the configuration, readable by its owner only (it holds the boards' tokens).
pub(crate) fn save(path: &Path, config: &Config) -> Result<(), Error> {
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

/// Starts the engine once, to check it and learn its name.
pub(crate) fn engine_name(program: &Program) -> Result<String, Error> {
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

/// Who answers the pairings: the window, or the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    Window,
    Terminal,
}

/// A board that asks to pair, waiting for the owner.
#[derive(Debug)]
pub(crate) struct Asking {
    pub board: String,
    pub code: String,
    pub since: Instant,
    answer: mpsc::Sender<bool>,
}

/// What the window shows, and what the bridge works with.
#[derive(Debug)]
pub(crate) struct State {
    pub config: Config,
    path: PathBuf,
    /// The engine's name once checked; none while there is no engine, or it fails.
    pub engine: Option<String>,
    /// What went wrong last with the engine, or the network.
    pub problem: Option<String>,
    /// The engine is being checked.
    pub checking: bool,
    /// The boards connected now: how many connections of each.
    pub connected: BTreeMap<String, usize>,
    pub asking: Vec<Asking>,
    /// What happened, the latest last.
    pub log: VecDeque<String>,
    pub port: u16,
}

/// The bridge: its state, its announcement, and a way to wake the window.
pub(crate) struct Bridge {
    state: Mutex<State>,
    mdns: Option<mdns_sd::ServiceDaemon>,
    announced: Mutex<Option<String>>,
    owner: Owner,
    wake: Mutex<Option<Box<dyn Fn() + Send>>>,
}

impl std::fmt::Debug for Bridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Bridge")
            .field("owner", &self.owner)
            .finish_non_exhaustive()
    }
}

impl Bridge {
    /// The bridge of `config` (saved at `path`), listening; its engine checked on a thread.
    pub(crate) fn start(
        mut config: Config,
        path: PathBuf,
        owner: Owner,
    ) -> Result<Arc<Bridge>, Error> {
        let mut changed = false;
        if config.id.is_empty() {
            config.id = random_hex(8)?;
            changed = true;
        }
        if config.name.is_empty() {
            config.name = computer_name();
            changed = true;
        }
        if changed {
            save(&path, &config)?;
        }
        let port = config.port.unwrap_or(PORT);
        let listener =
            TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("port {port}: {e}"))?;
        let mdns = mdns_sd::ServiceDaemon::new()
            .map_err(|e| eprintln!("mDNS: {e}"))
            .ok();
        let engine = config.engine.clone();
        let bridge = Arc::new(Bridge {
            state: Mutex::new(State {
                config,
                path,
                engine: None,
                problem: None,
                checking: false,
                connected: BTreeMap::new(),
                asking: Vec::new(),
                log: VecDeque::new(),
                port,
            }),
            mdns,
            announced: Mutex::new(None),
            owner,
            wake: Mutex::new(None),
        });
        match engine {
            Some(engine) => bridge.check_engine(engine),
            None => bridge.state().problem = Some("No engine yet: choose its program.".into()),
        }
        let serving = bridge.clone();
        std::thread::spawn(move || serving.listen(listener));
        Ok(bridge)
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The window redraws itself with `wake` when something changes.
    pub(crate) fn on_change(&self, wake: Box<dyn Fn() + Send>) {
        *self
            .wake
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(wake);
    }

    fn changed(&self) {
        if let Some(wake) = self
            .wake
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
        {
            wake();
        }
    }

    /// Notes what happened, for the window and the terminal.
    pub(crate) fn note(&self, text: impl Into<String>) {
        let text = text.into();
        println!("{text}");
        let mut state = self.state();
        state.log.push_back(text);
        while state.log.len() > 50 {
            state.log.pop_front();
        }
        drop(state);
        self.changed();
    }

    /// Checks `engine` on a thread: once it answers, it is served and announced.
    pub(crate) fn check_engine(self: &Arc<Self>, engine: EngineConfig) {
        self.state().checking = true;
        self.changed();
        let bridge = self.clone();
        std::thread::spawn(move || {
            let checked = engine_name(&engine.program());
            let mut state = bridge.state();
            state.checking = false;
            match checked {
                Ok(name) => {
                    state.engine = Some(name.clone());
                    state.problem = None;
                    state.config.engine = Some(engine);
                    let saved = save(&state.path, &state.config);
                    drop(state);
                    if let Err(e) = saved {
                        bridge.note(format!("Not saved: {e}"));
                    }
                    bridge.announce();
                    bridge.note(format!("Serving {name}."));
                }
                Err(e) => {
                    state.problem = Some(e.to_string());
                    drop(state);
                    bridge.changed();
                }
            }
        });
    }

    /// Renames the bridge, as the boards show it.
    pub(crate) fn rename(&self, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let mut state = self.state();
        state.config.name = name.to_string();
        let saved = save(&state.path, &state.config);
        drop(state);
        if let Err(e) = saved {
            self.note(format!("Not saved: {e}"));
        }
        self.announce();
    }

    /// Forgets the board `id`: it must pair again.
    pub(crate) fn forget(&self, id: &str) {
        let mut state = self.state();
        let Some(board) = state.config.boards.remove(id) else {
            return;
        };
        let saved = save(&state.path, &state.config);
        drop(state);
        match saved {
            Ok(()) => self.note(format!("{} forgotten: it must pair again.", board.name)),
            Err(e) => self.note(format!("Not saved: {e}")),
        }
    }

    /// The owner's answer to the board asking with `code`.
    pub(crate) fn answer(&self, code: &str, accepted: bool) {
        let mut state = self.state();
        if let Some(at) = state.asking.iter().position(|a| a.code == code) {
            let asking = state.asking.remove(at);
            let _ = asking.answer.send(accepted);
        }
        drop(state);
        self.changed();
    }

    /// Announces the bridge on the network with its name and engine, again after a change.
    fn announce(&self) {
        let Some(mdns) = &self.mdns else { return };
        let state = self.state();
        let (Some(engine), config, port) = (state.engine.clone(), &state.config, state.port) else {
            return;
        };
        let service = mdns_sd::ServiceInfo::new(
            &format!("{SERVICE}.local."),
            &config.name,
            &format!("femtochess-{}.local.", config.id),
            "",
            port,
            &[
                ("id", config.id.as_str()),
                ("engine", engine.as_str()),
                ("v", "1"),
            ][..],
        );
        drop(state);
        let mut announced = self
            .announced
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(old) = announced.take() {
            let _ = mdns.unregister(&old);
        }
        match service.map(mdns_sd::ServiceInfo::enable_addr_auto) {
            Ok(service) => {
                let name = service.get_fullname().to_string();
                if mdns.register(service).is_ok() {
                    *announced = Some(name);
                }
            }
            Err(e) => {
                drop(announced);
                self.state().problem = Some(format!("mDNS: {e}"));
                self.changed();
            }
        }
    }

    /// Asks the owner whether `board` may pair: it shows `code`.
    fn ask(&self, board: &str, code: &str) -> bool {
        match self.owner {
            Owner::Window => {
                let (answer, answered) = mpsc::channel();
                self.state().asking.push(Asking {
                    board: board.to_string(),
                    code: code.to_string(),
                    since: Instant::now(),
                    answer,
                });
                self.changed();
                let accepted = answered.recv_timeout(ASKING).unwrap_or(false);
                self.state().asking.retain(|a| a.code != code);
                self.changed();
                accepted
            }
            Owner::Terminal => {
                if !std::io::stdin().is_terminal() {
                    self.note(format!(
                        "{board} asks to pair: run the bridge in a terminal or a window to \
                         accept it."
                    ));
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
        }
    }

    fn listen(self: Arc<Self>, listener: TcpListener) {
        // One question at a time in the terminal.
        let asking = Arc::new(Mutex::new(()));
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let (bridge, asking) = (self.clone(), asking.clone());
            std::thread::spawn(move || {
                let (id, name) = {
                    let state = bridge.state();
                    (state.config.id.clone(), state.config.name.clone())
                };
                let mut reader = LineReader::default();
                let token_of = |board: &str| {
                    let state = bridge.state();
                    state.config.boards.get(board).map(|b| b.token.clone())
                };
                let mut accept = |board: &str, code: &str| {
                    let _one = asking.lock();
                    bridge.ask(board, code)
                };
                match admit(&mut stream, &mut reader, &id, &name, &token_of, &mut accept) {
                    Ok(Admission::Admitted(board)) => bridge.serve(board, stream, reader),
                    Ok(Admission::Paired { board, name, token }) => {
                        let mut state = bridge.state();
                        state.config.boards.insert(
                            board,
                            PairedBoard {
                                name: name.clone(),
                                token,
                            },
                        );
                        let saved = save(&state.path, &state.config);
                        drop(state);
                        match saved {
                            Ok(()) => bridge.note(format!("Paired with {name}.")),
                            Err(e) => {
                                bridge.note(format!("Paired with {name}, but not saved: {e}"));
                            }
                        }
                    }
                    Ok(Admission::Refused) => {}
                    Err(e) => bridge.note(format!("A connection failed: {e}")),
                }
            });
        }
    }

    /// Serves the engine to the admitted `board`, while it stays.
    fn serve(&self, board: String, stream: std::net::TcpStream, reader: LineReader) {
        let (name, program) = {
            let mut state = self.state();
            let name = state
                .config
                .boards
                .get(&board)
                .map_or(board.clone(), |b| b.name.clone());
            *state.connected.entry(board.clone()).or_default() += 1;
            (
                name,
                state.config.engine.as_ref().map(EngineConfig::program),
            )
        };
        self.note(format!("{name} connected."));
        match program {
            Some(program) => {
                if let Err(e) = serve_program(&program, stream, reader) {
                    self.note(format!("{name}: {e}"));
                }
            }
            None => self.note(format!("{name}: no engine to serve.")),
        }
        let mut state = self.state();
        if let Some(n) = state.connected.get_mut(&board) {
            *n -= 1;
            if *n == 0 {
                state.connected.remove(&board);
            }
        }
        drop(state);
        self.note(format!("{name} left."));
    }
}
