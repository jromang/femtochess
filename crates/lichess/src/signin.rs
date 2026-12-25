//! Signing in from a phone: OAuth 2 with PKCE, through a QR code.
//!
//! The board has no keyboard. While a sign-in is open it listens on its local network and
//! shows a QR code of its own address; that page sends the phone's browser on to Lichess, the
//! player taps Authorize, and Lichess sends the browser back to the board with a code. The
//! board trades the code (and the secret verifier only it knows) for a token.
//!
//! Lichess needs no registered client and accepts an `http://` return address on the local
//! network (its page then warns "Does not use a secure connection"). The phone must be on the
//! same network as the board.

use std::collections::HashMap;
use std::fmt;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpListener, TcpStream, UdpSocket};
use std::time::{Duration, Instant};

use femtochess_i18n::Language;
use log::debug;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::client::{Call, Client};
use crate::service::Failure;
use crate::{Account, CLIENT_ID, Error, HOST, SCOPES, account, form, percent_decode};

/// The port the board listens on while a sign-in is open.
pub const PORT: u16 = 8645;

/// Base64 for URLs, without padding (RFC 4648 §5).
pub fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..=chunk.len() {
            out.push(char::from(ALPHABET[(n >> (18 - 6 * i) & 63) as usize]));
        }
    }
    out
}

fn random_text(bytes: usize) -> io::Result<String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(base64url(&buf))
}

/// The proof that the board which receives the code is the one that asked for it (RFC 7636).
#[derive(Clone)]
pub struct Pkce {
    /// Secret: sent only with the code, to Lichess.
    verifier: String,
    /// SHA-256 of the verifier, sent in the QR code's link.
    pub challenge: String,
}

impl fmt::Debug for Pkce {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pkce")
            .field("challenge", &self.challenge)
            .finish_non_exhaustive()
    }
}

impl Pkce {
    pub fn from_verifier(verifier: String) -> Pkce {
        let challenge = base64url(Sha256::digest(verifier.as_bytes()).as_slice());
        Pkce {
            verifier,
            challenge,
        }
    }

    /// A fresh verifier of 32 random bytes (43 characters).
    pub fn random() -> io::Result<Pkce> {
        Ok(Pkce::from_verifier(random_text(32)?))
    }
}

/// The board's address on its local network, as the phone will reach it; none without a route
/// out.
pub fn local_ip() -> Option<IpAddr> {
    // Connecting a UDP socket sends nothing: it only picks the interface of the route out.
    let address = || -> io::Result<IpAddr> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9))?;
        Ok(socket.local_addr()?.ip())
    };
    match address() {
        Ok(ip) => (!ip.is_unspecified()).then_some(ip),
        Err(e) => {
            debug!("no address on a network: {e}");
            None
        }
    }
}

/// A finished sign-in.
#[derive(Clone)]
pub struct Signed {
    /// Secret: for the board's secrets, never for logs.
    pub token: String,
    pub account: Account,
}

impl fmt::Debug for Signed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Signed")
            .field("account", &self.account)
            .finish_non_exhaustive()
    }
}

/// The letters and figures of the address's code: none is mistaken for another, and a QR code
/// keeps them in its compact mode.
const CODE: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// Six of them: known to whoever sees the device's screen, and to nobody else on the network.
/// Without it, anyone there could sign the device in to their own account.
fn screen_code() -> io::Result<String> {
    let mut bytes = [0u8; 6];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(bytes
        .iter()
        .map(|b| char::from(CODE[usize::from(b % 32)]))
        .collect())
}

/// An open sign-in: the board's small web server and the secrets of this attempt.
pub struct SignIn {
    listener: TcpListener,
    base: String,
    /// The path of its first page, shown on the screen.
    code: String,
    pkce: Pkce,
    state: String,
    /// The pages' language for a phone whose browser asks for none of the device's.
    language: Language,
}

impl fmt::Debug for SignIn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignIn")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
}

impl SignIn {
    /// Listens on every interface at `port` (0: any free port); the phone reaches the board
    /// at `ip`, and reads its pages in its browser's language when the device has it, else in
    /// `language` (the device's).
    pub fn start(ip: IpAddr, port: u16, language: Language) -> io::Result<SignIn> {
        let any = match ip {
            IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        };
        let listener = TcpListener::bind((any, port))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let host = match ip {
            IpAddr::V4(v4) => v4.to_string(),
            IpAddr::V6(v6) => format!("[{v6}]"),
        };
        Ok(SignIn {
            listener,
            base: format!("http://{host}:{port}"),
            code: screen_code()?,
            pkce: Pkce::random()?,
            state: random_text(16)?,
            language,
        })
    }

    /// The board's page, to type in a computer's browser: `http://192.168.1.20:8645/K7QX2M`.
    pub fn address(&self) -> String {
        format!("{}/{}", self.base, self.code)
    }

    /// What the QR code holds: the board's page in upper case, which QR codes store in their
    /// compact alphanumeric mode (scheme and host ignore case), so the code stays small.
    pub fn qr_text(&self) -> String {
        self.address().to_uppercase()
    }

    pub fn redirect_uri(&self) -> String {
        format!("{}/callback", self.base)
    }

    /// Lichess's authorization page for this attempt.
    pub fn authorize_url(&self) -> String {
        let redirect = self.redirect_uri();
        let query = form(&[
            ("response_type", "code"),
            ("client_id", CLIENT_ID),
            ("redirect_uri", &redirect),
            ("code_challenge_method", "S256"),
            ("code_challenge", &self.pkce.challenge),
            ("scope", SCOPES),
            ("state", &self.state),
        ]);
        format!("{HOST}/oauth?{query}")
    }

    /// Serves the browsers that come within `wait`. Returns once Lichess sent the player back:
    /// the token and account, or why not; `None` if nothing decisive happened yet.
    pub fn serve(&mut self, client: &Client, wait: Duration) -> Option<Result<Signed, Error>> {
        let deadline = Instant::now() + wait;
        loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if let Some(done) = self.answer(stream, client) {
                        return Some(done);
                    }
                }
                // Would block, or a connection that failed before it was accepted.
                Err(_) => {
                    if Instant::now() >= deadline {
                        return None;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        }
    }

    fn answer(&self, mut stream: TcpStream, client: &Client) -> Option<Result<Signed, Error>> {
        let (target, asked) = patient(&stream)
            .and_then(|()| request_target(&stream))
            .ok()?;
        // The phone's language, when the device has it; else the device's.
        let lang = asked.unwrap_or(self.language);
        let words = |id: &str| lang.text(id);
        let (path, query) = target.split_once('?').unwrap_or((&target, ""));
        match path {
            // Typed in lower case, it is the same code.
            _ if path
                .strip_prefix('/')
                .is_some_and(|code| code.eq_ignore_ascii_case(&self.code)) =>
            {
                let _ = redirect(&mut stream, &self.authorize_url());
                None
            }
            "/callback" => {
                let params = parse_query(query);
                if params.get("state") != Some(&self.state) {
                    let _ = page(&mut stream, lang, 400, &words(OUTDATED), &words(SCAN_AGAIN));
                    return None;
                }
                if let Some(error) = params.get("error") {
                    let _ = page(
                        &mut stream,
                        lang,
                        200,
                        &words(CANCELLED),
                        &words(SCAN_AGAIN),
                    );
                    return Some(Err(match error.as_str() {
                        "access_denied" => Error::Denied,
                        _ => Error::Refused {
                            status: 400,
                            message: params.get("error_description").unwrap_or(error).clone(),
                        },
                    }));
                }
                let Some(code) = params.get("code") else {
                    let _ = page(&mut stream, lang, 400, &words(OUTDATED), &words(SCAN_AGAIN));
                    return None;
                };
                let result = self.exchange(client, code).and_then(|token| {
                    Ok(Signed {
                        account: account(client, &token)?,
                        token,
                    })
                });
                let _ = match &result {
                    Ok(signed) => page(
                        &mut stream,
                        lang,
                        200,
                        &lang.format(
                            "signin-page-signed-in-as",
                            &[("user", signed.account.username.as_str().into())],
                        ),
                        &words(DONE),
                    ),
                    Err(e) => page(
                        &mut stream,
                        lang,
                        502,
                        &words(FAILED),
                        &Failure::from(e).text(lang),
                    ),
                };
                Some(result)
            }
            _ => {
                let _ = page(
                    &mut stream,
                    lang,
                    404,
                    &words(NOT_FOUND),
                    &words(SCAN_AGAIN),
                );
                None
            }
        }
    }

    /// Trades the code for a token.
    fn exchange(&self, client: &Client, code: &str) -> Result<String, Error> {
        #[derive(Deserialize)]
        struct Granted {
            access_token: String,
        }
        let redirect = self.redirect_uri();
        let body = form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("code_verifier", &self.pkce.verifier),
            ("redirect_uri", &redirect),
            ("client_id", CLIENT_ID),
        ]);
        let granted: Granted = client.ask_json(Call {
            token: None,
            ..Call::post("", "/api/token", &body)
        })?;
        Ok(granted.access_token)
    }
}

// The pages' texts: their messages.
const OUTDATED: &str = "signin-page-outdated";
const CANCELLED: &str = "signin-page-cancelled";
const FAILED: &str = "signin-page-failed";
const SCAN_AGAIN: &str = "signin-page-scan-again";
const DONE: &str = "signin-page-done";
const NOT_FOUND: &str = "signin-page-not-found";

/// Waits for the phone, but no more than two seconds at a time.
fn patient(stream: &TcpStream) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))
}

/// The target of an HTTP request (`/callback?code=…`), and the language its `Accept-Language`
/// asks for when the device has it; the rest of its head is read and ignored, up to 16 KB.
pub fn request_target(stream: impl io::Read) -> io::Result<(String, Option<Language>)> {
    let mut reader = BufReader::new(stream.take(16 * 1024));
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let target = line
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "not an HTTP request"))?
        .to_string();
    let mut language = None;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.trim().eq_ignore_ascii_case("accept-language")
        {
            language = Language::from_accept_language(value);
        }
    }
    Ok((target, language))
}

/// The parameters of a target's query; those that are not UTF-8 are left out.
pub fn parse_query(query: &str) -> HashMap<String, String> {
    query
        .split('&')
        .filter_map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            Some((percent_decode(k)?, percent_decode(v)?))
        })
        .collect()
}

fn redirect(stream: &mut TcpStream, location: &str) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n"
    )
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A small page for the phone, in `language`.
fn page(
    stream: &mut TcpStream,
    language: Language,
    status: u16,
    title: &str,
    text: &str,
) -> io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        _ => "Bad Gateway",
    };
    let body = format!(
        "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>FemtoChess</title></head>\
         <body style=\"font-family: system-ui, sans-serif; max-width: 32em; margin: 3em auto; \
         padding: 0 1em; line-height: 1.5\"><h1>{}</h1><p>{}</p></body></html>",
        language.code(),
        escape(title),
        escape(text)
    );
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::{Answer, FakeLichess};
    use std::io::Read;
    use std::net::SocketAddr;

    #[test]
    fn the_challenge_follows_rfc_7636() {
        // RFC 7636, appendix B.
        let pkce = Pkce::from_verifier("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk".into());
        assert_eq!(
            pkce.challenge,
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(base64url(b"f"), "Zg");
        assert_eq!(base64url(b"fo"), "Zm8");
        assert_eq!(base64url(b"foo"), "Zm9v");
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
        assert_eq!(Pkce::random().expect("random").verifier.len(), 43);
    }

    /// A browser's request; the whole answer.
    fn get(to: SocketAddr, target: &str) -> String {
        get_in(to, target, "")
    }

    /// A page asked for in the languages of a browser (`Accept-Language`, if any).
    fn get_in(to: SocketAddr, target: &str, languages: &str) -> String {
        let mut stream = TcpStream::connect(to).expect("connect");
        let accept = if languages.is_empty() {
            String::new()
        } else {
            format!("Accept-Language: {languages}\r\n")
        };
        write!(
            stream,
            "GET {target} HTTP/1.1\r\nHost: board\r\n{accept}\r\n"
        )
        .expect("send");
        let mut answer = String::new();
        stream.read_to_string(&mut answer).expect("answer");
        answer
    }

    fn header<'a>(answer: &'a str, name: &str) -> Option<&'a str> {
        answer
            .lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix(": "))
    }

    #[test]
    fn signs_in_from_the_phone() {
        let mut sign_in =
            SignIn::start(IpAddr::V4(Ipv4Addr::LOCALHOST), 0, Language::En).expect("listen");
        let base = sign_in.address();
        assert!(base.starts_with("http://127.0.0.1:"));
        assert_eq!(sign_in.qr_text(), base.to_uppercase());
        let (to, code) = base
            .trim_start_matches("http://")
            .split_once('/')
            .expect("a code");
        let to: SocketAddr = to.parse().expect("address");
        let code = code.to_lowercase();
        assert_eq!(code.len(), 6);
        let lichess = FakeLichess::new(&[
            (
                "Post https://lichess.org/api/token",
                200,
                r#"{"token_type":"Bearer","access_token":"lio_new","expires_in":31536000}"#,
            ),
            (
                "Get https://lichess.org/api/account",
                200,
                r#"{"id":"tester","username":"Tester"}"#,
            ),
        ]);

        let phone = std::thread::spawn(move || {
            // The QR code's page sends the browser to Lichess.
            let answer = get(to, &format!("/{code}"));
            assert!(answer.starts_with("HTTP/1.1 302"), "{answer}");
            let location = header(&answer, "Location").expect("location").to_string();
            let state = location
                .split('&')
                .find_map(|p| p.strip_prefix("state="))
                .expect("state")
                .to_string();
            // A stale link, then a stranger's page, change nothing.
            assert!(get(to, "/callback?code=x&state=old").starts_with("HTTP/1.1 400"));
            assert!(get(to, "/favicon.ico").starts_with("HTTP/1.1 404"));
            // Someone on the network who does not see the screen gets no sign-in to finish.
            for path in ["/", "/AAAAAA", "/authorize"] {
                let answer = get(to, path);
                assert!(answer.starts_with("HTTP/1.1 404"), "{answer}");
                assert!(!answer.contains("state="));
            }
            // In the phone's language when the device has it, else in the device's.
            let german = get_in(to, "/favicon.ico", "de-DE,de;q=0.9,en;q=0.5");
            assert!(german.contains("<html lang=\"de\"") && german.contains("Nicht gefunden"));
            assert!(get_in(to, "/favicon.ico", "ja").contains("<html lang=\"en\""));
            // Lichess sends the browser back with the code.
            let done = get(to, &format!("/callback?code=granted&state={state}"));
            (location, done)
        });
        let signed = sign_in
            .serve(&lichess.client(), Duration::from_secs(10))
            .expect("finished")
            .expect("signed in");
        let (location, done) = phone.join().expect("phone");

        assert_eq!(signed.token, "lio_new");
        assert_eq!(signed.account.username, "Tester");
        assert!(done.starts_with("HTTP/1.1 200") && done.contains("Signed in as Tester"));
        assert!(
            !format!("{signed:?}").contains("lio_new"),
            "Debug hides the token"
        );

        assert!(
            location
                .starts_with("https://lichess.org/oauth?response_type=code&client_id=femtochess")
        );
        assert!(location.contains("code_challenge_method=S256"));
        assert!(location.contains(&format!("code_challenge={}", sign_in.pkce.challenge)));
        assert!(location.contains("scope=board%3Aplay%20challenge%3Aread%20challenge%3Awrite"));
        let body = &lichess.asked()[0].body;
        assert!(body.contains("grant_type=authorization_code&code=granted"));
        assert!(body.contains(&format!("code_verifier={}", sign_in.pkce.verifier)));
        assert!(body.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A"));
    }

    #[test]
    fn a_refusal_ends_the_sign_in() {
        let mut sign_in =
            SignIn::start(IpAddr::V4(Ipv4Addr::LOCALHOST), 0, Language::En).expect("listen");
        let to: SocketAddr = sign_in
            .base
            .trim_start_matches("http://")
            .parse()
            .expect("address");
        let state = sign_in.state.clone();
        let phone = std::thread::spawn(move || {
            get(
                to,
                &format!(
                    "/callback?error=access_denied&error_description=user+cancelled&state={state}"
                ),
            )
        });
        let http = FakeLichess::default().client();
        let result = sign_in
            .serve(&http, Duration::from_secs(10))
            .expect("finished");
        assert!(matches!(result, Err(Error::Denied)));
        assert!(phone.join().expect("phone").contains("Sign-in cancelled"));
        assert!(sign_in.serve(&http, Duration::from_millis(50)).is_none());
    }

    /// Lichess's failure is told on the phone in its language, not in the log's words.
    #[test]
    fn a_failure_is_told_in_the_phones_language() {
        let mut sign_in =
            SignIn::start(IpAddr::V4(Ipv4Addr::LOCALHOST), 0, Language::En).expect("listen");
        let address = sign_in.base.trim_start_matches("http://").to_string();
        let to: SocketAddr = address.parse().expect("address");
        let callback = format!("/callback?code=granted&state={}", sign_in.state);
        let phone = std::thread::spawn(move || get_in(to, &callback, "fr"));
        let lichess = FakeLichess::default();
        lichess.answer(
            "Post https://lichess.org/api/token",
            [Answer::limited(Some("120"))],
        );
        let result = sign_in
            .serve(&lichess.client(), Duration::from_secs(10))
            .expect("finished");
        let Err(error @ Error::Limited { .. }) = result else {
            panic!("{result:?}")
        };
        let page = phone.join().expect("phone");
        assert!(page.contains(&escape(&Failure::from(&error).text(Language::Fr))));
    }
}
