//! Lichess from the board.
//!
//! - [`signin`]: signing in from a phone through a QR code (OAuth 2 with PKCE), so that the
//!   board needs no keyboard.
//! - [`board`]: the Board API, for games played on the physical board.
//! - [`service`]: all of it on background threads, for the screen.
//!
//! Requests go through the board's [`Http`] client. The token is a secret: it is never logged,
//! and `Debug` output leaves it out.

pub mod analysis;
pub mod board;
pub mod service;
pub mod signin;

use std::fmt;
use std::fmt::Write as _;
use std::io::Read;

use femtochess_platform::{Http, HttpRequest, HttpResponse, Method};
use serde::Deserialize;
use serde::de::DeserializeOwned;

pub const HOST: &str = "https://lichess.org";

/// Lichess needs no registered client: any stable name identifies the application.
pub const CLIENT_ID: &str = "femtochess";

/// What the board asks to do: play with the physical board, and send and read challenges (a
/// friend, the Lichess AI).
pub const SCOPES: &str = "board:play challenge:read challenge:write";

/// Where the token is kept in the board's secrets.
pub const TOKEN_KEY: &str = "lichess.token";

/// The signed-in account.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Account {
    pub id: String,
    pub username: String,
    /// Its ratings, by pool ("blitz", "rapid", "classical"…).
    #[serde(default)]
    pub perfs: Ratings,
}

/// An account's ratings, by pool.
pub type Ratings = std::collections::BTreeMap<String, Perf>;

/// A rating pool of the account. The pools that are not ratings (puzzle storms…) have none.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Perf {
    #[serde(default)]
    pub games: u32,
    pub rating: Option<u32>,
    /// Still provisional: few games.
    #[serde(default)]
    pub prov: bool,
}

/// Why a request failed.
#[derive(Debug)]
pub enum Error {
    /// The network failed.
    Io(std::io::Error),
    /// The token is not valid any more (revoked, expired): sign in again.
    Unauthorized,
    /// The player refused on Lichess's page.
    Denied,
    /// Lichess answered with an error.
    Lichess { status: u16, message: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "network: {e}"),
            Error::Unauthorized => write!(f, "Lichess refused the token"),
            Error::Denied => write!(f, "access refused on Lichess"),
            Error::Lichess { status, message } => write!(f, "Lichess ({status}): {message}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Io(e)
    }
}

/// The account a token belongs to; [`Error::Unauthorized`] if the token is no longer valid.
pub fn account(http: &dyn Http, token: &str) -> Result<Account, Error> {
    let auth = format!("Bearer {token}");
    let url = format!("{HOST}/api/account");
    let response = http.send(&HttpRequest {
        method: Method::Get,
        url: &url,
        headers: &[("Authorization", &auth), ("Accept", "application/json")],
        body: &[],
        silence: None,
    })?;
    json(response)
}

/// Revokes a token (signing out). A token Lichess no longer knows counts as revoked.
pub fn revoke(http: &dyn Http, token: &str) -> Result<(), Error> {
    let auth = format!("Bearer {token}");
    let url = format!("{HOST}/api/token");
    let response = http.send(&HttpRequest {
        method: Method::Delete,
        url: &url,
        headers: &[("Authorization", &auth)],
        body: &[],
        silence: None,
    })?;
    match response.status {
        200..=299 | 401 => Ok(()),
        status => Err(Error::Lichess {
            status,
            message: error_message(&text(response)?),
        }),
    }
}

/// The body as text, up to 1 MiB.
fn text(response: HttpResponse) -> Result<String, Error> {
    let mut text = String::new();
    response.body.take(1 << 20).read_to_string(&mut text)?;
    Ok(text)
}

/// A JSON answer, or the error Lichess gave.
fn json<T: DeserializeOwned>(response: HttpResponse) -> Result<T, Error> {
    let status = response.status;
    let text = text(response)?;
    match status {
        200..=299 => serde_json::from_str(&text).map_err(|e| Error::Lichess {
            status,
            message: format!("unexpected answer: {e}"),
        }),
        401 => Err(Error::Unauthorized),
        _ => Err(Error::Lichess {
            status,
            message: error_message(&text),
        }),
    }
}

/// Lichess's error bodies: `{"error": "…"}`, with `error_description` for OAuth.
fn error_message(text: &str) -> String {
    #[derive(Deserialize)]
    struct Body {
        error: Option<String>,
        error_description: Option<String>,
    }
    match serde_json::from_str::<Body>(text) {
        Ok(Body {
            error_description: Some(d),
            ..
        }) => d,
        Ok(Body { error: Some(e), .. }) => e,
        _ => text.chars().take(200).collect(),
    }
}

/// Percent-encoding for URLs and forms: everything but the unreserved characters.
pub(crate) fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for &b in text.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// A query string or form body (`application/x-www-form-urlencoded`).
pub(crate) fn form(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Decodes a query-string value (`+` is a space); `None` if it is not UTF-8.
pub(crate) fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 2;
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Cursor;
    use std::sync::Mutex;

    /// A request as the fake server saw it: method, URL, headers, body.
    pub(crate) type Asked = (Method, String, Vec<(String, String)>, String);

    /// Answers requests from a list of (method and URL start, status, body), and keeps what was
    /// asked.
    #[derive(Debug, Default)]
    pub(crate) struct FakeHttp {
        pub answers: Vec<(String, u16, String)>,
        pub asked: Mutex<Vec<Asked>>,
    }

    impl FakeHttp {
        pub(crate) fn new(answers: &[(&str, u16, &str)]) -> FakeHttp {
            FakeHttp {
                answers: answers
                    .iter()
                    .map(|&(k, s, b)| (k.to_string(), s, b.to_string()))
                    .collect(),
                asked: Mutex::new(Vec::new()),
            }
        }
    }

    impl Http for FakeHttp {
        fn send(&self, r: &HttpRequest<'_>) -> std::io::Result<HttpResponse> {
            let key = format!("{:?} {}", r.method, r.url);
            if let Ok(mut asked) = self.asked.lock() {
                asked.push((
                    r.method,
                    r.url.to_string(),
                    r.headers
                        .iter()
                        .map(|&(k, v)| (k.to_string(), v.to_string()))
                        .collect(),
                    String::from_utf8_lossy(r.body).into_owned(),
                ));
            }
            let (_, status, body) = self
                .answers
                .iter()
                .find(|(k, _, _)| key.starts_with(k.as_str()))
                .ok_or_else(|| std::io::Error::other(format!("no answer for {key}")))?;
            Ok(HttpResponse {
                status: *status,
                headers: Vec::new(),
                body: Box::new(Cursor::new(body.clone().into_bytes())),
            })
        }
    }

    /// The account's ratings, as /api/account gives them: the pools that are not ratings have
    /// none, and do not spoil the others.
    #[test]
    fn reads_the_accounts_ratings() {
        let http = FakeHttp::new(&[(
            "Get https://lichess.org/api/account",
            200,
            r#"{"id":"me","username":"Me","perfs":{"rapid":{"games":120,"rating":1720,"rd":60,"prog":5},"blitz":{"games":3,"rating":1500,"rd":200,"prog":0,"prov":true},"storm":{"runs":2,"score":14}}}"#,
        )]);
        let account = account(&http, "token").expect("the account");
        assert_eq!(account.perfs["rapid"].rating, Some(1720));
        assert!(account.perfs["blitz"].prov);
        assert_eq!(account.perfs["storm"].rating, None);
    }

    #[test]
    fn encodes_and_decodes_urls() {
        assert_eq!(
            form(&[("scope", "board:play x"), ("redirect_uri", "http://h:1/cb")]),
            "scope=board%3Aplay%20x&redirect_uri=http%3A%2F%2Fh%3A1%2Fcb"
        );
        assert_eq!(percent_decode("a%2Fb+c").as_deref(), Some("a/b c"));
        assert_eq!(percent_decode("bad%2").as_deref(), Some("bad%2"));
        assert_eq!(percent_decode("%ff"), None);
    }

    #[test]
    fn reads_the_account_and_revokes() {
        let http = FakeHttp::new(&[
            (
                "Get https://lichess.org/api/account",
                200,
                r#"{"id":"tester","username":"Tester","perfs":{}}"#,
            ),
            ("Delete https://lichess.org/api/token", 204, ""),
        ]);
        let account = account(&http, "lio_secret").expect("account");
        assert_eq!(account.username, "Tester");
        revoke(&http, "lio_secret").expect("revoked");
        let asked = http.asked.lock().expect("lock");
        assert!(asked.iter().all(|(_, _, headers, _)| {
            headers.contains(&("Authorization".to_string(), "Bearer lio_secret".to_string()))
        }));

        let refused = FakeHttp::new(&[("Get", 401, r#"{"error":"No such token"}"#)]);
        assert!(matches!(
            super::account(&refused, "old"),
            Err(Error::Unauthorized)
        ));
        let broken = FakeHttp::new(&[("Get", 500, r#"{"error":"Oops"}"#)]);
        assert!(matches!(
            super::account(&broken, "t"),
            Err(Error::Lichess { status: 500, message }) if message == "Oops"
        ));
    }
}
