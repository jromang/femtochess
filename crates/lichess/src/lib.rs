//! Lichess from the board.
//!
//! - [`signin`]: signing in from a phone through a QR code (OAuth 2 with PKCE), so that the
//!   board needs no keyboard.
//! - [`board`]: the Board API, for games played on the physical board.
//! - [`service`]: all of it on background threads, for the screen.
//! - [`client`]: the one way to Lichess's servers, over the board's
//!   [`Http`](femtochess_platform::Http); [`pace`]: when to ask them again.
//!
//! The token is a secret: it is never logged, and `Debug` output leaves it out.

pub mod analysis;
pub mod board;
pub mod client;
pub mod clock;
#[cfg(test)]
mod fakes;
pub mod pace;
pub mod service;
pub mod signin;

use std::time::Duration;

use femtochess_platform::Method;
use femtochess_random::secret;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, PercentEncode, utf8_percent_encode};
use serde::Deserialize;

use crate::client::{Call, Client};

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
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The network failed, or Lichess fell silent.
    #[error("network: {0}")]
    Io(#[from] std::io::Error),
    /// The server is overloaded or down (a 5xx).
    #[error("Lichess is out of order ({status})")]
    Server { status: u16 },
    /// Too many requests (a 429): the server is to be left alone for `wait`. The request was
    /// refused, or not even sent.
    #[error("too many requests: none for {} s", .wait.as_secs())]
    Limited { wait: Duration },
    /// The token is not valid any more (revoked, expired): sign in again.
    #[error("Lichess refused the token")]
    Unauthorized,
    /// The player refused on Lichess's page.
    #[error("access refused on Lichess")]
    Denied,
    /// Lichess refused the request, and why (in English, from Lichess).
    #[error("Lichess ({status}): {message}")]
    Refused { status: u16, message: String },
    /// An answer that is not what its request gives.
    #[error("unexpected answer: {0}")]
    Unreadable(#[source] serde_json::Error),
    /// An answer longer than any that Lichess gives.
    #[error("an answer without end")]
    TooLong,
}

impl Error {
    /// Whether the same request may work later.
    pub fn passing(&self) -> bool {
        match self {
            Error::Io(_) | Error::Server { .. } | Error::Limited { .. } => true,
            Error::Unauthorized
            | Error::Denied
            | Error::Refused { .. }
            | Error::Unreadable(_)
            | Error::TooLong => false,
        }
    }
}

/// The account a token belongs to; [`Error::Unauthorized`] if the token is no longer valid.
pub fn account(client: &Client, token: &str) -> Result<Account, Error> {
    client.ask_json(Call::get(token, "/api/account"))
}

/// Revokes a token (signing out). A token Lichess no longer knows counts as revoked.
pub fn revoke(client: &Client, token: &str) -> Result<(), Error> {
    let call = Call {
        method: Method::Delete,
        ..Call::get(token, "/api/token")
    };
    match client.ask(call) {
        Ok(_) | Err(Error::Unauthorized) => Ok(()),
        Err(e) => Err(e),
    }
}

/// A random share for [`pace::Backoff::after`].
fn luck() -> u8 {
    match secret::bytes() {
        Ok([drawn]) => drawn,
        Err(e) => {
            log::debug!("no random number, so no luck: {e}");
            0
        }
    }
}

/// The ASCII bytes that a URL's values do not take as they are: all but RFC 3986's unreserved ones.
const ENCODED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// Percent-encoding for URLs and forms.
pub(crate) fn percent_encode(text: &str) -> PercentEncode<'_> {
    utf8_percent_encode(text, ENCODED)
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
mod tests {
    use super::*;
    use crate::fakes::{Answer, FakeLichess};

    /// The account's ratings, as /api/account gives them: the pools that are not ratings have
    /// none, and do not spoil the others.
    #[test]
    fn reads_the_accounts_ratings() {
        let lichess = FakeLichess::new(&[(
            "Get https://lichess.org/api/account",
            200,
            r#"{"id":"me","username":"Me","perfs":{"rapid":{"games":120,"rating":1720,"rd":60,"prog":5},"blitz":{"games":3,"rating":1500,"rd":200,"prog":0,"prov":true},"storm":{"runs":2,"score":14}}}"#,
        )]);
        let account = account(&lichess.client(), "token").expect("the account");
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
        let lichess = FakeLichess::new(&[
            (
                "Get https://lichess.org/api/account",
                200,
                r#"{"id":"tester","username":"Tester","perfs":{}}"#,
            ),
            ("Delete https://lichess.org/api/token", 204, ""),
        ]);
        let client = lichess.client();
        let account = account(&client, "lio_secret").expect("account");
        assert_eq!(account.username, "Tester");
        revoke(&client, "lio_secret").expect("revoked");
        assert!(lichess.asked().iter().all(|asked| {
            asked
                .headers
                .contains(&("Authorization".to_string(), "Bearer lio_secret".to_string()))
        }));
    }

    #[test]
    fn tells_the_failures_apart() {
        let fails = |answer: Answer| {
            let lichess = FakeLichess::default();
            lichess.answer("Get https://lichess.org/api/account", [answer]);
            super::account(&lichess.client(), "t").expect_err("a failure")
        };
        assert!(matches!(
            fails(Answer::text(401, r#"{"error":"No such token"}"#)),
            Error::Unauthorized
        ));
        assert!(matches!(
            fails(Answer::text(503, "<html>Maintenance</html>")),
            Error::Server { status: 503 }
        ));
        assert!(matches!(
            fails(Answer::text(400, r#"{"error":"Oops"}"#)),
            Error::Refused { status: 400, message } if message == "Oops"
        ));
        assert!(matches!(
            fails(Answer::text(200, "<html>")),
            Error::Unreadable(_)
        ));
        assert!(matches!(
            fails(Answer::text(200, &" ".repeat(2 << 20))),
            Error::TooLong
        ));
        assert!(matches!(
            fails(Answer::Fails(std::io::ErrorKind::ConnectionReset)),
            Error::Io(_)
        ));
    }
}
