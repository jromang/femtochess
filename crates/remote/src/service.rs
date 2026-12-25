//! The board's errands to the computers of the network, on a thread of their own: finding the
//! bridges, pairing with one (the token is kept in the board's secrets), forgetting one. And
//! the engine's way to its computer ([`connector`]).

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use femtochess_engines::StopFlag;
use femtochess_platform::{Found, LocalNetwork, Secrets};

use crate::client::{Board, Connect, RemoteEngine, RemoteError, pair};
use crate::secret::Token;
use crate::server::{NOT_ACCEPTED, NOT_IN_TIME, NOT_PAIRED};
use crate::{SERVICE, VERSION, random_hex};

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
            let id = random_hex(8)?;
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

/// Why a pairing failed: the screens say it in the player's language, the log as it displays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotPaired {
    /// Given up on the board.
    Cancelled,
    /// The computer's owner did not accept it in time.
    NotInTime,
    /// The computer's owner refused it.
    Refused,
    /// The computer is no longer on the network.
    NotFound,
    /// The computer does not answer as a FemtoChess bridge.
    NotABridge,
    /// Its bridge is older than the board's software, and must be updated.
    OldBridge,
    /// The board's software is older than the bridge.
    OldBoard,
    /// Anything else (the network, the board's secrets), in the system's words.
    Failed(String),
}

impl std::fmt::Display for NotPaired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotPaired::Cancelled => write!(f, "cancelled"),
            NotPaired::NotInTime => write!(f, "not accepted in time"),
            NotPaired::Refused => write!(f, "refused on the computer"),
            NotPaired::NotFound => write!(f, "not found on the network"),
            NotPaired::NotABridge => write!(f, "not a FemtoChess bridge"),
            NotPaired::OldBridge => write!(f, "the bridge must be updated"),
            NotPaired::OldBoard => write!(f, "the board must be updated"),
            NotPaired::Failed(why) => f.write_str(why),
        }
    }
}

impl From<RemoteError> for NotPaired {
    fn from(e: RemoteError) -> NotPaired {
        match e {
            RemoteError::Refused(why) if why == crate::client::CANCELLED => NotPaired::Cancelled,
            RemoteError::Refused(why) if why == NOT_IN_TIME => NotPaired::NotInTime,
            RemoteError::Refused(why) if why == NOT_ACCEPTED => NotPaired::Refused,
            RemoteError::Protocol(_) | RemoteError::Impostor => NotPaired::NotABridge,
            RemoteError::Version(theirs) if theirs < VERSION => NotPaired::OldBridge,
            RemoteError::Version(_) => NotPaired::OldBoard,
            e => NotPaired::Failed(e.to_string()),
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
        result: Result<Token, NotPaired>,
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

impl Service {
    pub fn start(network: Arc<dyn LocalNetwork>, mut secrets: Box<dyn Secrets>) -> Service {
        let (to, inputs) = mpsc::channel();
        let (events, from) = mpsc::channel();
        let back = to.clone();
        std::thread::Builder::new()
            .name("computers".into())
            .spawn(move || {
                let mut seen: Vec<Computer> = Vec::new();
                let mut pairing: Option<StopFlag> = None;
                for input in inputs {
                    let event = match input {
                        Input::Request(Request::Find) => {
                            seen = network
                                .browse(SERVICE, LISTEN)
                                .iter()
                                .filter_map(|f| computer(f, secrets.as_ref()))
                                .collect();
                            Some(Event::Found(seen.clone()))
                        }
                        Input::Request(Request::Pair(id)) => {
                            let found = seen.iter().find(|c| c.id == id).cloned();
                            let board = match board(secrets.as_mut()) {
                                Ok(board) => board,
                                Err(e) => {
                                    let why = NotPaired::Failed(e.to_string());
                                    let _ = events.send(Event::NotPaired { id, why });
                                    continue;
                                }
                            };
                            let Some(found) = found else {
                                let why = NotPaired::NotFound;
                                let _ = events.send(Event::NotPaired { id, why });
                                continue;
                            };
                            let stop = StopFlag::new();
                            pairing = Some(stop.clone());
                            let (network, back) = (network.clone(), back.clone());
                            std::thread::spawn(move || {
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
                                    .map(|paired| paired.token)
                                    .map_err(NotPaired::from);
                                let _ = back.send(Input::Paired {
                                    id: found.id,
                                    result,
                                });
                            });
                            None
                        }
                        Input::Code { id, code } => Some(Event::Code { id, code }),
                        Input::Request(Request::CancelPairing) => {
                            if let Some(stop) = pairing.take() {
                                stop.stop();
                            }
                            None
                        }
                        Input::Request(Request::Forget(id)) => {
                            for key in [token_key(&id), first_token_key(&id)] {
                                let _ = secrets.remove(&key);
                            }
                            for c in seen.iter_mut().filter(|c| c.id == id) {
                                c.pairing = Pairing::None;
                            }
                            Some(Event::Found(seen.clone()))
                        }
                        Input::Paired { id, result } => {
                            pairing = None;
                            Some(
                                match result.and_then(|token| {
                                    secrets.set(&token_key(&id), &token.to_text()).map_err(|e| {
                                        NotPaired::Failed(format!("could not keep the token: {e}"))
                                    })
                                }) {
                                    Ok(()) => {
                                        let _ = secrets.remove(&first_token_key(&id));
                                        for c in seen.iter_mut().filter(|c| c.id == id) {
                                            c.pairing = Pairing::Paired;
                                        }
                                        Event::Paired(id)
                                    }
                                    Err(why) => Event::NotPaired { id, why },
                                },
                            )
                        }
                    };
                    if let Some(event) = event
                        && events.send(event).is_err()
                    {
                        break;
                    }
                }
            })
            .ok();
        Service { to, from }
    }

    pub fn send(&self, request: Request) {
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
        let token = token
            .as_ref()
            .ok_or_else(|| RemoteError::Refused(NOT_PAIRED.into()))?;
        if let Some((host, port)) = &last
            && let Ok(conn) = network.connect(host, *port, CONNECTING)
        {
            return RemoteEngine::connect(conn, &board, token);
        }
        let found = network
            .browse(SERVICE, LISTEN)
            .into_iter()
            .find(|f| f.txt("id") == Some(id.as_str()))
            .ok_or_else(|| RemoteError::Refused("not found on the network".into()))?;
        last = Some((found.host.clone(), found.port));
        let conn = network.connect(&found.host, found.port, CONNECTING)?;
        RemoteEngine::connect(conn, &board, token)
    })
}
