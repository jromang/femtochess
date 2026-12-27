//! The one way to Lichess: every request goes through a [`Client`], which sends one at a time,
//! leaves a server alone as long as its 429 asks, bounds what it reads, and tells the statuses
//! apart. When to try again is its callers' business ([`crate::pace::Backoff`]).

use std::io::{self, BufRead, BufReader, Read};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use femtochess_platform::{Clock, Http, HttpRequest, HttpResponse, Method};
use log::warn;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::pace::{Limits, Server, slow_down};
use crate::{Error, HOST};

/// The longest answer read whole.
const LONGEST_ANSWER: usize = 1 << 20;

/// The longest line of a stream: a game of 600 moves takes some 6 KB.
const LONGEST_LINE: usize = 64 * 1024;

/// How long a whole answer may be silent, then how long it may take in all.
const ANSWER_SILENCE: Duration = Duration::from_secs(20);
const ANSWER_TIME: Duration = Duration::from_secs(60);

#[derive(Clone, Copy)]
pub(crate) enum Body<'a> {
    Empty,
    Form(&'a str),
    Pgn(&'a str),
}

/// A request to Lichess.
#[derive(Clone, Copy)]
pub(crate) struct Call<'a> {
    pub server: Server,
    pub method: Method,
    /// On lichess.org, from its `/`; on another server, the query (`?fen=…`).
    pub path: &'a str,
    pub token: Option<&'a str>,
    pub body: Body<'a>,
}

impl<'a> Call<'a> {
    /// A GET on lichess.org with the account's token.
    pub(crate) fn get(token: &'a str, path: &'a str) -> Call<'a> {
        Call {
            server: Server::Site,
            method: Method::Get,
            path,
            token: Some(token),
            body: Body::Empty,
        }
    }

    /// A POST on lichess.org with the account's token.
    pub(crate) fn post(token: &'a str, path: &'a str, form: &'a str) -> Call<'a> {
        Call {
            method: Method::Post,
            body: Body::Form(form),
            ..Call::get(token, path)
        }
    }
}

fn address(server: Server) -> &'static str {
    match server {
        Server::Site => HOST,
        Server::Tablebase => "https://tablebase.lichess.ovh/standard",
        Server::Explorer => "https://explorer.lichess.ovh/lichess",
    }
}

/// Lichess's servers, as the board's threads share them.
pub struct Client {
    http: Arc<dyn Http>,
    clock: Arc<dyn Clock>,
    limits: Mutex<Limits>,
    /// Held while a request is sent and its answer read (a stream's: until it opens).
    turn: Mutex<()>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client").finish_non_exhaustive()
    }
}

/// A lock is only held over plain values: what a thread that panicked left is still good.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Client {
    pub fn new(http: Arc<dyn Http>, clock: Arc<dyn Clock>) -> Client {
        Client {
            http,
            clock,
            limits: Mutex::default(),
            turn: Mutex::default(),
        }
    }

    pub(crate) fn clock(&self) -> &dyn Clock {
        self.clock.as_ref()
    }

    /// Sends a request, unless its server is to be left alone; the caller has the turn.
    fn send(
        &self,
        call: Call<'_>,
        headers: &[(&str, &str)],
        silence: Duration,
    ) -> Result<HttpResponse, Error> {
        let closed = locked(&self.limits).closed_for(call.server, self.clock.now());
        if let Some(wait) = closed {
            return Err(Error::Limited { wait });
        }
        let url = format!("{}{}", address(call.server), call.path);
        let auth = call.token.map(|token| format!("Bearer {token}"));
        let mut headers = headers.to_vec();
        if let Some(auth) = auth.as_deref() {
            headers.push(("Authorization", auth));
        }
        let body = match call.body {
            Body::Empty => &[][..],
            Body::Form(form) => {
                headers.push(("Content-Type", "application/x-www-form-urlencoded"));
                form.as_bytes()
            }
            Body::Pgn(pgn) => {
                headers.push(("Content-Type", "text/plain; charset=utf-8"));
                pgn.as_bytes()
            }
        };
        let response = self.http.send(&HttpRequest {
            method: call.method,
            url: &url,
            headers: &headers,
            body,
            silence: Some(silence),
        })?;
        if response.status == 429 {
            let wait = slow_down(response.header("Retry-After"));
            warn!("Lichess: too many requests: none for {wait:?}");
            locked(&self.limits).close(call.server, self.clock.now(), wait);
            return Err(Error::Limited { wait });
        }
        Ok(response)
    }

    /// Sends a request and reads its answer whole: its body, or the error its status tells.
    pub(crate) fn ask(&self, call: Call<'_>) -> Result<Vec<u8>, Error> {
        let _turn = locked(&self.turn);
        let response = self.send(call, &[("Accept", "application/json")], ANSWER_SILENCE)?;
        let status = response.status;
        let body = self.whole(response)?;
        if is_success(status) {
            Ok(body)
        } else {
            Err(refusal(status, &body))
        }
    }

    /// The same, for a JSON answer.
    pub(crate) fn ask_json<T: DeserializeOwned>(&self, call: Call<'_>) -> Result<T, Error> {
        serde_json::from_slice(&self.ask(call)?).map_err(Error::Unreadable)
    }

    /// Opens a stream, which fails after `silence` without data.
    pub(crate) fn open(&self, call: Call<'_>, silence: Duration) -> Result<Stream, Error> {
        let _turn = locked(&self.turn);
        let response = self.send(call, &[], silence)?;
        if is_success(response.status) {
            return Ok(Stream::new(response.body));
        }
        let status = response.status;
        let body = self.whole(response)?;
        Err(refusal(status, &body))
    }

    /// The body of a short answer.
    fn whole(&self, mut response: HttpResponse) -> Result<Vec<u8>, Error> {
        let end = self.clock.now() + ANSWER_TIME;
        let mut body = Vec::new();
        // On the heap: a board's stacks are small.
        let mut chunk = vec![0; 4096];
        loop {
            match response.body.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => body.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e.into()),
            }
            if body.len() > LONGEST_ANSWER {
                return Err(Error::TooLong);
            }
            if self.clock.now() > end {
                return Err(io::Error::from(io::ErrorKind::TimedOut).into());
            }
        }
        Ok(body)
    }
}

fn is_success(status: u16) -> bool {
    (200..300).contains(&status)
}

/// What an answer that is not a success says.
fn refusal(status: u16, body: &[u8]) -> Error {
    match status {
        401 => Error::Unauthorized,
        500..=599 => Error::Server { status },
        _ => Error::Refused {
            status,
            message: error_message(&String::from_utf8_lossy(body)),
        },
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

/// An endless answer, read line by line. Its reads fail once the server has been silent too
/// long, so that a dead connection does not hold the thread that reads it.
pub struct Stream {
    reader: BufReader<Box<dyn Read + Send>>,
}

impl std::fmt::Debug for Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stream").finish_non_exhaustive()
    }
}

impl Stream {
    /// The lines of an answer's `body`.
    pub fn new(body: Box<dyn Read + Send>) -> Stream {
        Stream {
            reader: BufReader::new(body),
        }
    }

    /// The next line, empty for a keep-alive; `None` once the server closed the stream.
    pub fn next_line(&mut self) -> io::Result<Option<String>> {
        let invalid = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why);
        let mut line = Vec::new();
        let limit = LONGEST_LINE as u64 + 1;
        if (&mut self.reader)
            .take(limit)
            .read_until(b'\n', &mut line)?
            == 0
        {
            return Ok(None);
        }
        if line.len() > LONGEST_LINE {
            return Err(invalid("a line without end"));
        }
        let line = std::str::from_utf8(&line).map_err(|_| invalid("a line that is not text"))?;
        Ok(Some(line.trim().to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::{Answer, FakeLichess};
    use crate::{account, analysis, board};

    const ACCOUNT: &str = "Get https://lichess.org/api/account";
    const ME: &str = r#"{"id":"me","username":"Me"}"#;
    const POSITION: &str = "8/8/8/4k3/8/8/2P5/R2K3r w - - 0 1";

    /// After a 429, nothing at all goes to the server before the wait it asked for is over.
    #[test]
    fn leaves_lichess_alone_as_long_as_it_asks() {
        let lichess = FakeLichess::default();
        lichess.answer(
            ACCOUNT,
            [Answer::limited(Some("120")), Answer::text(200, ME)],
        );
        let client = lichess.client();
        let limited = |result: Result<(), Error>| match result {
            Err(Error::Limited { wait }) => wait,
            other => panic!("{other:?}"),
        };
        let seconds = Duration::from_secs;
        assert_eq!(limited(account(&client, "t").map(drop)), seconds(120));
        lichess.pass(seconds(119));
        assert_eq!(limited(account(&client, "t").map(drop)), seconds(1));
        assert_eq!(limited(board::play(&client, "t", "g1", "e2e4")), seconds(1));
        assert_eq!(
            limited(board::stream_events(&client, "t").map(drop)),
            seconds(1)
        );
        assert_eq!(lichess.asked().len(), 1, "the refused request alone");
        lichess.pass(seconds(1));
        assert_eq!(account(&client, "t").expect("the account").id, "me");
    }

    #[test]
    fn waits_a_minute_when_lichess_does_not_say() {
        let lichess = FakeLichess::default();
        lichess.answer(ACCOUNT, [Answer::limited(None)]);
        let result = account(&lichess.client(), "t");
        assert!(
            matches!(result, Err(Error::Limited { wait }) if wait == Duration::from_secs(60)),
            "{result:?}"
        );
    }

    /// The tablebase's limits are its own: a move still goes.
    #[test]
    fn a_limit_of_the_tablebase_does_not_hold_the_games_up() {
        let lichess = FakeLichess::default();
        lichess.answer(
            "Get https://tablebase.lichess.ovh/",
            [Answer::limited(None)],
        );
        lichess.answer(
            "Post https://lichess.org/api/board/game/g1/move/e2e4",
            [Answer::text(200, r#"{"ok":true}"#)],
        );
        let client = lichess.client();
        assert!(matches!(
            analysis::tablebase(&client, POSITION),
            Err(Error::Limited { .. })
        ));
        board::play(&client, "t", "g1", "e2e4").expect("the move");
    }

    #[test]
    fn an_answer_that_never_ends_is_given_up() {
        let lichess = FakeLichess::default();
        lichess.answer(ACCOUNT, [Answer::Drips]);
        let result = account(&lichess.client(), "t");
        assert!(
            matches!(&result, Err(Error::Io(e)) if e.kind() == io::ErrorKind::TimedOut),
            "{result:?}"
        );
    }

    #[test]
    fn a_silent_stream_times_out() {
        let lichess = FakeLichess::default();
        let events = "Get https://lichess.org/api/stream/event";
        lichess.answer(events, [Answer::Silent("{}\n".into())]);
        let mut stream = board::stream_events(&lichess.client(), "t").expect("stream");
        assert_eq!(stream.next_line().expect("line").as_deref(), Some("{}"));
        let error = stream.next_line().expect_err("silence");
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert_eq!(lichess.now(), board::IDLE);
    }

    #[test]
    fn a_line_without_end_is_refused() {
        let mut stream = Stream::new(Box::new(io::repeat(b'x')));
        let error = stream.next_line().expect_err("too long");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }
}
