//! What the tests put in place of Lichess and of the time.

use std::collections::VecDeque;
use std::io::{self, Cursor, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use femtochess_platform::{HTTP_SILENCE, Http, HttpRequest, HttpResponse, response_headers};

use crate::client::Client;
use crate::clock::Clock;

/// A request as the fake server saw it, and when.
#[derive(Clone, Debug)]
pub(crate) struct Asked {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub at: Duration,
}

/// How the fake server answers.
#[derive(Clone, Debug)]
pub(crate) enum Answer {
    Text {
        status: u16,
        retry_after: Option<&'static str>,
        body: String,
    },
    /// The network fails.
    Fails(io::ErrorKind),
    /// This text, then nothing more on a connection still open.
    Silent(String),
    /// A space every ten seconds, for ever.
    Drips,
}

impl Answer {
    pub(crate) fn text(status: u16, body: &str) -> Answer {
        Answer::Text {
            status,
            retry_after: None,
            body: body.into(),
        }
    }

    /// Too many requests.
    pub(crate) fn limited(retry_after: Option<&'static str>) -> Answer {
        Answer::Text {
            status: 429,
            retry_after,
            body: r#"{"error":"Too many requests. Try again later."}"#.into(),
        }
    }
}

#[derive(Debug, Default)]
struct State {
    now: Duration,
    /// By the start of the requests ("Get https://…"): the answers in turn, the last one
    /// again and again.
    answers: Vec<(String, VecDeque<Answer>)>,
    asked: Vec<Asked>,
}

/// A Lichess in memory, with its own time: a wait on it takes no time, and moves it on.
#[derive(Clone, Debug, Default)]
pub(crate) struct FakeLichess(Arc<Mutex<State>>);

impl FakeLichess {
    /// One answer (its status and body) for each start of a request.
    pub(crate) fn new(answers: &[(&str, u16, &str)]) -> FakeLichess {
        let lichess = FakeLichess::default();
        for &(start, status, body) in answers {
            lichess.answer(start, [Answer::text(status, body)]);
        }
        lichess
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Answers the requests that start so, in turn, in place of what was said before.
    pub(crate) fn answer(&self, start: &str, answers: impl IntoIterator<Item = Answer>) {
        let mut state = self.state();
        state.answers.retain(|(s, _)| s != start);
        state
            .answers
            .push((start.into(), answers.into_iter().collect()));
    }

    pub(crate) fn asked(&self) -> Vec<Asked> {
        self.state().asked.clone()
    }

    /// When the requests whose URL ends so came.
    pub(crate) fn times(&self, url_end: &str) -> Vec<Duration> {
        let state = self.state();
        let wanted = state.asked.iter().filter(|a| a.url.ends_with(url_end));
        wanted.map(|a| a.at).collect()
    }

    pub(crate) fn pass(&self, time: Duration) {
        self.state().now += time;
    }

    pub(crate) fn client(&self) -> Client {
        Client::new(Arc::new(self.clone()), Arc::new(self.clone()))
    }

    /// Whether the test holds the last handle: every thread that had one has ended.
    pub(crate) fn is_left_alone(&self) -> bool {
        Arc::strong_count(&self.0) == 1
    }
}

impl Clock for FakeLichess {
    fn now(&self) -> Duration {
        self.state().now
    }

    fn sleep(&self, wait: Duration) {
        self.pass(wait);
        std::thread::yield_now();
    }
}

impl Http for FakeLichess {
    fn send(&self, r: &HttpRequest<'_>) -> io::Result<HttpResponse> {
        let request = format!("{:?} {}", r.method, r.url);
        let mut state = self.state();
        let at = state.now;
        state.asked.push(Asked {
            url: r.url.to_string(),
            headers: r
                .headers
                .iter()
                .map(|&(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            body: String::from_utf8_lossy(r.body).into_owned(),
            at,
        });
        let answers = state
            .answers
            .iter_mut()
            .find(|(start, _)| request.starts_with(start.as_str()))
            .map(|(_, answers)| answers)
            .ok_or_else(|| io::Error::other(format!("no answer for {request}")))?;
        let answer = if answers.len() > 1 {
            answers.pop_front()
        } else {
            answers.front().cloned()
        };
        drop(state);
        let quiet = |text: String, wait, last| Quiet {
            text: Cursor::new(text.into_bytes()),
            clock: self.clone(),
            wait,
            last,
        };
        let (status, retry_after, body): (_, _, Box<dyn Read + Send>) =
            match answer.expect("a list of answers holds one at least") {
                Answer::Text {
                    status,
                    retry_after,
                    body,
                } => (
                    status,
                    retry_after,
                    Box::new(Cursor::new(body.into_bytes())),
                ),
                Answer::Fails(kind) => return Err(kind.into()),
                Answer::Silent(text) => {
                    let silence = r.silence.unwrap_or(HTTP_SILENCE);
                    (200, None, Box::new(quiet(text, silence, Last::TimesOut)))
                }
                Answer::Drips => {
                    let drop = quiet(String::new(), Duration::from_secs(10), Last::Drips);
                    (200, None, Box::new(drop))
                }
            };
        Ok(HttpResponse {
            status,
            headers: response_headers(|name| {
                retry_after
                    .filter(|_| name == "Retry-After")
                    .map(str::to_owned)
            }),
            body,
        })
    }
}

/// What a [`Quiet`] body does after its text and its wait.
#[derive(Clone, Copy, Debug)]
enum Last {
    TimesOut,
    Drips,
}

/// A text, then a wait on the fake clock.
struct Quiet {
    text: Cursor<Vec<u8>>,
    clock: FakeLichess,
    wait: Duration,
    last: Last,
}

impl Read for Quiet {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = self.text.read(out)?;
        if n > 0 {
            return Ok(n);
        }
        self.clock.sleep(self.wait);
        match self.last {
            Last::TimesOut => Err(io::ErrorKind::TimedOut.into()),
            Last::Drips => {
                out[0] = b' ';
                Ok(1)
            }
        }
    }
}

/// A browser's request; the whole answer.
pub(crate) fn get(to: SocketAddr, target: &str) -> String {
    get_in(to, target, "")
}

/// A page asked for in the languages of a browser (`Accept-Language`, if any).
pub(crate) fn get_in(to: SocketAddr, target: &str, languages: &str) -> String {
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

pub(crate) fn header<'a>(answer: &'a str, name: &str) -> Option<&'a str> {
    answer
        .lines()
        .find_map(|l| l.strip_prefix(name)?.strip_prefix(": "))
}
