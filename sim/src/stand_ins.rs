//! What `--screens-demo` puts in place of the network's far ends, of a phone and of the secrets:
//! a pretend Lichess behind the platform's HTTPS client, a pretend computer of the network with
//! its bridge on this PC, a pretend phone app on the Pegasus emulation, secrets in memory. The
//! application talks to them through the platform's traits as to the real ones; the script
//! decides how they answer, so that each failure the screens can tell shows, the same way every
//! time, without the network.

use std::collections::{HashMap, VecDeque};
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use femtochess_lichess::TOKEN_KEY;
use femtochess_platform::{
    BleEvent, BleUart, Connection, Found, Http, HttpRequest, HttpResponse, LocalNetwork, Method,
    Secrets,
};

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The account the pretend Lichess signs in, and its rapid rating (Maia's opponent's).
pub(crate) const PLAYER: &str = "FemtoPlayer";
pub(crate) const PLAYER_RATING: u32 = 1720;
/// The player who challenges the account, and the game they start.
pub(crate) const CHALLENGER: &str = "PawnStorm";
const CHALLENGER_RATING: u32 = 1650;
const CHALLENGE_ID: &str = "chFemto1";
const GAME_ID: &str = "gmFemto1";
/// The challenger's answers to the player's moves, in turn.
const REPLIES: [&str; 4] = ["e7e5", "b8c6", "g8f6", "f8c5"];
/// The clock of that game: 10 minutes and 5 seconds a move.
const CLOCK_MS: u64 = 600_000;
const INCREMENT_MS: u64 = 5_000;

/// How the pretend Lichess answers the token's request at the end of a sign-in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TokenAnswer {
    /// The code is refused, in Lichess's own words.
    Refused,
    /// The request is refused as unauthorised.
    Unauthorized,
    Granted,
}

/// How it answers a game against the Lichess AI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AiAnswer {
    /// The network fails.
    Unreachable,
    /// Lichess refuses, in its own words.
    Refused,
}

#[derive(Debug)]
struct LichessState {
    token: TokenAnswer,
    ai: AiAnswer,
    /// The open streams: the account's events, a seek's, the game's.
    events: Option<Sender<String>>,
    seek: Option<Sender<String>>,
    game: Option<Sender<String>>,
    /// The game's stream cannot be opened again (the connection is lost).
    game_down: bool,
    moves: Vec<String>,
    replies: VecDeque<&'static str>,
    /// The challenger offers a draw.
    draw_offered: bool,
    status: &'static str,
    winner: Option<&'static str>,
}

/// A pretend Lichess: the account, the sign-in's token, the event stream with a challenge,
/// and one game against the challenger, whose moves follow [`REPLIES`].
#[derive(Clone, Debug)]
pub(crate) struct PretendLichess {
    state: Arc<Mutex<LichessState>>,
}

/// An endless answer: the lines the pretend Lichess sends, and a keep-alive (an empty line)
/// every few seconds, as Lichess does; it ends when its sender is dropped.
struct Lines {
    sent: Receiver<String>,
    pending: Vec<u8>,
    at: usize,
}

impl Read for Lines {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.at == self.pending.len() {
            let line = match self.sent.recv_timeout(Duration::from_secs(5)) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => String::new(),
                Err(RecvTimeoutError::Disconnected) => return Ok(0),
            };
            self.pending = format!("{line}\n").into_bytes();
            self.at = 0;
        }
        let n = out.len().min(self.pending.len() - self.at);
        out[..n].copy_from_slice(&self.pending[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

fn answer(status: u16, body: &str) -> HttpResponse {
    HttpResponse {
        status,
        headers: Vec::new(),
        body: Box::new(io::Cursor::new(body.as_bytes().to_vec())),
    }
}

fn stream(lines: Receiver<String>) -> HttpResponse {
    HttpResponse {
        status: 200,
        headers: Vec::new(),
        body: Box::new(Lines {
            sent: lines,
            pending: Vec::new(),
            at: 0,
        }),
    }
}

const OK: &str = r#"{"ok":true}"#;

impl PretendLichess {
    pub(crate) fn new() -> PretendLichess {
        PretendLichess {
            state: Arc::new(Mutex::new(LichessState {
                token: TokenAnswer::Granted,
                ai: AiAnswer::Unreachable,
                events: None,
                seek: None,
                game: None,
                game_down: false,
                moves: Vec::new(),
                replies: REPLIES.into_iter().collect(),
                draw_offered: false,
                status: "started",
                winner: None,
            })),
        }
    }

    pub(crate) fn answer_token(&self, answer: TokenAnswer) {
        locked(&self.state).token = answer;
    }

    pub(crate) fn answer_ai(&self, answer: AiAnswer) {
        locked(&self.state).ai = answer;
    }

    /// The challenger challenges the account (on its event stream, open while the lobby is).
    pub(crate) fn challenge(&self) -> bool {
        let line = format!(
            r#"{{"type":"challenge","challenge":{{"id":"{CHALLENGE_ID}","challenger":{{"id":"{}","name":"{CHALLENGER}","rating":{CHALLENGER_RATING}}},"destUser":{{"id":"{}","name":"{PLAYER}","rating":{PLAYER_RATING}}},"variant":{{"key":"standard"}},"rated":false,"speed":"rapid","timeControl":{{"type":"clock","limit":{},"increment":{}}},"color":"black"}}}}"#,
            CHALLENGER.to_lowercase(),
            PLAYER.to_lowercase(),
            CLOCK_MS / 1000,
            INCREMENT_MS / 1000,
        );
        send(locked(&self.state).events.as_ref(), line)
    }

    /// The challenger offers a draw.
    pub(crate) fn offer_draw(&self) -> bool {
        let mut state = locked(&self.state);
        state.draw_offered = true;
        let line = game_state(&state);
        send(state.game.as_ref(), line)
    }

    /// The challenger leaves the game: its win can be claimed at once.
    pub(crate) fn opponent_gone(&self) -> bool {
        let state = locked(&self.state);
        let line = r#"{"type":"opponentGone","gone":true,"claimWinInSeconds":0}"#.to_string();
        send(state.game.as_ref(), line)
    }

    /// The game's connection is lost (`true`) and cannot be opened again, or can again.
    pub(crate) fn lose_game(&self, lost: bool) {
        let mut state = locked(&self.state);
        state.game_down = lost;
        if lost {
            state.game = None;
        }
    }

    /// The challenger resigns.
    pub(crate) fn resign(&self) -> bool {
        let mut state = locked(&self.state);
        state.status = "resign";
        state.winner = Some("white");
        let line = game_state(&state);
        send(state.game.as_ref(), line)
    }

    fn send_request(&self, method: Method, url: &str) -> io::Result<HttpResponse> {
        let path = url
            .strip_prefix(femtochess_lichess::HOST)
            .unwrap_or(url)
            .split('?')
            .next()
            .unwrap_or_default();
        let mut state = locked(&self.state);
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        Ok(match (method, parts.as_slice()) {
            (Method::Get, ["api", "account"]) => answer(
                200,
                &format!(
                    r#"{{"id":"{}","username":"{PLAYER}","perfs":{{"rapid":{{"games":120,"rating":{PLAYER_RATING},"prov":false}},"blitz":{{"games":45,"rating":1655,"prov":false}}}}}}"#,
                    PLAYER.to_lowercase()
                ),
            ),
            (Method::Post, ["api", "token"]) => match state.token {
                TokenAnswer::Refused => answer(
                    400,
                    r#"{"error":"invalid_grant","error_description":"authorization code expired"}"#,
                ),
                TokenAnswer::Unauthorized => answer(401, r#"{"error":"unauthorized"}"#),
                TokenAnswer::Granted => answer(
                    200,
                    r#"{"token_type":"Bearer","access_token":"lio_femtochess_demo","expires_in":31536000}"#,
                ),
            },
            (Method::Delete, ["api", "token"]) => answer(204, ""),
            (Method::Get, ["api", "stream", "event"]) => {
                let (tx, rx) = mpsc::channel();
                state.events = Some(tx);
                stream(rx)
            }
            // A seek no one answers: keep-alives until it is cancelled.
            (Method::Post, ["api", "board", "seek"]) => {
                let (tx, rx) = mpsc::channel();
                state.seek = Some(tx);
                stream(rx)
            }
            (Method::Post, ["api", "challenge", "ai"]) => match state.ai {
                AiAnswer::Unreachable => {
                    return Err(io::Error::from(io::ErrorKind::ConnectionReset));
                }
                AiAnswer::Refused => {
                    answer(400, r#"{"error":"Too many games against the AI today"}"#)
                }
            },
            (Method::Post, ["api", "challenge", id, "accept"]) if *id == CHALLENGE_ID => {
                let line = format!(
                    r#"{{"type":"gameStart","game":{{"gameId":"{GAME_ID}","color":"white","speed":"rapid","rated":false,"compat":{{"bot":false,"board":true}}}}}}"#
                );
                send(state.events.as_ref(), line);
                answer(200, OK)
            }
            (Method::Get, ["api", "board", "game", "stream", id]) if *id == GAME_ID => {
                if state.game_down {
                    return Err(io::Error::from(io::ErrorKind::ConnectionRefused));
                }
                let (tx, rx) = mpsc::channel();
                let _ = tx.send(game_full(&state));
                state.game = Some(tx);
                stream(rx)
            }
            (Method::Post, ["api", "board", "game", id, "move", uci]) if *id == GAME_ID => {
                state.moves.push((*uci).to_string());
                let line = game_state(&state);
                send(state.game.as_ref(), line);
                if let Some(reply) = state.replies.pop_front() {
                    state.moves.push(reply.to_string());
                    let line = game_state(&state);
                    send(state.game.as_ref(), line);
                }
                answer(200, OK)
            }
            (Method::Post, ["api", "board", "game", id, ..]) if *id == GAME_ID => answer(200, OK),
            // The analysis's help (cloud, explorer, tables): none here.
            _ => answer(404, r#"{"error":"Not found"}"#),
        })
    }
}

/// Sends a line on a stream, if it is open.
fn send(to: Option<&Sender<String>>, line: String) -> bool {
    to.is_some_and(|tx| tx.send(line).is_ok())
}

fn game_state(state: &LichessState) -> String {
    let winner = state
        .winner
        .map_or(String::new(), |w| format!(r#","winner":"{w}""#));
    format!(
        r#"{{"type":"gameState","moves":"{}","wtime":{CLOCK_MS},"btime":{CLOCK_MS},"winc":{INCREMENT_MS},"binc":{INCREMENT_MS},"status":"{}","bdraw":{}{winner}}}"#,
        state.moves.join(" "),
        state.status,
        state.draw_offered,
    )
}

fn game_full(state: &LichessState) -> String {
    format!(
        r#"{{"type":"gameFull","id":"{GAME_ID}","rated":false,"speed":"rapid","white":{{"id":"{}","name":"{PLAYER}","rating":{PLAYER_RATING}}},"black":{{"id":"{}","name":"{CHALLENGER}","rating":{CHALLENGER_RATING}}},"initialFen":"startpos","clock":{{"initial":{CLOCK_MS},"increment":{INCREMENT_MS}}},"state":{}}}"#,
        PLAYER.to_lowercase(),
        CHALLENGER.to_lowercase(),
        game_state(state),
    )
}

impl Http for PretendLichess {
    fn send(&self, request: &HttpRequest<'_>) -> io::Result<HttpResponse> {
        self.send_request(request.method, request.url)
    }
}

/// How the pretend computer's bridge answers a pairing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BridgeAnswer {
    /// Its owner has not answered yet: the board waits, and may cancel.
    Waits,
    /// Its owner refused.
    Refuses,
    /// Its owner did not answer in time.
    TooLate,
    /// It answers as something else than a FemtoChess bridge.
    Babbles,
    /// The computer is off: its port is closed.
    Off,
}

/// The local network, with one computer: "Study PC", whose bridge (on this PC) answers a
/// pairing as the script says.
#[derive(Clone, Debug)]
pub(crate) struct PretendNetwork {
    bridge: SocketAddr,
    /// A port nothing listens on, for a computer that is off.
    closed: SocketAddr,
    answer: Arc<Mutex<BridgeAnswer>>,
}

/// The pretend computer's names and its bridge's id.
pub(crate) const COMPUTER: &str = "Study PC";
const COMPUTER_ID: &str = "c0ffee12";
const COMPUTER_ENGINE: &str = "Gaia 4.5";

impl PretendNetwork {
    /// Starts the bridge on a port of this PC.
    pub(crate) fn start() -> io::Result<PretendNetwork> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let bridge = listener.local_addr()?;
        let closed = TcpListener::bind(("127.0.0.1", 0))?.local_addr()?;
        let answer = Arc::new(Mutex::new(BridgeAnswer::Waits));
        let answers = answer.clone();
        std::thread::Builder::new()
            .name("pretend-bridge".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let answer = *locked(&answers);
                    std::thread::spawn(move || {
                        let _ = serve(stream, answer);
                    });
                }
            })?;
        Ok(PretendNetwork {
            bridge,
            closed,
            answer,
        })
    }

    pub(crate) fn answer(&self, answer: BridgeAnswer) {
        *locked(&self.answer) = answer;
    }
}

/// A board's visit to the pretend bridge.
fn serve(mut stream: TcpStream, answer: BridgeAnswer) -> io::Result<()> {
    use femtochess_remote::LineReader;
    use femtochess_remote::server::{Answer, Bridge, admit};
    if answer == BridgeAnswer::Babbles {
        return writeln!(stream, "HTTP/1.1 400 Bad Request");
    }
    let bridge = Bridge {
        id: COMPUTER_ID,
        name: COMPUTER,
    };
    let mut board = stream.try_clone()?;
    let mut accept = |_: femtochess_remote::server::Asking<'_>| match answer {
        // Until the board hangs up.
        BridgeAnswer::Waits => {
            let mut nothing = [0];
            while !matches!(board.read(&mut nothing), Ok(0)) {}
            Answer::NotAccepted
        }
        BridgeAnswer::TooLate => Answer::NotInTime,
        BridgeAnswer::Refuses | BridgeAnswer::Babbles | BridgeAnswer::Off => Answer::NotAccepted,
    };
    let mut reader = LineReader::default();
    admit(&mut stream, &mut reader, bridge, &|_| None, &mut accept)?;
    Ok(())
}

impl LocalNetwork for PretendNetwork {
    fn connect(&self, _: &str, _: u16, timeout: Duration) -> io::Result<Box<dyn Connection>> {
        let to = if *locked(&self.answer) == BridgeAnswer::Off {
            self.closed
        } else {
            self.bridge
        };
        Ok(Box::new(TcpStream::connect_timeout(&to, timeout)?))
    }

    fn browse(&self, _: &str, _: Duration) -> Vec<Found> {
        vec![Found {
            name: COMPUTER.into(),
            host: self.bridge.ip().to_string(),
            port: self.bridge.port(),
            txt: vec![
                ("id".into(), COMPUTER_ID.into()),
                ("engine".into(), COMPUTER_ENGINE.into()),
            ],
        }]
    }
}

/// A phone app on the Pegasus emulation: it connects, unlocks the board and lights squares as
/// the script says.
#[derive(Clone, Debug, Default)]
pub(crate) struct PretendPhone {
    events: Arc<Mutex<VecDeque<BleEvent>>>,
}

/// The developer key the apps send first.
const DEVELOPER_KEY: [u8; 9] = [99, 7, 190, 245, 174, 221, 169, 95, 0];

impl PretendPhone {
    /// The app connects and unlocks the board.
    pub(crate) fn connect(&self) {
        let mut events = locked(&self.events);
        events.push_back(BleEvent::Connected);
        events.push_back(BleEvent::Received(DEVELOPER_KEY.to_vec()));
    }

    /// The app lights two squares, in the board's numbering (0 = a8 … 63 = h1).
    pub(crate) fn light(&self, from: u8, to: u8) {
        let command = vec![96, 7, 5, 7, 0, 1, from, to, 0];
        locked(&self.events).push_back(BleEvent::Received(command));
    }

    pub(crate) fn disconnect(&self) {
        locked(&self.events).push_back(BleEvent::Disconnected);
    }
}

impl BleUart for PretendPhone {
    fn poll(&mut self) -> Option<BleEvent> {
        locked(&self.events).pop_front()
    }

    fn notify(&mut self, _: &[u8]) {}
}

/// Secrets in memory, shared by the services; the Lichess token can be refused, as a full
/// store would.
#[derive(Clone, Debug, Default)]
pub(crate) struct MemorySecrets {
    values: Arc<Mutex<HashMap<String, String>>>,
    full: Arc<AtomicBool>,
}

impl MemorySecrets {
    /// The Lichess token is not kept (`true`), or is again.
    pub(crate) fn refuse_token(&self, refuse: bool) {
        self.full.store(refuse, Ordering::Relaxed);
    }
}

impl Secrets for MemorySecrets {
    fn get(&self, key: &str) -> Option<String> {
        locked(&self.values).get(key).cloned()
    }

    fn set(&mut self, key: &str, value: &str) -> io::Result<()> {
        if key == TOKEN_KEY && self.full.load(Ordering::Relaxed) {
            // ENOSPC, as the system says it.
            return Err(io::Error::from_raw_os_error(28));
        }
        locked(&self.values).insert(key.into(), value.into());
        Ok(())
    }

    fn remove(&mut self, key: &str) -> io::Result<()> {
        locked(&self.values).remove(key);
        Ok(())
    }
}
