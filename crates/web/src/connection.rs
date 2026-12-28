//! Connections that do not hold the worker up. Anyone on the network may open one, send its
//! request a byte at a time or never read the answer: until a request is whole, and while a page's
//! file is sent, the sockets do not block, and the worker goes from one to the next.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use crate::{TIMEOUT, http};
use femtochess_http_server::{Incoming, Received};
use femtochess_storage::Opened;

/// The connections kept in each state. The oldest gives its place to a new one.
const KEPT: usize = 8;
/// How long a file may take to leave.
const SENDING: Duration = Duration::from_secs(20);

/// A request whose head is whole, and its connection, blocking again.
#[derive(Debug)]
pub(crate) struct Asked {
    pub(crate) stream: TcpStream,
    pub(crate) received: Received,
}

struct Waiting {
    stream: TcpStream,
    incoming: Incoming,
    since: Instant,
}

pub(super) struct Sending {
    stream: TcpStream,
    head: Vec<u8>,
    body: Body,
    sent: usize,
    since: Instant,
}

enum Body {
    Asset(&'static [u8]),
    File(io::Take<Opened>),
}

/// Whether a connection is done with, one way or the other.
enum Step {
    Wait,
    Done,
}

/// The connections that wait for their request's head, and those a file is sent to.
#[derive(Default)]
pub(crate) struct Connections {
    waiting: Vec<Waiting>,
    sending: Vec<Sending>,
}

impl Connections {
    pub(crate) fn is_sending(&self) -> bool {
        !self.sending.is_empty()
    }

    pub(crate) fn accept(&mut self, stream: TcpStream) -> io::Result<()> {
        stream.set_nonblocking(true)?;
        if self.waiting.len() == KEPT {
            self.waiting.remove(0);
        }
        self.waiting.push(Waiting {
            stream,
            incoming: Incoming::default(),
            since: Instant::now(),
        });
        Ok(())
    }

    /// Sends `head` then `body`, as fast as the other side takes them.
    pub(crate) fn send(
        &mut self,
        stream: TcpStream,
        head: Vec<u8>,
        body: &'static [u8],
    ) -> io::Result<()> {
        stream.set_nonblocking(true)?;
        self.queue(Sending {
            stream,
            head,
            body: Body::Asset(body),
            sent: 0,
            since: Instant::now(),
        });
        Ok(())
    }

    fn queue(&mut self, sending: Sending) {
        if self.sending.len() == KEPT {
            self.sending.remove(0);
        }
        self.sending.push(sending);
    }

    /// A phone buffering its voice must not delay the live clock or other requests.
    pub(super) fn reply(
        &mut self,
        stream: TcpStream,
        outcome: Result<http::Content, crate::api::WebError>,
        pending: bool,
        owner: bool,
    ) -> io::Result<()> {
        match outcome {
            Ok(http::Content::File(file, mime)) if !pending => {
                self.queue(Sending::file(stream, file, mime)?);
            }
            other => {
                http::answer(&stream, other)?;
                if pending {
                    http::close(stream, owner)?;
                }
            }
        }
        Ok(())
    }

    /// Reads and writes what can be at once. The next request whose head is whole, if any.
    pub(crate) fn advance(&mut self) -> Option<Asked> {
        self.sending
            .retain_mut(|sending| matches!(sending.advance(), Ok(Step::Wait)));
        let mut at = 0;
        while let Some(waiting) = self.waiting.get_mut(at) {
            match waiting.advance() {
                Ok(None) => at += 1,
                Ok(Some(received)) => {
                    let stream = self.waiting.remove(at).stream;
                    return Some(Asked { stream, received });
                }
                Err(_) => {
                    self.waiting.remove(at);
                }
            }
        }
        None
    }
}

impl Waiting {
    fn advance(&mut self) -> io::Result<Option<Received>> {
        if self.since.elapsed() > TIMEOUT {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let Some(received) = self.incoming.advance(&mut self.stream)? else {
            return Ok(None);
        };
        self.stream.set_nonblocking(false)?;
        self.stream.set_read_timeout(Some(TIMEOUT))?;
        self.stream.set_write_timeout(Some(TIMEOUT))?;
        Ok(Some(received))
    }
}

impl Sending {
    pub(super) fn file(stream: TcpStream, file: Opened, mime: &str) -> io::Result<Self> {
        stream.set_nonblocking(true)?;
        let length = file.length();
        let head = http::head("200 OK", mime, length, http::PRIVATE);
        Ok(Self {
            stream,
            head,
            body: Body::File(file.take(length)),
            sent: 0,
            since: Instant::now(),
        })
    }

    pub(super) fn pending(&mut self) -> bool {
        matches!(self.advance(), Ok(Step::Wait))
    }

    fn advance(&mut self) -> io::Result<Step> {
        if self.since.elapsed() > SENDING {
            return Err(io::ErrorKind::TimedOut.into());
        }
        loop {
            let rest = match self.head.get(self.sent..) {
                Some(head) if !head.is_empty() => head,
                _ => match &mut self.body {
                    Body::Asset(bytes) => &bytes[self.sent - self.head.len()..],
                    Body::File(file) => {
                        if file.limit() == 0 {
                            return Ok(Step::Done);
                        }
                        // Reuse the header buffer and read at most one block per worker turn.
                        self.head.resize(8192, 0);
                        let n = file.read(&mut self.head)?;
                        if n == 0 {
                            return Err(io::ErrorKind::UnexpectedEof.into());
                        }
                        self.head.truncate(n);
                        self.sent = 0;
                        self.since = Instant::now();
                        return Ok(Step::Wait);
                    }
                },
            };
            if rest.is_empty() {
                return Ok(Step::Done);
            }
            match self.stream.write(rest) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(n) => self.sent += n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(Step::Wait),
                Err(e) => return Err(e),
            }
        }
    }
}
