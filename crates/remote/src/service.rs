//! The board's errands to the computers of the network, on a thread of their own: finding the
//! bridges, pairing with one (the token is kept in the board's secrets), forgetting one. And
//! the engine's way to its computer ([`connector`]).

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use femtochess_engines::StopFlag;
use femtochess_platform::{Found, LocalNetwork, Secrets, ThreadClass, Threads};
use log::warn;

use crate::client::{Board, Connect, RemoteEngine, RemoteError, pair};
use crate::secret::Token;
use crate::{Refusal, SERVICE, VERSION};

/// How long the network is listened to for the bridges.
const LISTEN: Duration = Duration::from_millis(1500);
/// A computer answers a connection within this.
const CONNECTING: Duration = Duration::from_secs(2);

/// The secret that holds the token for the bridge `id`, as [`Token::to_text`] writes it.
pub fn token_key(id: &str) -> String {
    format!("remote2.{id}")
}

/// Where the protocol's first version kept a token that had gone over the network in clear.
fn first_token_key(id: &str) -> String {
    format!("remote.{id}")
}

/// The board as the bridges know it: its id, made once and kept in its secrets, and its name.
pub fn board(secrets: &mut dyn Secrets) -> std::io::Result<Board> {
    let id = match secrets.get("remote.board") {
        Some(id) => id,
        None => {
            let id = femtochess_random::secret::hex::<8>()?;
            secrets.set("remote.board", &id)?;
            id
        }
    };
    let name = format!("FemtoChess-{}", id[..4.min(id.len())].to_uppercase());
    Ok(Board { id, name })
}

/// What the board keeps of its pairing with a computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pairing {
    None,
    /// One of the protocol's first version, which is no longer accepted: to be made again.
    Outdated,
    Paired,
}

/// A computer of the network with a bridge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Computer {
    /// Its bridge's id.
    pub id: String,
    /// As its owner named it.
    pub name: String,
    /// The engine it serves ("Gaia 4.5.1").
    pub engine: String,
    pub host: String,
    pub port: u16,
    pub pairing: Pairing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Listens to the network for the bridges.
    Find,
    /// Pairs with the computer `id`, found before.
    Pair(String),
    /// Gives up the pairing under way.
    CancelPairing,
    /// Forgets the token of the computer `id`.
    Forget(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The computers heard on the network.
    Found(Vec<Computer>),
    /// The pairing with `id` waits for its owner: the code to show.
    Code {
        id: String,
        code: String,
    },
    Paired(String),
    NotPaired {
        id: String,
        why: NotPaired,
    },
}

/// Why a pairing failed, as the screens tell it: the log has the error itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotPaired {
    /// Given up on the board.
    Cancelled,
    /// The computer's owner did not accept it in time.
    NotInTime,
    /// The computer's owner refused it.
    Refused,
    /// Other boards ask to pair with the computer.
    Busy,
    /// The computer is no longer on the network.
    NotFound,
    /// The connection failed, or was cut.
    NoAnswer,
    /// The computer does not answer as a FemtoChess bridge.
    NotABridge,
    /// Its bridge is older than the board's software, and must be updated.
    OldBridge,
    /// The board's software is older than the bridge.
    OldBoard,
    /// The board could not write its secrets.
    NotKept,
}

impl From<&RemoteError> for NotPaired {
    fn from(e: &RemoteError) -> NotPaired {
        match e {
            RemoteError::Io(_) => NotPaired::NoAnswer,
            RemoteError::NotFound => NotPaired::NotFound,
            RemoteError::Cancelled => NotPaired::Cancelled,
            RemoteError::Refused(Refusal::NotInTime) => NotPaired::NotInTime,
            RemoteError::Refused(Refusal::Busy) => NotPaired::Busy,
            RemoteError::Refused(_) => NotPaired::Refused,
            RemoteError::Protocol(_) | RemoteError::Impostor | RemoteError::Token => {
                NotPaired::NotABridge
            }
            RemoteError::Version(theirs) if *theirs < VERSION => NotPaired::OldBridge,
            RemoteError::Version(_) => NotPaired::OldBoard,
        }
    }
}

enum Input {
    Request(Request),
    /// The pairing's exchange is made: the code to show.
    Code {
        id: String,
        code: String,
    },
    Paired {
        id: String,
        result: Result<Token, RemoteError>,
    },
}

/// The errands' thread.
#[derive(Debug)]
pub struct Service {
    to: Sender<Input>,
    from: Receiver<Event>,
}

fn computer(found: &Found, secrets: &dyn Secrets) -> Option<Computer> {
    let id = found.txt("id")?.to_string();
    Some(Computer {
        pairing: if secrets.get(&token_key(&id)).is_some() {
            Pairing::Paired
        } else if secrets.get(&first_token_key(&id)).is_some() {
            Pairing::Outdated
        } else {
            Pairing::None
        },
        name: found.name.clone(),
        engine: found.txt("engine").unwrap_or_default().to_string(),
        host: found.host.clone(),
        port: found.port,
        id,
    })
}

/// What the errands' thread works with.
struct Errands {
    threads: Arc<dyn Threads>,
    network: Arc<dyn LocalNetwork>,
    secrets: Box<dyn Secrets>,
    /// To this thread, from the pairing's.
    back: Sender<Input>,
    /// The computers heard last.
    seen: Vec<Computer>,
    /// Gives up the pairing under way.
    pairing: Option<StopFlag>,
}

impl Errands {
    /// What there is to say of `input`.
    fn run(&mut self, input: Input) -> Option<Event> {
        match input {
            Input::Request(Request::Find) => {
                let heard = self.network.browse(SERVICE, LISTEN);
                let secrets = self.secrets.as_ref();
                self.seen = heard.iter().filter_map(|f| computer(f, secrets)).collect();
                Some(Event::Found(self.seen.clone()))
            }
            Input::Request(Request::Pair(id)) => {
                let why = self.pair(&id).err()?;
                Some(Event::NotPaired { id, why })
            }
            Input::Code { id, code } => Some(Event::Code { id, code }),
            Input::Request(Request::CancelPairing) => {
                if let Some(stop) = self.pairing.take() {
                    stop.stop();
                }
                None
            }
            Input::Request(Request::Forget(id)) => {
                for key in [token_key(&id), first_token_key(&id)] {
                    if let Err(e) = self.secrets.remove(&key) {
                        warn!("the computer {id}: its token is not forgotten: {e}");
                    }
                }
                self.now(&id, Pairing::None);
                Some(Event::Found(self.seen.clone()))
            }
            Input::Paired { id, result } => {
                self.pairing = None;
                let kept = match result {
                    Ok(token) => self.keep(&id, &token),
                    Err(e) => {
                        warn!("not paired with the computer {id}: {e}");
                        Err(NotPaired::from(&e))
                    }
                };
                Some(match kept {
                    Ok(()) => Event::Paired(id),
                    Err(why) => Event::NotPaired { id, why },
                })
            }
        }
    }

    fn now(&mut self, id: &str, pairing: Pairing) {
        for c in self.seen.iter_mut().filter(|c| c.id == id) {
            c.pairing = pairing;
        }
    }

    /// Pairs with the computer `id` on a thread of its own, which says the code, then the result.
    fn pair(&mut self, id: &str) -> Result<(), NotPaired> {
        let board = board(self.secrets.as_mut()).map_err(|e| {
            warn!("the board's id for the computers: {e}");
            NotPaired::NotKept
        })?;
        let found = self.seen.iter().find(|c| c.id == id).cloned();
        let found = found.ok_or(NotPaired::NotFound)?;
        let stop = StopFlag::new();
        let given_up = stop.clone();
        let (network, back) = (self.network.clone(), self.back.clone());
        // The errands' thread ends with the application: nobody waits for these then.
        let pairing = Box::new(move || {
            let mut show = |code: &str| {
                let _ = back.send(Input::Code {
                    id: found.id.clone(),
                    code: code.to_string(),
                });
            };
            let result = network
                .connect(&found.host, found.port, CONNECTING)
                .map_err(RemoteError::Io)
                .and_then(|conn| pair(conn, &board, &mut show, &stop))
                .map(|paired| paired.token);
            let id = found.id;
            let _ = back.send(Input::Paired { id, result });
        });
        self.threads
            .spawn(ThreadClass::Pairing, pairing)
            .map_err(|e| {
                warn!("no thread to pair with a computer: {e}");
                NotPaired::NoAnswer
            })?;
        self.pairing = Some(given_up);
        Ok(())
    }

    /// Keeps the token of the computer `id`.
    fn keep(&mut self, id: &str, token: &Token) -> Result<(), NotPaired> {
        self.secrets
            .set(&token_key(id), &token.to_text())
            .map_err(|e| {
                warn!("the computer {id}: its token is not kept: {e}");
                NotPaired::NotKept
            })?;
        if let Err(e) = self.secrets.remove(&first_token_key(id)) {
            // Unused once there is one of the second version.
            warn!("the computer {id}: its first token stays: {e}");
        }
        self.now(id, Pairing::Paired);
        Ok(())
    }
}

impl Service {
    /// Starts the thread; fails without room for it. A pairing's comes from `threads` too.
    pub fn start(
        threads: Arc<dyn Threads>,
        network: Arc<dyn LocalNetwork>,
        secrets: Box<dyn Secrets>,
    ) -> std::io::Result<Service> {
        let (to, inputs) = mpsc::channel();
        let (events, from) = mpsc::channel();
        let mut errands = Errands {
            threads: threads.clone(),
            network,
            secrets,
            back: to.clone(),
            seen: Vec::new(),
            pairing: None,
        };
        let run = Box::new(move || {
            for event in inputs.into_iter().filter_map(|input| errands.run(input)) {
                if events.send(event).is_err() {
                    break;
                }
            }
        });
        threads.spawn(ThreadClass::Computers, run)?;
        Ok(Service { to, from })
    }

    pub fn send(&self, request: Request) {
        // Without its thread, which was logged as it started.
        let _ = self.to.send(Input::Request(request));
    }

    pub fn poll(&self) -> Option<Event> {
        self.from.try_recv().ok()
    }
}

/// The engine's way to the computer `id`: found on the network (its last address first), then
/// connected with the board's `token` for it, as its secrets keep it.
pub fn connector(
    network: Arc<dyn LocalNetwork>,
    board: Board,
    id: String,
    token: String,
) -> Connect {
    let token = Token::from_text(&token);
    let mut last: Option<(String, u16)> = None;
    Box::new(move || {
        let token = token.as_ref().ok_or(RemoteError::Token)?;
        if let Some((host, port)) = &last
            && let Ok(conn) = network.connect(host, *port, CONNECTING)
        {
            return RemoteEngine::connect(conn, &board, token);
        }
        let found = network
            .browse(SERVICE, LISTEN)
            .into_iter()
            .find(|f| f.txt("id") == Some(id.as_str()))
            .ok_or(RemoteError::NotFound)?;
        last = Some((found.host.clone(), found.port));
        let conn = network.connect(&found.host, found.port, CONNECTING)?;
        RemoteEngine::connect(conn, &board, token)
    })
}
