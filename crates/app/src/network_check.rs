//! Exercise the local services together without a card, Wi-Fi credentials or a Lichess account.
//! Run from a diagnostic worker, never the application's event loop.

use std::io::{self, Error, Write as _};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use femtochess_lichess::{client::Client, signin};
use femtochess_platform::{Http, HttpRequest, HttpResponse, SystemClock, Threads};
use femtochess_ui_model::Language;
use femtochess_web::Server;
use femtochess_wifi::portal::{Portal, Progress, Visit};

const WAIT: Duration = Duration::from_secs(10);
const PAIR: &str = "POST /api/v1/pair HTTP/1.1\r\nX-Femto: pair";

/// Use the board's ports in the isolated emulator. Host tests run in parallel and
/// cannot assume the system's HTTP port is free or available to this user.
fn port(board: u16) -> u16 {
    if cfg!(target_os = "espidf") { board } else { 0 }
}

struct Endpoint {
    address: SocketAddr,
    host: String,
    path: String,
}

impl Endpoint {
    fn new(url: &str) -> io::Result<Self> {
        let (host, tail) = url
            .strip_prefix("http://")
            .and_then(|s| s.split_once('/'))
            .ok_or_else(|| Error::other("missing listener address"))?;
        let address = match host.parse::<SocketAddr>() {
            Ok(address) => address,
            // The captive portal omits the standard HTTP port.
            Err(_) => SocketAddr::new(host.parse().map_err(Error::other)?, 80),
        };
        Ok(Self {
            address,
            host: host.into(),
            path: format!("/{tail}"),
        })
    }

    fn send(&self, request: &str, body: &str) -> io::Result<TcpStream> {
        let mut stream = TcpStream::connect_timeout(&self.address, WAIT)?;
        stream.set_read_timeout(Some(WAIT))?;
        stream.set_write_timeout(Some(WAIT))?;
        write!(
            stream,
            "{request}\r\nHost: {}\r\nContent-Length: {}\r\n\r\n{body}",
            self.host,
            body.len()
        )?;
        Ok(stream)
    }

    fn page(&self) -> io::Result<TcpStream> {
        self.send(&format!("GET {} HTTP/1.1", self.path), "")
    }
}

fn response(stream: TcpStream, status: u16) -> io::Result<Vec<u8>> {
    let bytes = femtochess_bounded::read_whole(stream, "local HTTP reply", 64 * 1024)
        .map_err(Error::other)?;
    if !bytes.starts_with(format!("HTTP/1.1 {status} ").as_bytes()) {
        return Err(Error::other(format!("expected HTTP {status}")));
    }
    Ok(bytes)
}

struct Offline;
impl Http for Offline {
    fn send(&self, _: &HttpRequest<'_>) -> io::Result<HttpResponse> {
        Err(Error::other("no external requests in the network check"))
    }
}

fn setup_pages(portal: &mut Portal, login: &mut signin::SignIn) -> io::Result<()> {
    let progress = Progress::Choosing {
        networks: Vec::new(),
        failed: None,
    };
    // Queue both requests before serving either. The redirect must stay local to
    // this check. Following it would take the browser to the real sign-in flow.
    let setup = Endpoint::new(&portal.address())?.page()?;
    let sign_in = Endpoint::new(&login.address())?.page()?;
    if portal.serve(&progress, Duration::ZERO) != [Visit::Seen] {
        return Err(Error::other("setup page did not register a visit"));
    }
    response(setup, 200)?;
    let client = Client::new(Arc::new(Offline), Arc::new(SystemClock::new()));
    if login.serve(&client, Duration::ZERO).is_some() {
        return Err(Error::other("unexpected sign-in result"));
    }
    let reply = response(sign_in, 302)?;
    let location = format!("Location: {}", login.authorize_url());
    if !reply
        .split(|b| *b == b'\r')
        .any(|line| line.strip_prefix(b"\n") == Some(location.as_bytes()))
    {
        return Err(Error::other("incorrect sign-in destination"));
    }
    Ok(())
}

#[derive(serde::Deserialize)]
struct Key {
    token: String,
}

fn pair(web: &Endpoint, server: &Server) -> io::Result<Key> {
    let pin = server
        .pairing_code()
        .ok_or_else(|| Error::other("missing code"))?;
    let answer = response(web.send(PAIR, pin)?, 200)?;
    let text = std::str::from_utf8(&answer).map_err(Error::other)?;
    let (_, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| Error::other("missing pairing body"))?;
    let key = serde_json::from_str(body)?;
    if !server.paired() || server.pairing_code().is_some() {
        return Err(Error::other("pairing code still active"));
    }
    response(web.send(PAIR, pin)?, 403)?;
    Ok(key)
}

/// Check the IP fallback and the mDNS host header on the selected interface.
/// No credential, URL fragment or HTTP body goes into the diagnostic log.
pub fn check(threads: &dyn Threads, ip: IpAddr) -> io::Result<()> {
    let mut portal = Portal::start(ip, port(femtochess_wifi::service::PORT), Language::En)?;
    let mut login = signin::SignIn::start(ip, port(signin::PORT), Language::En)?;
    let server = Server::start(threads, ip, port(femtochess_web::PORT), None)?;
    let mut web = Endpoint::new(&server.address)?;
    response(web.page()?, 200)?;
    log::info!("emu: FemtoChess Web, its page: HTTP/1.1 200");
    response(web.send("GET /api/v1/state HTTP/1.1", "")?, 403)?;
    web.host = format!("{}:{}", femtochess_web::LOCAL_NAME, web.address.port());
    let key = pair(&web, &server)?;
    log::info!("emu: FemtoChess Web, a pairing: HTTP/1.1 200");
    setup_pages(&mut portal, &mut login)?;
    // Readers are served by the Web worker without calling into a game session.
    let request = format!(
        "GET /api/v1/readers HTTP/1.1\r\nAuthorization: Bearer {}",
        key.token
    );
    response(web.send(&request, "")?, 200)?;
    drop(server);
    // The old worker releases its listener asynchronously. A new service on a
    // free port must reject the old key even if that shutdown is still running.
    let replacement = Server::start(threads, ip, 0, None)?;
    let fresh = Endpoint::new(&replacement.address)?;
    response(fresh.send(&request, "")?, 403)?;
    log::info!("emu: Web access, Wi-Fi setup and sign-in passed on {ip}");
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn setup_and_sign_in_preserve_web_pairing_but_restart_revokes_it() -> std::io::Result<()> {
        super::check(
            &femtochess_test_support::StdThreads,
            std::net::Ipv4Addr::LOCALHOST.into(),
        )
    }
}
