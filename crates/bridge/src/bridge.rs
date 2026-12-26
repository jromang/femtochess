//! The bridge at work: its engine, the boards that come, the pairings it asks its owner about,
//! and its announcement on the network. Shared by the window and the terminal.

use std::collections::VecDeque;
use std::io::{BufReader, IsTerminal, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use femtochess_remote::server::{self, Admission, Answer, Program, admit, prepare, serve_program};
use femtochess_remote::{LineReader, PORT, Refusal, SERVICE, VERSION, spaced};

use crate::Error;
use crate::config::{Config, EngineConfig, PairedBoard, save};
use crate::visitors::{Place, Visitors};

/// The owner answers a pairing within this; the board waits a little longer.
pub(crate) const ASKING: Duration = Duration::from_secs(110);
/// The boards that may ask to pair at once: the owner's screen is not to be filled.
const QUESTIONS: usize = 3;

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
    // Checked or not, it leaves: at `quit`, or as its input closes.
    let _ = writeln!(input, "quit");
    drop(input);
    child.wait()?;
    Ok(name.map_err(|e| format!("{}: not a UCI engine? {e}", program.command))?)
}

/// Where the bridge can be reached from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    /// The local network, to which it is announced.
    Network,
    /// This computer only, for the tests.
    #[cfg(all(test, unix))]
    Here,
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
    /// The question's number: two boards may show the same code.
    pub id: u64,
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
    pub asking: Vec<Asking>,
    /// The next question's number.
    next: u64,
    /// What happened, the latest last.
    pub log: VecDeque<String>,
    pub port: u16,
}

/// The bridge: its state, its announcement, and a way to wake the window.
pub(crate) struct Bridge {
    state: Mutex<State>,
    pub visitors: Arc<Visitors>,
    mdns: Option<mdns_sd::ServiceDaemon>,
    announced: Mutex<Option<String>>,
    owner: Owner,
    /// Held while the terminal asks a question.
    terminal: Mutex<()>,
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
        reach: Reach,
    ) -> Result<Arc<Bridge>, Error> {
        let mut changed = false;
        if config.id.is_empty() {
            config.id = femtochess_random::secret::hex::<8>()?;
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
        let (address, announced) = match reach {
            Reach::Network => (Ipv4Addr::UNSPECIFIED, true),
            #[cfg(all(test, unix))]
            Reach::Here => (Ipv4Addr::LOCALHOST, false),
        };
        let listener = TcpListener::bind((IpAddr::from(address), port))
            .map_err(|e| format!("port {port}: {e}"))?;
        let port = listener.local_addr()?.port();
        let mdns = if announced {
            mdns_sd::ServiceDaemon::new()
                .map_err(|e| eprintln!("mDNS: {e}"))
                .ok()
        } else {
            None
        };
        let engine = config.engine.clone();
        let bridge = Arc::new(Bridge {
            state: Mutex::new(State {
                config,
                path,
                engine: None,
                problem: None,
                checking: false,
                asking: Vec::new(),
                next: 0,
                log: VecDeque::new(),
                port,
            }),
            visitors: Arc::default(),
            mdns,
            announced: Mutex::new(None),
            owner,
            terminal: Mutex::new(()),
            wake: Mutex::new(None),
        });
        match engine {
            Some(engine) => bridge.check_engine(engine),
            None => bridge.state().problem = Some("No engine yet: choose its program.".into()),
        }
        for (_, board) in bridge.outdated() {
            bridge.note(format!(
                "{board} must pair again: it was paired in a way that is no longer safe."
            ));
        }
        let serving = bridge.clone();
        std::thread::spawn(move || serving.listen(&listener));
        Ok(bridge)
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The boards that must pair again: their ids and names.
    pub(crate) fn outdated(&self) -> Vec<(String, String)> {
        let state = self.state();
        let boards = state.config.boards.iter();
        boards
            .filter(|(_, board)| board.token().is_none())
            .map(|(id, board)| (id.clone(), board.name.clone()))
            .collect()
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
        self.visitors.dismiss(id);
        match saved {
            Ok(()) => self.note(format!("{} forgotten: it must pair again.", board.name)),
            Err(e) => self.note(format!("Not saved: {e}")),
        }
    }

    /// The owner's answer to the question `id`.
    pub(crate) fn answer(&self, id: u64, accepted: bool) {
        let mut state = self.state();
        if let Some(at) = state.asking.iter().position(|a| a.id == id) {
            let asking = state.asking.remove(at);
            // A board that has left waits for no answer.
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
        let version = VERSION.to_string();
        let service = mdns_sd::ServiceInfo::new(
            &format!("{SERVICE}.local."),
            &config.name,
            &format!("femtochess-{}.local.", config.id),
            "",
            port,
            &[
                ("id", config.id.as_str()),
                ("engine", engine.as_str()),
                ("v", version.as_str()),
            ][..],
        );
        drop(state);
        let mut announced = self
            .announced
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(old) = announced.take()
            && let Err(e) = mdns.unregister(&old)
        {
            eprintln!("mDNS: {old} stays announced: {e}");
        }
        let registered = service
            .map(mdns_sd::ServiceInfo::enable_addr_auto)
            .and_then(|service| {
                let name = service.get_fullname().to_string();
                mdns.register(service).map(|()| name)
            });
        match registered {
            Ok(name) => *announced = Some(name),
            Err(e) => {
                drop(announced);
                self.state().problem = Some(format!("mDNS: {e}"));
                self.changed();
            }
        }
    }

    /// Asks the owner whether the board may pair, and keeps its token if so.
    fn pair(&self, asking: server::Asking<'_>) -> Answer {
        let answer = match self.owner {
            Owner::Window => self.ask_window(asking.name, asking.code),
            Owner::Terminal => self.ask_terminal(asking.name, asking.code),
        };
        if answer != Answer::Accepted {
            return answer;
        }
        let board = PairedBoard::new(asking.name, asking.token);
        let mut state = self.state();
        state.config.boards.insert(asking.board.to_string(), board);
        let saved = save(&state.path, &state.config);
        drop(state);
        match saved {
            Ok(()) => self.note(format!("Paired with {}.", asking.name)),
            Err(e) => self.note(format!("Paired with {}, but not saved: {e}", asking.name)),
        }
        answer
    }

    fn ask_window(&self, board: &str, code: &str) -> Answer {
        let (answer, answered) = mpsc::channel();
        let mut state = self.state();
        if state.asking.len() >= QUESTIONS {
            return Answer::Busy;
        }
        let id = state.next;
        state.next += 1;
        state.asking.push(Asking {
            id,
            board: board.to_string(),
            code: code.to_string(),
            since: Instant::now(),
            answer,
        });
        drop(state);
        self.changed();
        let answer = match answered.recv_timeout(ASKING) {
            Ok(true) => Answer::Accepted,
            Ok(false) => Answer::NotAccepted,
            Err(_) => Answer::NotInTime,
        };
        self.state().asking.retain(|a| a.id != id);
        self.changed();
        answer
    }

    fn ask_terminal(&self, board: &str, code: &str) -> Answer {
        if !std::io::stdin().is_terminal() {
            self.note(format!(
                "{board} asks to pair: run the bridge in a terminal or a window to accept it."
            ));
            return Answer::NotAccepted;
        }
        // One question at a time: another board is told so.
        let Ok(_one) = self.terminal.try_lock() else {
            return Answer::Busy;
        };
        print!(
            "\n{board} asks to use the engine. Its screen shows {}.\n\
             Accept it if this is the same code? [y/N] ",
            spaced(code)
        );
        let mut answer = String::new();
        let read = std::io::stdout()
            .flush()
            .and_then(|()| std::io::stdin().read_line(&mut answer));
        match (read, answer.trim()) {
            (Ok(_), "y" | "Y" | "yes" | "o" | "oui") => Answer::Accepted,
            _ => Answer::NotAccepted,
        }
    }

    fn listen(self: Arc<Self>, listener: &TcpListener) {
        for stream in listener.incoming() {
            let mut stream = match stream {
                Ok(stream) => stream,
                Err(e) => {
                    // No file descriptor left, for one: it does not pass by asking again at once.
                    self.note(format!("A connection failed: {e}"));
                    std::thread::sleep(Duration::from_secs(1));
                    continue;
                }
            };
            match self.visitors.enter(&stream) {
                Ok(Some(place)) => {
                    let bridge = self.clone();
                    std::thread::spawn(move || {
                        if let Err(e) = bridge.receive(stream, &place) {
                            bridge.note(format!("A connection failed: {e}"));
                        }
                        // The window shows who is connected.
                        drop(place);
                        bridge.changed();
                    });
                }
                Ok(None) => {
                    // A visitor that does not hear why is refused all the same.
                    let _ = server::refuse(&mut stream, &Refusal::Busy);
                }
                Err(e) => self.note(format!("A connection failed: {e}")),
            }
        }
    }

    fn receive(&self, mut stream: TcpStream, place: &Place) -> std::io::Result<()> {
        let (id, name) = {
            let state = self.state();
            (state.config.id.clone(), state.config.name.clone())
        };
        let bridge = server::Bridge {
            id: &id,
            name: &name,
        };
        let token_of = |board: &str| self.state().config.boards.get(board)?.token();
        let mut reader = LineReader::default();
        let admission = admit(&mut stream, &mut reader, bridge, &token_of, &mut |asking| {
            self.pair(asking)
        })?;
        if let Admission::Admitted(board) = admission {
            place.admitted(&board);
            self.serve(&board, stream, reader);
        }
        Ok(())
    }

    /// Serves the engine to the admitted `board`, while it stays.
    fn serve(&self, board: &str, stream: TcpStream, reader: LineReader) {
        let (name, program) = {
            let state = self.state();
            let paired = state.config.boards.get(board);
            (
                paired.map_or_else(|| board.to_string(), |b| b.name.clone()),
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
        self.note(format!("{name} left."));
    }
}

#[cfg(all(test, unix))]
mod tests;
