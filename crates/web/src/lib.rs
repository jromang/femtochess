//! One local HTTP worker and a bounded set of read-only WebSocket streams.
//! Only the application thread owns the game. It services at most one command per tick.
pub mod api;
mod assets;
mod connection;
mod http;
pub mod library;
mod personal;
mod readers;
mod routes;
use api::{Anchor, Command, Question, Reply, Training, WebError};
use connection::{Asked, Connections};
use femtochess_core::repertoire::Tree;
use femtochess_http_server::Head;
use femtochess_platform::{ThreadClass, Threads};
use femtochess_random::secret;
use femtochess_storage::FolderFiles;
use http::Content;
pub use personal::{RecordData, StagedRecord};
use readers::{Audience, Client, Readers};
use routes::{Body, Call};
use std::{
    io::{self, Write},
    net::{IpAddr, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tungstenite::{
    Message, WebSocket,
    protocol::{Role, WebSocketConfig},
};

pub const PORT: u16 = 8647;
pub const LOCAL_NAME: &str = "femtochess.local";
const PAIRING: Duration = Duration::from_secs(180);
const TIMEOUT: Duration = Duration::from_secs(3);
/// The wrong PINs that end the pairing.
const TRIES: u8 = 6;

/// What the server asks the application, which alone owns the game.
#[derive(Debug)]
pub enum Job {
    /// Only local positions may leave the board through a delegated key.
    LocalState,
    LocalFiles {
        player: String,
    },
    LocalProgress {
        player: String,
    },
    PlayerFiles {
        current: Option<String>,
    },
    /// The game, as the paired browser or a spectator may see it.
    State {
        spectator: bool,
    },
    Settings,
    Voice,
    /// A link scoped to a single match. Only a spectator snapshot or one move is available.
    Opponent {
        game: u64,
        played: Option<api::OpponentMove>,
    },
    /// The game, as a PGN.
    Pgn,
    Ask(Question),
    Command {
        game: Anchor,
        command: Box<Command>,
    },
    /// The repertoire was read from the card, and is the version that the player sees.
    Train {
        current: Option<String>,
        training: Training,
        tree: Tree,
    },
    /// Whether a repertoire may be replaced now. The refusal says why not.
    MayEditRepertoire,
    /// Whether ROMs may be read or added now. The refusal says why not.
    MayMoveRoms,
    /// The ROM of this set is on the card.
    RomInstalled(String),
    /// A record that was checked, to take its place on the card.
    Restore {
        current: Option<String>,
        staged: StagedRecord,
    },
}

/// What the application answers.
pub type Outcome = Result<Reply, WebError>;

/// A job, and where its outcome is waited for.
#[derive(Debug)]
pub struct Request {
    job: Job,
    reply: SyncSender<Outcome>,
    deadline: Instant,
}
impl Request {
    /// How long the application has to answer.
    const PATIENCE: Duration = Duration::from_secs(1);

    /// A request, and where its outcome comes.
    pub fn new(job: Job) -> (Request, Receiver<Outcome>) {
        let (reply, answer) = mpsc::sync_channel(1);
        let request = Request {
            job,
            reply,
            deadline: Instant::now() + Request::PATIENCE,
        };
        (request, answer)
    }

    /// Does the job, and says how it went.
    pub fn answer(self, act: impl FnOnce(Job) -> Outcome) {
        if self.reply.try_send(act(self.job)).is_err() {
            log::warn!("web: an answer came too late for its browser");
        }
    }
}
pub struct Server {
    pub address: String,
    pub ip: IpAddr,
    code: String,
    until: Instant,
    paired: Arc<AtomicBool>,
    locked: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    requests: Receiver<Request>,
}
impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server")
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
/// A key, or a name that no other file has.
fn key() -> io::Result<String> {
    secret::hex::<16>()
}
impl Server {
    pub fn paired(&self) -> bool {
        self.paired.load(Ordering::Acquire)
    }
    pub fn pairing_code(&self) -> Option<&str> {
        (!self.paired.load(Ordering::Acquire)
            && !self.locked.load(Ordering::Acquire)
            && Instant::now() < self.until)
            .then_some(&self.code)
    }
    pub fn next_request(&self) -> Option<Request> {
        self.requests
            .try_recv()
            .ok()
            .filter(|r| Instant::now() < r.deadline)
    }
    /// Listens on `port`, with a worker from `threads`; `card`, if there is one, is what it shows of.
    pub fn start(
        threads: &dyn Threads,
        ip: IpAddr,
        port: u16,
        card: Option<FolderFiles>,
    ) -> io::Result<Self> {
        Self::start_with_code(
            threads,
            ip,
            port,
            card,
            key()?[..10].to_owned(),
            Instant::now() + PAIRING,
        )
    }

    fn start_with_code(
        threads: &dyn Threads,
        ip: IpAddr,
        port: u16,
        card: Option<FolderFiles>,
        code: String,
        until: Instant,
    ) -> io::Result<Self> {
        let socket_error = |e| io::Error::other(format!("TCP {port} · {e}"));
        let listener = TcpListener::bind((ip, port)).map_err(socket_error)?;
        listener.set_nonblocking(true).map_err(socket_error)?;
        let addr = listener.local_addr().map_err(socket_error)?;
        let (tx, requests) = mpsc::sync_channel(2);
        let stop = Arc::new(AtomicBool::new(false));
        let paired = Arc::new(AtomicBool::new(false));
        let locked = Arc::new(AtomicBool::new(false));
        let worker = Worker {
            code: code.clone(),
            owner: key()?,
            guest: key()?,
            readers: Readers::default(),
            invitation: None,
            until,
            paired: paired.clone(),
            locked: locked.clone(),
            stop: stop.clone(),
            tx,
            card,
            tries: 0,
            clients: vec![],
            connections: Connections::default(),
        };
        threads
            .spawn(ThreadClass::Web, Box::new(move || worker.run(listener)))
            .map_err(|e| io::Error::other(format!("Web task · {e}")))?;
        Ok(Self {
            address: format!("http://{addr}/"),
            ip,
            code,
            until,
            paired,
            locked,
            stop,
            requests,
        })
    }
}
struct Invitation {
    game: u64,
    token: String,
}

struct Worker {
    owner: String,
    guest: String,
    invitation: Option<Invitation>,
    code: String,
    until: Instant,
    tries: u8,
    paired: Arc<AtomicBool>,
    locked: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    tx: SyncSender<Request>,
    card: Option<FolderFiles>,
    clients: Vec<Client>,
    readers: Readers,
    connections: Connections,
}
/// Whether two secrets are the same, in a time that does not tell where they differ.
fn same(a: &str, b: &str) -> bool {
    bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}

impl Worker {
    fn card(&self) -> Option<&FolderFiles> {
        self.card.as_ref()
    }

    /// Has the application do a job.
    fn ask(&self, job: Job) -> Outcome {
        let (request, answer) = Request::new(job);
        self.tx.try_send(request).map_err(|_| WebError::NoAnswer)?;
        answer
            .recv_timeout(Request::PATIENCE)
            .unwrap_or(Err(WebError::NoAnswer))
    }

    /// Has the application do a job, for the browser to read its answer.
    fn tell(&self, job: Job) -> Result<Content, WebError> {
        Content::json(&self.ask(job)?)
    }

    fn may_pair(&self) -> bool {
        self.tries < TRIES && Instant::now() < self.until && !self.paired.load(Ordering::Acquire)
    }

    /// The paired browser's key, for the right PIN. The last wrong one ends the pairing.
    fn pair(&mut self, pin: &[u8]) -> Option<String> {
        // Reading the request body may outlast the code shown on the device.
        if !self.may_pair() {
            return None;
        }
        if bool::from(pin.ct_eq(self.code.as_bytes())) {
            self.paired.store(true, Ordering::Release);
            return Some(self.owner.clone());
        }
        self.tries += 1;
        if self.tries >= TRIES {
            self.locked.store(true, Ordering::Release);
        }
        None
    }

    fn run(mut self, listener: TcpListener) {
        let mut update = Instant::now();
        while !self.stop.load(Ordering::Acquire) {
            // A connection that fails concerns its browser alone, which asks again.
            let pause = match listener.accept() {
                Ok((stream, _)) => {
                    let _ = self.connections.accept(stream);
                    Duration::ZERO
                }
                Err(e) if e.kind() != io::ErrorKind::WouldBlock => Duration::from_millis(100),
                // What the browsers take at once is little on the board.
                Err(_) if self.connections.is_sending() || self.readers.sending() => {
                    // ESP-IDF spins below a FreeRTOS tick. Let lower-priority drivers
                    // run even when a browser has stopped reading a large reply.
                    Duration::from_millis(if cfg!(target_os = "espidf") { 10 } else { 3 })
                }
                Err(_) => Duration::from_millis(25),
            };
            if let Some(asked) = self.connections.advance() {
                // The same: a browser that left before its answer.
                let _ = self.handle(asked);
            } else if !pause.is_zero() {
                thread::sleep(pause);
            }
            self.readers.advance();
            if !self.clients.is_empty() && Instant::now() >= update {
                for audience in [Audience::Owner, Audience::Guest, Audience::Reader] {
                    if !self.clients.iter().any(|c| c.audience == audience) {
                        continue;
                    }
                    let Ok(state) = self.ask(audience.snapshot()) else {
                        continue;
                    };
                    let Ok(text) = serde_json::to_string(&state) else {
                        continue;
                    };
                    let msg = Message::text(text);
                    self.clients.retain_mut(|client| {
                        if client.audience != audience {
                            return true;
                        }
                        let ws = &mut client.socket;
                        match ws.read() {
                            Err(tungstenite::Error::Io(e))
                                if e.kind() == io::ErrorKind::WouldBlock => {}
                            Ok(Message::Ping(_) | Message::Pong(_)) => (),
                            _ => return false,
                        }
                        ws.send(msg.clone()).is_ok()
                    });
                }
                update = Instant::now() + Duration::from_millis(400);
            }
        }
    }
    fn handle(&mut self, asked: Asked) -> io::Result<()> {
        let Asked {
            stream: s,
            received,
        } = asked;
        let (h, began) = (received.head()?, received.began());
        let length = h.body_length().filter(|_| is_ours(&h, s.local_addr()));
        let Some(length) = length else {
            return http::deny(&s);
        };
        if h.method == "GET"
            && let Some(asset) = assets::find(h.path)
        {
            let (head, body) = asset.answer(h.get("if-none-match"));
            return self.connections.send(s, head, body);
        }
        if h.method == "GET" && matches!(h.path, "/api/v1/live" | "/api/v1/club") {
            return self.follow(&h, s);
        }
        let bearer = h.get("authorization").strip_prefix("Bearer ");
        let is_owner = bearer.is_some_and(|token| same(token, &self.owner));
        let (path, query) = h.path.split_once('?').unwrap_or((h.path, ""));
        if let Some(permission) = bearer.and_then(|key| self.readers.permission(key)) {
            if h.method != "GET" || length != 0 {
                http::answer(&s, Err(WebError::AccessEnded))?;
                return http::close(s, false);
            }
            return self.read_only(s, permission, path, query);
        }
        let route = routes::find(h.method, path);
        let unread = if !is_owner && !route.is_some_and(|route| route.open) {
            http::answer(&s, Err(WebError::AccessEnded))?;
            length > began.len()
        } else if let Some(route) = route {
            let stop = self.stop.clone();
            if !is_owner {
                // Not paired yet: no more patience than the few bytes of a code need.
                s.set_read_timeout(Some(Duration::from_millis(300)))?;
            }
            let mut call = Call {
                head: &h,
                query,
                body: Body::new(began, &s, length, &stop),
            };
            let outcome = if length > route.longest {
                Err(WebError::FileTooLarge)
            } else {
                (route.answer)(self, &mut call)
            };
            let pending = call.body.is_pending();
            return self.connections.reply(s, outcome, pending, is_owner);
        } else {
            http::not_found(&s)?;
            length > began.len()
        };
        if unread {
            return http::close(s, is_owner);
        }
        Ok(())
    }

    /// Opens the live socket, for the paired browser or a spectator.
    fn follow(&mut self, h: &Head<'_>, mut s: TcpStream) -> io::Result<()> {
        let token = h.get("sec-websocket-protocol");
        let audience = if same(token, &self.guest) {
            Audience::Guest
        } else if h.path == "/api/v1/club" {
            return http::deny(&s);
        } else if same(token, &self.owner) {
            Audience::Owner
        } else if self.readers.permission(token) == Some(api::Permission::Live)
            && !self
                .clients
                .iter()
                .any(|client| client.audience == Audience::Reader)
        {
            Audience::Reader
        } else {
            return http::deny(&s);
        };
        let key = h.get("sec-websocket-key");
        if self.clients.len() >= 4
            || h.get("origin").is_empty()
            || !h.get("upgrade").eq_ignore_ascii_case("websocket")
            || key.len() != 24
            || h.get("sec-websocket-version") != "13"
        {
            return http::deny(&s);
        }
        write!(
            s,
            "HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Protocol: {token}\r\nSec-WebSocket-Accept: {}\r\n\r\n",
            tungstenite::handshake::derive_accept_key(key.as_bytes())
        )?;
        s.set_nonblocking(true)?;
        let config = WebSocketConfig::default()
            .read_buffer_size(512)
            .write_buffer_size(0)
            .max_write_buffer_size(32768)
            .max_message_size(Some(128))
            .max_frame_size(Some(128));
        self.clients.push(Client {
            socket: WebSocket::from_raw_socket(s, Role::Server, Some(config)),
            audience,
        });
        Ok(())
    }
}

/// Whether a request is for this address, by a name that we give it, and comes from our page or
/// from no page: another site's could otherwise ask through the player's browser.
fn is_ours(h: &Head<'_>, local: io::Result<SocketAddr>) -> bool {
    let Ok(local) = local else {
        return false;
    };
    let host = h.get("host");
    let origin = h.get("origin");
    let port = local.port();
    let named = host == local.to_string()
        || host == format!("{LOCAL_NAME}:{port}")
        || (local.ip().is_loopback() && host == format!("localhost:{port}"));
    named
        && (origin.is_empty()
            || origin == format!("http://{host}")
            || (h.method == "GET" && h.path == "/api/v1/club" && club_origin(origin)))
}

/// Only the spectator-only socket can be opened by a dashboard on another local board.
fn club_origin(origin: &str) -> bool {
    let Some(address) = origin.strip_prefix("http://") else {
        return false;
    };
    if let Some((LOCAL_NAME, port)) = address.rsplit_once(':') {
        return port.parse::<u16>().is_ok_and(|value| value != 0);
    }
    let Ok(address) = address.parse::<SocketAddr>() else {
        return false;
    };
    match address.ip() {
        IpAddr::V4(ip) => ip.is_private() || ip.is_link_local() || ip.is_loopback(),
        IpAddr::V6(ip) => ip.is_unique_local() || ip.is_unicast_link_local() || ip.is_loopback(),
    }
}

#[cfg(test)]
mod tests {
    mod invitation;
    mod readers;

    use super::*;
    use api::{Folder, Upload};
    use femtochess_test_support::{NoRoomFor, StdThreads};
    use serde_json::Value;
    use std::io::Read as _;

    fn http(addr: &str, request: &str, body: &str) -> String {
        let mut s = TcpStream::connect(addr).expect("connect");
        write!(
            s,
            "{request}\r\nHost: {addr}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .expect("write");
        let mut reply = String::new();
        s.read_to_string(&mut reply).expect("reply");
        reply
    }
    #[test]
    fn reports_socket_and_worker_start_failures_separately() {
        let ip = IpAddr::from([127, 0, 0, 1]);
        let listener = TcpListener::bind((ip, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let err = Server::start(&NoRoomFor(&[ThreadClass::Web]), ip, port, None).unwrap_err();
        assert!(err.to_string().contains(&format!("TCP {port}")));
        drop(listener);
        let err = Server::start(&NoRoomFor(&[ThreadClass::Web]), ip, port, None).unwrap_err();
        assert!(err.to_string().contains("Web task"));
        let _retry = Server::start(&StdThreads, ip, port, None).unwrap();
    }

    #[test]
    fn pair_once_and_protect_games() {
        let server = Server::start(&StdThreads, [127, 0, 0, 1].into(), 0, None).expect("server");
        let addr = server
            .address
            .trim_start_matches("http://")
            .trim_end_matches('/');
        let pair = "POST /api/v1/pair HTTP/1.1\r\nX-Femto: pair";
        let code = server.pairing_code().expect("code").to_owned();
        assert!(http(addr, "GET /api/v1/games HTTP/1.1", "").starts_with("HTTP/1.1 403"));
        assert!(
            http(
                addr,
                &format!("{pair}\r\nOrigin: https://example.net"),
                &code
            )
            .starts_with("HTTP/1.1 403")
        );
        let response = http(addr, pair, &code);
        assert!(response.starts_with("HTTP/1.1 200"));
        assert!(server.pairing_code().is_none());
        assert!(http(addr, pair, &code).starts_with("HTTP/1.1 403"));
        let token = serde_json::from_str::<Value>(response.split_once("\r\n\r\n").expect("body").1)
            .expect("token");
        let guest = http(
            addr,
            &format!(
                "GET /api/v1/guest HTTP/1.1\r\nAuthorization: Bearer {}",
                token["token"].as_str().expect("key")
            ),
            "",
        );
        let guest = serde_json::from_str::<Value>(guest.split_once("\r\n\r\n").expect("body").1)
            .expect("guest");
        assert_ne!(guest, token);
        let guest = guest["token"].as_str().expect("key");
        for request in [
            "GET /api/v1/games?offset=0",
            "GET /api/v1/state",
            "GET /api/v1/settings",
            "GET /api/v1/pgn",
            "GET /api/v1/personal?kind=config",
            "POST /api/v1/ask",
            "POST /api/v1/command",
            "POST /api/v1/train",
            "POST /api/v1/games?as=import&name=a",
        ] {
            let request = format!("{request} HTTP/1.1\r\nAuthorization: Bearer {guest}");
            let answer = http(addr, &request, "");
            assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
        }
    }
    /// A paired server, and its address for the requests' `Host`.
    fn paired_server() -> (Server, String, String) {
        paired_with_card(None)
    }

    fn paired_with_card(card: Option<FolderFiles>) -> (Server, String, String) {
        let server = Server::start(&StdThreads, [127, 0, 0, 1].into(), 0, card).expect("server");
        let addr = server
            .address
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .to_owned();
        let code = server.pairing_code().expect("code").to_owned();
        let answer = http(&addr, "POST /api/v1/pair HTTP/1.1\r\nX-Femto: pair", &code);
        let body = answer.split_once("\r\n\r\n").expect("body").1;
        let token = serde_json::from_str::<Value>(body).expect("token");
        let token = token["token"].as_str().expect("key").to_owned();
        (server, addr, token)
    }

    /// What the server answers to bytes sent as they are.
    fn raw(addr: &str, request: &str) -> String {
        let mut s = TcpStream::connect(addr).expect("connect");
        s.write_all(request.as_bytes()).expect("write");
        let mut answer = String::new();
        // A connection the server closes without an answer may be reset.
        let _ = s.read_to_string(&mut answer);
        answer
    }

    /// Each guard refuses alone: the request is otherwise one that gets its answer.
    #[test]
    fn each_guard_refuses_what_it_is_for() {
        let (_server, addr, token) = paired_server();
        let bearer = format!("Authorization: Bearer {token}\r\n");
        let ask = |host: &str, more: &str| {
            raw(
                &addr,
                &format!("GET /api/v1/guest HTTP/1.1\r\nHost: {host}\r\n{more}\r\n"),
            )
        };
        let port = addr.split_once(':').expect("port").1;
        for host in [
            addr.clone(),
            format!("{LOCAL_NAME}:{port}"),
            format!("localhost:{port}"),
        ] {
            let answer = ask(&host, &bearer);
            assert!(answer.starts_with("HTTP/1.1 200"), "{host}: {answer}");
        }
        // Another name for this address: DNS rebinding.
        for host in ["rebound.example", "rebound.example:8647", "", "127.0.0.1"] {
            let answer = ask(host, &bearer);
            assert!(answer.starts_with("HTTP/1.1 403"), "{host}: {answer}");
        }
        for more in [
            "Origin: https://example.net\r\n",
            "Origin: null\r\n",
            "Transfer-Encoding: chunked\r\n",
            "Content-Length: 0\r\nContent-Length: 1\r\n",
        ] {
            let answer = ask(&addr, &format!("{bearer}{more}"));
            assert!(answer.starts_with("HTTP/1.1 403"), "{more}: {answer}");
        }
        for wrong in [
            String::new(),
            "Authorization: Bearer \r\n".into(),
            format!("Authorization: Bearer {}\r\n", &token[1..]),
            format!("Authorization: {token}\r\n"),
        ] {
            assert!(ask(&addr, &wrong).starts_with("HTTP/1.1 403"), "{wrong}");
        }
        // Too long a head is not even answered.
        let long = format!(
            "{bearer}X-Long: {}\r\n",
            "x".repeat(femtochess_http_server::LONGEST)
        );
        assert_eq!(ask(&addr, &long), "");
    }

    #[test]
    fn live_updates_need_a_token_and_an_origin() {
        let (_server, addr, token) = paired_server();
        let socket = |path: &str, token: &str, origin: &str, version: &str| {
            let mut s = TcpStream::connect(&addr).expect("connect");
            write!(
                s,
                "GET /api/v1/{path} HTTP/1.1\r\nHost: {addr}\r\n{origin}Upgrade: websocket\r\n\
                 Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
                 Sec-WebSocket-Version: {version}\r\nSec-WebSocket-Protocol: {token}\r\n\r\n"
            )
            .expect("write");
            let mut start = [0; 12];
            s.read_exact(&mut start).expect("answer");
            String::from_utf8_lossy(&start).into_owned()
        };
        let open =
            |token: &str, origin: &str, version: &str| socket("live", token, origin, version);
        let origin = format!("Origin: http://{addr}\r\n");
        assert_eq!(open(&token, &origin, "13"), "HTTP/1.1 101");
        assert_eq!(open(&token, "", "13"), "HTTP/1.1 403");
        assert_eq!(open("another", &origin, "13"), "HTTP/1.1 403");
        assert_eq!(open(&token, &origin, "8"), "HTTP/1.1 403");
        let guest = http(
            &addr,
            &format!("GET /api/v1/guest HTTP/1.1\r\nAuthorization: Bearer {token}"),
            "",
        );
        let data: Value =
            serde_json::from_str(guest.split_once("\r\n\r\n").expect("body").1).expect("key");
        let guest = data["token"].as_str().expect("a spectator link");
        let club = "Origin: http://192.168.10.2:8647\r\n";
        assert_eq!(open(guest, club, "13"), "HTTP/1.1 403");
        assert_eq!(socket("club", &token, club, "13"), "HTTP/1.1 403");
        assert_eq!(socket("club", &token, &origin, "13"), "HTTP/1.1 403");
        assert_eq!(
            socket("club", guest, "Origin: http://example.net:8647\r\n", "13"),
            "HTTP/1.1 403"
        );
        assert_eq!(socket("club", guest, club, "13"), "HTTP/1.1 101");
    }

    /// Every answer has the same protection, a file of the card's included.
    #[test]
    fn a_downloaded_game_has_the_same_headers_as_a_page() {
        let root = std::env::temp_dir().join(key().expect("folder"));
        std::fs::create_dir_all(root.join("games")).expect("folder");
        std::fs::write(root.join("games/a.pgn"), b"1. e4 *").expect("game");
        let listener = TcpListener::bind("127.0.0.1:0").expect("port");
        let addr = listener.local_addr().expect("address");
        let reader = thread::spawn(move || {
            let mut answer = String::new();
            let mut s = TcpStream::connect(addr).expect("connect");
            s.read_to_string(&mut answer).expect("answer");
            answer
        });
        let (s, _) = listener.accept().expect("connection");
        let file = library::open(
            Some(&FolderFiles::new(root.clone())),
            Folder::Games,
            "a.pgn",
        )
        .map(Content::games);
        http::answer(&s, file).expect("sent");
        drop(s);
        let answer = reader.join().expect("reader");
        for wanted in ["nosniff", "Content-Security-Policy", "Content-Length: 7"] {
            assert!(answer.contains(wanted), "{answer}");
        }
        assert!(answer.ends_with("\r\n\r\n1. e4 *"));
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    /// Whoever opens connections and says nothing, or takes no answer, keeps nobody waiting.
    #[test]
    fn a_slow_stranger_does_not_hold_the_others_up() {
        let (_server, addr, token) = paired_server();
        let mut silent = Vec::new();
        for start in ["", "GET / HT", "GET /chess.js HTTP/1.1\r\nHost: "] {
            for _ in 0..4 {
                let mut s = TcpStream::connect(&addr).expect("connect");
                s.write_all(start.as_bytes()).expect("write");
                silent.push(s);
            }
        }
        // These ask for a page and never read it.
        for _ in 0..4 {
            let mut s = TcpStream::connect(&addr).expect("connect");
            write!(s, "GET /chess.js HTTP/1.1\r\nHost: {addr}\r\n\r\n").expect("write");
            silent.push(s);
        }
        let started = Instant::now();
        for _ in 0..5 {
            let answer = http(
                &addr,
                &format!("GET /api/v1/guest HTTP/1.1\r\nAuthorization: Bearer {token}"),
                "",
            );
            assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
        }
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "{:?}",
            started.elapsed()
        );
    }

    /// A page's file arrives whole, whatever its size, and only once. What the board says of the
    /// game is never kept.
    #[test]
    fn a_page_is_sent_whole_and_once() {
        let (_server, addr, token) = paired_server();
        let ask = |path: &str, more: &str| {
            let mut s = TcpStream::connect(&addr).expect("connect");
            write!(s, "GET {path} HTTP/1.1\r\nHost: {addr}\r\n{more}\r\n").expect("write");
            let mut answer = Vec::new();
            s.read_to_end(&mut answer).expect("answer");
            let end = answer
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .expect("head")
                + 4;
            let body = answer.split_off(end);
            (String::from_utf8(answer).expect("text"), body)
        };
        let line = |head: &str, name: &str| {
            let line = head.lines().find_map(|line| line.strip_prefix(name));
            line.map(str::to_owned)
        };
        let (head, body) = ask("/chess.js", "");
        assert_eq!(
            line(&head, "Content-Length: "),
            Some(body.len().to_string())
        );
        assert!(body.len() > 10_000);
        assert_eq!(line(&head, "Cache-Control: ").as_deref(), Some("no-cache"));
        let tag = line(&head, "ETag: ").expect("a tag");
        let (head, body) = ask("/chess.js", &format!("If-None-Match: {tag}\r\n"));
        assert!(head.starts_with("HTTP/1.1 304"), "{head}");
        assert!(body.is_empty());
        let (head, _) = ask(
            "/api/v1/guest",
            &format!("Authorization: Bearer {token}\r\n"),
        );
        assert_eq!(line(&head, "Cache-Control: ").as_deref(), Some("no-store"));
        assert_eq!(line(&head, "ETag: "), None);
    }

    #[test]
    fn library_pages_skip_unrelated_files_and_reject_bad_roms() {
        let root = std::env::temp_dir().join(key().expect("folder"));
        let games = root.join("games");
        std::fs::create_dir_all(&games).expect("folder");
        for i in 0..67 {
            std::fs::write(games.join(format!("game{i}.PGN")), b"1. e4 *").expect("game");
        }
        for name in [".hidden.pgn", "index.txt", "a.pgn.part"] {
            std::fs::write(games.join(name), b"hidden").expect("hidden");
        }
        let mut names = vec![];
        for (start, count) in [(0, 64), (64, 3), (128, 0)] {
            let page = library::list(Some(&FolderFiles::new(root.clone())), Folder::Games, start)
                .expect("list");
            assert_eq!(page.len(), count);
            names.extend(page);
        }
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 67);

        let stop = AtomicBool::new(false);
        let set = femtochess_romset::KNOWN[0].set;
        let size = femtochess_romset::set_files(set)
            .map(|chip| chip.size)
            .sum();
        assert_eq!(
            library::install_rom(
                Some(&FolderFiles::new(root.clone())),
                set,
                size,
                &mut io::repeat(0),
                &stop
            ),
            Err(WebError::InvalidRom)
        );
        assert_eq!(
            std::fs::read_dir(root.join("engines/retro"))
                .expect("rom folder")
                .count(),
            0
        );
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    /// The code of a refusal.
    fn code(answer: &str) -> Value {
        let (_, body) = answer.split_once("\r\n\r\n").expect("a head and a body");
        let body: Value = serde_json::from_str(body).expect("a refusal should be JSON");
        body["code"].clone()
    }

    #[test]
    fn a_refusal_says_why() {
        let (_server, addr, token) = paired_server();
        let ask = |request: &str, body: &str| {
            let request = format!("{request} HTTP/1.1\r\nAuthorization: Bearer {token}");
            http(&addr, &request, body)
        };
        let long = format!(r#"{{"isLegal":{{"fen":"{}"}}}}"#, " ".repeat(2000));
        for (request, body, status, why) in [
            ("GET /api/v1/games", "", 400, "notUnderstood"),
            ("GET /api/v1/personal?kind=wifi", "", 400, "notUnderstood"),
            ("GET /api/v1/personal?kind=roms", "", 409, "noCard"),
            (
                "GET /api/v1/file?folder=games&name=../a.pgn",
                "",
                400,
                "invalidFileName",
            ),
            (
                "GET /api/v1/file?folder=games&name=a.pgn",
                "",
                409,
                "noCard",
            ),
            ("POST /api/v1/ask", "", 400, "notUnderstood"),
            ("POST /api/v1/ask", r#""undo""#, 400, "notUnderstood"),
            ("POST /api/v1/ask", &long, 413, "fileTooLarge"),
            // The application of these tests answers nothing.
            ("POST /api/v1/ask", r#""progress""#, 503, "noAnswer"),
        ] {
            let answer = ask(request, body);
            assert!(
                answer.starts_with(&format!("HTTP/1.1 {status} ")),
                "{request}: {answer}"
            );
            assert_eq!(code(&answer), why, "{request}");
        }
        assert!(ask("GET /api/v1/nothing", "").starts_with("HTTP/1.1 404"));
        assert!(ask("PUT /api/v1/games", "").starts_with("HTTP/1.1 404"));
        let stranger = http(&addr, "POST /api/v1/command HTTP/1.1", "{}");
        assert_eq!(code(&stranger), "accessEnded");
    }

    /// A browser still sends its file when the board already knows that it does not want it.
    #[test]
    fn a_refused_file_leaves_time_to_read_why() {
        let (_server, addr, token) = paired_server();
        let games = "1. e4 e5 *\n".repeat(200_000);
        for (address, why) in [
            ("games?as=import&name=a%2Fb", "noCard"),
            ("record?name=settings.toml", "fileTooLarge"),
        ] {
            let request =
                format!("POST /api/v1/{address} HTTP/1.1\r\nAuthorization: Bearer {token}");
            assert_eq!(code(&http(&addr, &request, &games)), why, "{address}");
        }
    }

    #[test]
    fn the_screen_and_the_pairing_endpoint_both_retire_an_expired_code() {
        let pin = "1234567890";
        let server = Server::start_with_code(
            &StdThreads,
            [127, 0, 0, 1].into(),
            0,
            None,
            pin.into(),
            Instant::now(),
        )
        .expect("a loopback server");
        assert!(server.pairing_code().is_none());
        let addr = server
            .address
            .trim_start_matches("http://")
            .trim_end_matches('/');
        let pair = "POST /api/v1/pair HTTP/1.1\r\nX-Femto: pair";
        assert!(http(addr, pair, pin).starts_with("HTTP/1.1 403"));
        assert!(!server.paired());
    }

    #[test]
    fn six_wrong_pins_lock_pairing_until_restart() {
        let server = Server::start(&StdThreads, [127, 0, 0, 1].into(), 0, None).expect("server");
        let addr = server
            .address
            .trim_start_matches("http://")
            .trim_end_matches('/');
        let pair = "POST /api/v1/pair HTTP/1.1\r\nX-Femto: pair";
        let code = server.pairing_code().expect("pin").to_string();
        for _ in 0..6 {
            assert!(http(addr, pair, "xxxxxxxxxx").starts_with("HTTP/1.1 403"));
        }
        assert!(http(addr, pair, &code).starts_with("HTTP/1.1 403"));
        assert!(server.pairing_code().is_none());
    }

    #[test]
    fn pgn_upload_is_atomic() {
        let dir = std::env::temp_dir().join(key().expect("folder"));
        let stop = AtomicBool::new(false);
        let upload = |name: &str, n: usize, mut data: &[u8]| {
            let import = Upload::Import { name: name.into() };
            library::upload(
                Some(&FolderFiles::new(dir.clone())),
                Folder::Games,
                &import,
                n,
                &mut data,
                &stop,
            )
        };
        let data = b"[White \"Alice\"]\n\n1. e4 e5 *\n\n[White \"Bob\"]\n\n1. d4 *\n";
        assert_eq!(
            upload("../x", data.len(), data),
            Err(WebError::InvalidFileName)
        );
        assert_eq!(
            upload("x", data.len() + 1, data),
            Err(WebError::TransferFailed)
        );
        assert_eq!(
            library::list(Some(&FolderFiles::new(dir.clone())), Folder::Games, 0),
            Ok(vec![])
        );
        assert_eq!(upload("abc", data.len(), data).expect("ok").games, 2);
        assert_eq!(
            std::fs::read_dir(dir.join("games")).expect("dir").count(),
            1
        );
        std::fs::remove_dir_all(dir).expect("cleanup");
    }
}
