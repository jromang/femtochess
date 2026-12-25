//! One local HTTP worker and a bounded set of read-only WebSocket streams.
//! Only the application thread owns the game. It services at most one command per tick.
mod connection;
mod library;
mod personal;
use connection::{Asked, Connections};
use library::{Collection, Upload};
pub use personal::{RecordData, StagedRecord};
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    net::{IpAddr, TcpListener, TcpStream},
    path::PathBuf,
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
const TIMEOUT: Duration = Duration::from_secs(3);
const HEADER: usize = 4096;
const MAX_COMMAND: usize = 8192;

#[derive(Debug)]
pub struct Request {
    pub action: Value,
    pub restore: Option<StagedRecord>,
    pub opening: Option<femtochess_core::repertoire::Tree>,
    pub spectator: bool,
    reply: SyncSender<Value>,
    deadline: Instant,
}
impl Request {
    /// How long the application has to answer.
    const PATIENCE: Duration = Duration::from_secs(1);

    /// A browser's request, a paired one's or a spectator's, and where its answer comes.
    pub fn new(action: Value, spectator: bool) -> (Request, Receiver<Value>) {
        let (reply, answer) = mpsc::sync_channel(1);
        let request = Request {
            action,
            restore: None,
            opening: None,
            spectator,
            reply,
            deadline: Instant::now() + Request::PATIENCE,
        };
        (request, answer)
    }

    pub fn respond(self, value: Value) {
        let _ = self.reply.try_send(value);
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
fn key() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| io::Error::other("random source"))?;
    Ok(format!("{:032x}", u128::from_be_bytes(bytes)))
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
    pub fn start(ip: IpAddr, port: u16, card: Option<PathBuf>) -> io::Result<Self> {
        Self::start_with(ip, port, card, |run| {
            thread::Builder::new()
                .name("web".into())
                .stack_size(1024 * 1024)
                .spawn(run)
                .map(drop)
        })
    }

    /// The host chooses the worker's stack memory and scheduling policy.
    pub fn start_with(
        ip: IpAddr,
        port: u16,
        card: Option<PathBuf>,
        spawn: impl FnOnce(Box<dyn FnOnce() + Send>) -> io::Result<()>,
    ) -> io::Result<Self> {
        let socket_error = |e| io::Error::other(format!("TCP {port} · {e}"));
        let listener = TcpListener::bind((ip, port)).map_err(socket_error)?;
        listener.set_nonblocking(true).map_err(socket_error)?;
        let addr = listener.local_addr().map_err(socket_error)?;
        let (tx, requests) = mpsc::sync_channel(2);
        let stop = Arc::new(AtomicBool::new(false));
        let paired = Arc::new(AtomicBool::new(false));
        let locked = Arc::new(AtomicBool::new(false));
        let code = key()?[..10].to_string();
        let until = Instant::now() + Duration::from_secs(180);
        let worker = Worker {
            code: code.clone(),
            owner: key()?,
            guest: key()?,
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
        spawn(Box::new(move || worker.run(listener)))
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
struct Worker {
    owner: String,
    guest: String,
    code: String,
    until: Instant,
    tries: u8,
    paired: Arc<AtomicBool>,
    locked: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    tx: SyncSender<Request>,
    card: Option<PathBuf>,
    clients: Vec<(WebSocket<TcpStream>, bool)>,
    connections: Connections,
}
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
/// Whether two secrets are the same, in a time that does not tell where they differ.
fn same(a: &str, b: &str) -> bool {
    bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}

/// An answer's head: the browser guesses no type, keeps nothing, and runs our own scripts alone.
fn head(status: &str, mime: &str, length: u64, gzip: bool) -> Vec<u8> {
    let encoding = if gzip {
        "Content-Encoding: gzip\r\n"
    } else {
        ""
    };
    format!(
        "HTTP/1.1 {status}\r\nConnection: close\r\nCache-Control: no-store\r\n\
         Content-Type: {mime}\r\nContent-Length: {length}\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'self'; connect-src 'self' https:; \
         frame-ancestors 'none'; object-src 'none'; base-uri 'none'\r\n{encoding}\r\n"
    )
    .into_bytes()
}

fn reply(s: &mut TcpStream, status: &str, mime: &str, data: &[u8]) -> io::Result<()> {
    s.write_all(&head(status, mime, data.len() as u64, false))?;
    s.write_all(data)
}
fn result(s: &mut TcpStream, v: Value) -> io::Result<()> {
    reply(
        s,
        if v.is_null() {
            "409 Conflict"
        } else {
            "200 OK"
        },
        "application/json",
        v.to_string().as_bytes(),
    )
}
fn deny(s: &mut TcpStream) -> io::Result<()> {
    reply(s, "403 Forbidden", "text/plain", b"Access denied")
}
struct Transfer<'a, R> {
    reader: R,
    deadline: Instant,
    stop: &'a AtomicBool,
}
impl<R: Read> Read for Transfer<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.stop.load(Ordering::Acquire) || Instant::now() >= self.deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.reader.read(buf)
    }
}

struct Head<'a> {
    method: &'a str,
    path: &'a str,
    headers: &'a [httparse::Header<'a>],
}
impl Head<'_> {
    fn get(&self, key: &str) -> &str {
        self.headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case(key))
            .and_then(|h| std::str::from_utf8(h.value).ok())
            .unwrap_or("")
    }
}
impl Worker {
    fn ask(&self, action: Value, spectator: bool) -> Value {
        self.send(action, spectator, None)
    }
    fn send(&self, action: Value, spectator: bool, restore: Option<StagedRecord>) -> Value {
        // Read and validate the repertoire on the HTTP worker, away from clock ticks.
        let opening = if !spectator && action["op"] == "trainOpening" {
            let Ok(tree) = library::opening(self.card.as_deref(), &action) else {
                return Value::Null;
            };
            Some(tree)
        } else {
            None
        };
        let (mut request, answer) = Request::new(action, spectator);
        request.restore = restore;
        request.opening = opening;
        if self.tx.try_send(request).is_err() {
            return Value::Null;
        }
        answer.recv_timeout(Request::PATIENCE).unwrap_or_default()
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
                Err(_) if self.connections.is_sending() => Duration::from_millis(3),
                Err(_) => Duration::from_millis(25),
            };
            if let Some(asked) = self.connections.advance() {
                let _ = self.handle(asked);
            } else if !pause.is_zero() {
                thread::sleep(pause);
            }
            if !self.clients.is_empty() && Instant::now() >= update {
                for guest in [false, true] {
                    if !self.clients.iter().any(|c| c.1 == guest) {
                        continue;
                    }
                    let state = self.ask(json!({"op":"state"}), guest);
                    if state.is_null() {
                        continue;
                    }
                    let msg = Message::text(state.to_string());
                    self.clients.retain_mut(|(ws, g)| {
                        if *g != guest {
                            return true;
                        }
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
    #[expect(clippy::too_many_lines, reason = "to be split by #293")]
    fn handle(&mut self, asked: Asked) -> io::Result<()> {
        let Asked {
            stream: mut s,
            read: buf,
            end,
        } = asked;
        let used = buf.len();
        let mut headers = [httparse::EMPTY_HEADER; 40];
        let mut req = httparse::Request::new(&mut headers);
        if req.parse(&buf[..end]).map_err(|_| invalid())?.is_partial() {
            return Err(invalid());
        }
        let h = Head {
            method: req.method.ok_or_else(invalid)?,
            path: req.path.ok_or_else(invalid)?,
            headers: req.headers,
        };
        let host = h.get("host");
        let origin = h.get("origin");
        let local = s.local_addr()?;
        if !(host == local.to_string()
            || host == format!("femtochess.local:{}", local.port())
            || (local.ip().is_loopback() && host == format!("localhost:{}", local.port())))
            || (!origin.is_empty() && origin != format!("http://{host}"))
            || !h.get("transfer-encoding").is_empty()
            || h.headers
                .iter()
                .filter(|x| x.name.eq_ignore_ascii_case("content-length"))
                .count()
                > 1
        {
            return deny(&mut s);
        }
        macro_rules! asset {
            ($name:literal,$mime:literal) => {{
                let body = include_bytes!(concat!(env!("OUT_DIR"), "/", $name));
                let head = head("200 OK", $mime, body.len() as u64, true);
                return self.connections.send(s, head, body);
            }};
        }
        if h.method == "GET" {
            match h.path {
                "/" => asset!("index.html", "text/html; charset=utf-8"),
                "/pieces.svg" => asset!("pieces.svg", "image/svg+xml"),
                "/pieces.LICENSE" => asset!("pieces.LICENSE", "text/plain"),
                "/icon.svg" => asset!("icon.svg", "image/svg+xml"),
                "/sources.js" => asset!("sources.js", "text/javascript"),
                "/roms.js" => asset!("roms.js", "text/javascript"),
                "/roms.json" => asset!("roms.json", "application/json"),
                "/hash.min.js" => asset!("hash.min.js", "text/javascript"),
                "/hash.LICENSE" => asset!("hash.LICENSE", "text/plain"),
                "/theme.css" => asset!("theme.css", "text/css"),
                "/simple.min.css" => asset!("simple.min.css", "text/css"),
                "/backup.js" => asset!("backup.js", "text/javascript"),
                "/repertoire.js" => asset!("repertoire.js", "text/javascript"),
                "/pgn.js" => asset!("pgn.js", "text/javascript"),
                "/stats.js" => asset!("stats.js", "text/javascript"),
                "/training.js" => asset!("training.js", "text/javascript"),
                "/review.js" => asset!("review.js", "text/javascript"),
                "/puzzles.js" => asset!("puzzles.js", "text/javascript"),
                "/personal.js" => asset!("personal.js", "text/javascript"),
                "/variations.js" => asset!("variations.js", "text/javascript"),
                "/position.js" => asset!("position.js", "text/javascript"),
                "/app.js" => asset!("app.js", "text/javascript"),
                "/locale.js" => asset!("locale.js", "text/javascript"),
                "/chess.js" => asset!("chess.js", "text/javascript"),
                "/chess.LICENSE" => asset!("chess.LICENSE", "text/plain"),
                "/simple.LICENSE" => asset!("simple.LICENSE", "text/plain"),
                _ => (),
            }
        }
        if h.method == "GET" && h.path == "/api/v1/live" {
            let token = h.get("sec-websocket-protocol");
            let guest = same(token, &self.guest);
            let k = h.get("sec-websocket-key");
            if self.clients.len() >= 4
                || (!guest && !same(token, &self.owner))
                || origin.is_empty()
                || !h.get("upgrade").eq_ignore_ascii_case("websocket")
                || k.len() != 24
                || h.get("sec-websocket-version") != "13"
            {
                return deny(&mut s);
            }
            write!(
                s,
                "HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Protocol: {token}\r\nSec-WebSocket-Accept: {}\r\n\r\n",
                tungstenite::handshake::derive_accept_key(k.as_bytes())
            )?;
            s.set_nonblocking(true)?;
            let config = WebSocketConfig::default()
                .read_buffer_size(512)
                .write_buffer_size(0)
                .max_write_buffer_size(32768)
                .max_message_size(Some(128))
                .max_frame_size(Some(128));
            self.clients.push((
                WebSocket::from_raw_socket(s, Role::Server, Some(config)),
                guest,
            ));
            return Ok(());
        }
        let length = h.get("content-length").parse::<usize>().unwrap_or(0);
        let reader = (&buf[end..used]).chain(&s).take(length as u64);
        let mut body = Transfer {
            reader,
            deadline: Instant::now() + Duration::from_secs(90),
            stop: &self.stop,
        };
        if h.method == "POST" && h.path == "/api/v1/pair" {
            if h.get("x-femto") != "pair"
                || self.tries >= 6
                || Instant::now() >= self.until
                || self.paired.load(Ordering::Acquire)
                || length != self.code.len()
            {
                return deny(&mut s);
            }
            // Not paired yet: no more patience than the few bytes of a code need.
            s.set_read_timeout(Some(Duration::from_millis(300)))?;
            let mut input = String::new();
            body.read_to_string(&mut input)?;
            if !same(&input, &self.code) {
                self.tries += 1;
                if self.tries >= 6 {
                    self.locked.store(true, Ordering::Release);
                }
                return deny(&mut s);
            }
            self.paired.store(true, Ordering::Release);
            return result(&mut s, json!({"token":self.owner}));
        }
        let bearer = h.get("authorization").strip_prefix("Bearer ");
        if !bearer.is_some_and(|token| same(token, &self.owner)) {
            return deny(&mut s);
        }
        let value = match (h.method, h.path) {
            ("GET", "/api/v1/guest") => json!({"token":self.guest}),
            ("GET", "/api/v1/pgn") => self.ask(json!({"op":"pgn"}), false),
            ("GET", "/api/v1/state") => self.ask(json!({"op":"state"}), false),
            ("GET", "/api/v1/settings") => self.ask(json!({"op":"settings"}), false),
            ("GET", "/api/v1/games" | "/api/v1/repertoires") => library::list(
                self.card.as_deref(),
                if h.path.ends_with("games") {
                    Collection::Games
                } else {
                    Collection::Repertoires
                },
                h.get("x-offset").parse().unwrap_or_default(),
            )
            .unwrap_or_default(),
            ("POST", "/api/v1/file") if length <= 512 => {
                let collection = match h.get("x-collection") {
                    "" | "games" => Collection::Games,
                    "repertoires" => Collection::Repertoires,
                    _ => return deny(&mut s),
                };
                let mut name = String::new();
                body.read_to_string(&mut name)?;
                return library::download(self.card.as_deref(), collection, &name, &mut s);
            }
            ("GET", "/api/v1/personal") => {
                personal::list(self.card.as_deref(), h.get("x-collection")).unwrap_or_default()
            }
            ("GET", "/api/v1/record") => {
                let kind = h.get("x-collection");
                if kind == "roms" && self.ask(json!({"op":"idle"}), false) != true {
                    return result(&mut s, Value::Null);
                }
                match personal::export(self.card.as_deref(), kind, h.get("x-name")) {
                    Ok(bytes) => {
                        return reply(&mut s, "200 OK", "application/octet-stream", &bytes);
                    }
                    Err(_) => Value::Null,
                }
            }
            ("POST", "/api/v1/record") if (1..=personal::MAX_RECORD).contains(&length) => {
                let mut text = String::new();
                body.read_to_string(&mut text)?;
                if text.len() != length || self.stop.load(Ordering::Acquire) {
                    return deny(&mut s);
                }
                match StagedRecord::prepare(self.card.as_deref(), h.get("x-name"), &text) {
                    Ok(staged) => self.send(Value::Null, false, Some(staged)),
                    Err(_) => Value::Null,
                }
            }
            ("POST", "/api/v1/rom") => {
                let name = h.get("x-name");
                if !self
                    .ask(json!({"op":"idle"}), false)
                    .as_bool()
                    .unwrap_or(false)
                {
                    return result(&mut s, Value::Null);
                }
                match library::install_rom(
                    self.card.as_deref(),
                    name,
                    length,
                    &mut body,
                    &self.stop,
                ) {
                    Ok(()) => self.ask(json!({"op":"refresh","value":name}), false),
                    Err(_) => Value::Null,
                }
            }
            ("POST", "/api/v1/games" | "/api/v1/repertoires") => {
                let dest = if h.path.ends_with("games") {
                    Collection::Games
                } else {
                    Collection::Repertoires
                };
                // A restore keeps the original UTF-8 filename so browser notes
                // stay attached. Only imports use randomised filenames.
                let restored;
                let original = h.get("x-original");
                if !original.is_empty()
                    && (!matches!(dest, Collection::Repertoires)
                        || h.get("x-restore-name").is_empty()
                        || self.ask(json!({"op":"editOpening"}), false) != true)
                {
                    return result(&mut s, Value::Null);
                }
                let target = match h.get("x-restore-name") {
                    "" => Upload::Import(h.get("x-name")),
                    encoded => {
                        if encoded.len() > 510
                            || !encoded.len().is_multiple_of(2)
                            || !encoded.bytes().all(|b| b.is_ascii_hexdigit())
                        {
                            return deny(&mut s);
                        }
                        let bytes = (0..encoded.len())
                            .step_by(2)
                            .map(|i| u8::from_str_radix(&encoded[i..i + 2], 16))
                            .collect::<Result<Vec<_>, _>>()
                            .map_err(|_| invalid())?;
                        restored = String::from_utf8(bytes).map_err(|_| invalid())?;
                        if original.is_empty() {
                            Upload::Restore(&restored)
                        } else {
                            Upload::Edit(&restored, original)
                        }
                    }
                };
                library::upload(
                    self.card.as_deref(),
                    dest,
                    target,
                    length,
                    &mut body,
                    &self.stop,
                )
                .unwrap_or_default()
            }
            ("POST", "/api/v1/action") if length <= MAX_COMMAND => {
                let mut data = vec![0; length];
                body.read_exact(&mut data)?;
                // All commands are flat objects. Bound nesting before serde recurses
                // on the small firmware stack, including malformed requests.
                if !flat_object(&data) {
                    return deny(&mut s);
                }
                let action: Value = serde_json::from_slice(&data).map_err(|_| invalid())?;
                if action["op"] == "refresh" {
                    return deny(&mut s);
                }
                self.ask(action, false)
            }
            _ => return reply(&mut s, "404 Not Found", "text/plain", b"Not found"),
        };
        result(&mut s, value)
    }
}

/// Whether `json` opens one object and nothing inside it. Braces and brackets within a string are
/// text: a file may be called `Najdorf [B90].pgn`.
fn flat_object(json: &[u8]) -> bool {
    let (mut opened, mut in_string, mut escaped) = (0, false, false);
    for &byte in json {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if in_string => escaped = true,
            b'"' => in_string = !in_string,
            b'{' | b'[' if !in_string => opened += 1,
            _ => {}
        }
    }
    opened == 1 && json.trim_ascii_start().starts_with(b"{")
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let err = Server::start_with(ip, port, None, |_| panic!("no worker on bind failure"))
            .unwrap_err();
        assert!(err.to_string().contains(&format!("TCP {port}")));
        drop(listener);
        let err =
            Server::start_with(ip, port, None, |_| Err(io::Error::other("no stack"))).unwrap_err();
        assert!(err.to_string().contains("Web task"));
        let _retry = Server::start(ip, port, None).unwrap();
    }

    #[test]
    fn a_flat_object_may_hold_brackets_in_its_strings() {
        for flat in [
            r#"{"op":"state"}"#,
            r#" {"op":"trainOpening","file":"Najdorf [B90].pgn"}"#,
            r#"{"name":"{[}] and \"[\" and \\"}"#,
        ] {
            assert!(flat_object(flat.as_bytes()), "{flat}");
            assert!(serde_json::from_str::<Value>(flat).is_ok(), "{flat}");
        }
        for nested in [
            r#"{"a":{}}"#,
            r#"{"a":[1]}"#,
            r#"{"a":"\\","b":[1]}"#,
            "[1]",
            "[[[[",
            r#""{""#,
            "",
        ] {
            assert!(!flat_object(nested.as_bytes()), "{nested}");
        }
    }

    #[test]
    fn pair_once_and_protect_games() {
        let server = Server::start([127, 0, 0, 1].into(), 0, None).expect("server");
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
        assert!(
            http(
                addr,
                &format!(
                    "GET /api/v1/games HTTP/1.1\r\nAuthorization: Bearer {}",
                    guest["token"].as_str().expect("key")
                ),
                ""
            )
            .starts_with("HTTP/1.1 403")
        );
    }
    /// A paired server, and its address for the requests' `Host`.
    fn paired_server() -> (Server, String, String) {
        let server = Server::start([127, 0, 0, 1].into(), 0, None).expect("server");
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
            format!("femtochess.local:{port}"),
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
        let long = format!("{bearer}X-Long: {}\r\n", "x".repeat(HEADER));
        assert_eq!(ask(&addr, &long), "");
    }

    #[test]
    fn live_updates_need_a_token_and_an_origin() {
        let (_server, addr, token) = paired_server();
        let open = |token: &str, origin: &str, version: &str| {
            let mut s = TcpStream::connect(&addr).expect("connect");
            write!(
                s,
                "GET /api/v1/live HTTP/1.1\r\nHost: {addr}\r\n{origin}Upgrade: websocket\r\n\
                 Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
                 Sec-WebSocket-Version: {version}\r\nSec-WebSocket-Protocol: {token}\r\n\r\n"
            )
            .expect("write");
            let mut start = [0; 12];
            s.read_exact(&mut start).expect("answer");
            String::from_utf8_lossy(&start).into_owned()
        };
        let origin = format!("Origin: http://{addr}\r\n");
        assert_eq!(open(&token, &origin, "13"), "HTTP/1.1 101");
        assert_eq!(open(&token, "", "13"), "HTTP/1.1 403");
        assert_eq!(open("another", &origin, "13"), "HTTP/1.1 403");
        assert_eq!(open(&token, &origin, "8"), "HTTP/1.1 403");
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
        let (mut s, _) = listener.accept().expect("connection");
        library::download(Some(&root), Collection::Games, "a.pgn", &mut s).expect("sent");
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
        for start in ["", "GET / HT", "GET /app.js HTTP/1.1\r\nHost: "] {
            for _ in 0..4 {
                let mut s = TcpStream::connect(&addr).expect("connect");
                s.write_all(start.as_bytes()).expect("write");
                silent.push(s);
            }
        }
        // These ask for a page and never read it.
        for _ in 0..4 {
            let mut s = TcpStream::connect(&addr).expect("connect");
            write!(s, "GET /app.js HTTP/1.1\r\nHost: {addr}\r\n\r\n").expect("write");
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

    /// A page's file arrives whole, whatever its size.
    #[test]
    fn a_page_is_sent_whole() {
        let (_server, addr, _) = paired_server();
        let mut s = TcpStream::connect(&addr).expect("connect");
        write!(s, "GET /app.js HTTP/1.1\r\nHost: {addr}\r\n\r\n").expect("write");
        let mut answer = Vec::new();
        s.read_to_end(&mut answer).expect("answer");
        let end = answer
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("head")
            + 4;
        let sent: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app.js"));
        assert_eq!(&answer[end..], sent);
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
            let page = library::list(Some(&root), Collection::Games, start).expect("list");
            let page = page.as_array().expect("page");
            assert_eq!(page.len(), count);
            names.extend(
                page.iter()
                    .map(|name| name.as_str().expect("file").to_owned()),
            );
        }
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 67);

        let stop = AtomicBool::new(false);
        let set = femtochess_retro::rom::KNOWN[0].set;
        let size = femtochess_retro::rom::set_files(set)
            .map(|chip| chip.size)
            .sum();
        assert!(library::install_rom(Some(&root), set, size, &mut io::repeat(0), &stop).is_err());
        assert_eq!(
            std::fs::read_dir(root.join("engines/retro"))
                .expect("rom folder")
                .count(),
            0
        );
        std::fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn six_wrong_pins_lock_pairing_until_restart() {
        let server = Server::start([127, 0, 0, 1].into(), 0, None).expect("server");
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
            library::upload(
                Some(&dir),
                Collection::Games,
                Upload::Import(name),
                n,
                &mut data,
                &stop,
            )
        };
        let data = b"[White \"Alice\"]\n\n1. e4 e5 *\n\n[White \"Bob\"]\n\n1. d4 *\n";
        assert!(upload("../x", data.len(), data).is_err());
        assert!(upload("x", data.len() + 1, data).is_err());
        assert_eq!(
            library::list(Some(&dir), Collection::Games, 0).expect("list"),
            json!([])
        );
        assert_eq!(upload("abc", data.len(), data).expect("ok")["games"], 2);
        assert_eq!(
            std::fs::read_dir(dir.join("games")).expect("dir").count(),
            1
        );
        std::fs::remove_dir_all(dir).expect("cleanup");
    }
}
