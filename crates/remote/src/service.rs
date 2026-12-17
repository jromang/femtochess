//! The board's errands to the computers of the network, on a thread of their own: finding the
//! bridges, pairing with one (the token is kept in the board's secrets), forgetting one. And
//! the engine's way to its computer ([`connector`]).

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use femtochess_engines::StopFlag;
use femtochess_platform::{Found, LocalNetwork, Secrets};

use crate::client::{Board, Connect, RemoteEngine, RemoteError, pair};
use crate::{SERVICE, pairing_code, random_hex};

/// How long the network is listened to for the bridges.
const LISTEN: Duration = Duration::from_millis(1500);
/// A computer answers a connection within this.
const CONNECTING: Duration = Duration::from_secs(2);

/// The secret that holds the token for the bridge `id`.
pub fn token_key(id: &str) -> String {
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
    /// The board holds a token for it.
    pub paired: bool,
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
            NotPaired::Failed(why) => f.write_str(why),
        }
    }
}

impl From<RemoteError> for NotPaired {
    fn from(e: RemoteError) -> NotPaired {
        match e {
            RemoteError::Refused(why) if why == crate::client::CANCELLED => NotPaired::Cancelled,
            RemoteError::Refused(why) if why == crate::client::NOT_IN_TIME => NotPaired::NotInTime,
            RemoteError::Refused(why) if why == crate::server::NOT_ACCEPTED => NotPaired::Refused,
            RemoteError::Protocol(_) => NotPaired::NotABridge,
            e => NotPaired::Failed(e.to_string()),
        }
    }
}

enum Input {
    Request(Request),
    Paired {
        id: String,
        result: Result<String, NotPaired>,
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
        paired: secrets.get(&token_key(&id)).is_some(),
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
                            let (code, board) = match (pairing_code(), board(secrets.as_mut())) {
                                (Ok(code), Ok(board)) => (code, board),
                                (Err(e), _) | (_, Err(e)) => {
                                    let _ = events.send(Event::NotPaired {
                                        id,
                                        why: NotPaired::Failed(e.to_string()),
                                    });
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
                            let shown = code.clone();
                            std::thread::spawn(move || {
                                let result = network
                                    .connect(&found.host, found.port, CONNECTING)
                                    .map_err(RemoteError::Io)
                                    .and_then(|conn| pair(conn, &board, &shown, &stop))
                                    .map(|paired| paired.token)
                                    .map_err(NotPaired::from);
                                let _ = back.send(Input::Paired {
                                    id: found.id,
                                    result,
                                });
                            });
                            Some(Event::Code { id, code })
                        }
                        Input::Request(Request::CancelPairing) => {
                            if let Some(stop) = pairing.take() {
                                stop.stop();
                            }
                            None
                        }
                        Input::Request(Request::Forget(id)) => {
                            let _ = secrets.remove(&token_key(&id));
                            for c in seen.iter_mut().filter(|c| c.id == id) {
                                c.paired = false;
                            }
                            Some(Event::Found(seen.clone()))
                        }
                        Input::Paired { id, result } => {
                            pairing = None;
                            Some(
                                match result.and_then(|token| {
                                    secrets.set(&token_key(&id), &token).map_err(|e| {
                                        NotPaired::Failed(format!("could not keep the token: {e}"))
                                    })
                                }) {
                                    Ok(()) => {
                                        for c in seen.iter_mut().filter(|c| c.id == id) {
                                            c.paired = true;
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
/// connected with the board's `token` for it.
pub fn connector(
    network: Arc<dyn LocalNetwork>,
    board: Board,
    id: String,
    token: String,
) -> Connect {
    let mut last: Option<(String, u16)> = None;
    Box::new(move || {
        if let Some((host, port)) = &last
            && let Ok(conn) = network.connect(host, *port, CONNECTING)
        {
            return RemoteEngine::connect(conn, &board, &token);
        }
        let found = network
            .browse(SERVICE, LISTEN)
            .into_iter()
            .find(|f| f.txt("id") == Some(id.as_str()))
            .ok_or_else(|| RemoteError::Refused("not found on the network".into()))?;
        last = Some((found.host.clone(), found.port));
        let conn = network.connect(&found.host, found.port, CONNECTING)?;
        RemoteEngine::connect(conn, &board, &token)
    })
}
