//! Connections that do not hold the worker up. Anyone on the network may open one, send its
//! request a byte at a time or never read the answer: until a request is whole, and while a page's
//! file is sent, the sockets do not block, and the worker goes from one to the next.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use crate::{HEADER, TIMEOUT};

/// The connections kept in each state. The oldest gives its place to a new one.
const KEPT: usize = 8;
/// How long a file may take to leave.
const SENDING: Duration = Duration::from_secs(20);

/// A request whose head is whole: the connection, blocking again, what was read, and where the
/// head ends in it.
#[derive(Debug)]
pub(crate) struct Asked {
    pub(crate) stream: TcpStream,
    pub(crate) read: Vec<u8>,
    pub(crate) end: usize,
}

struct Waiting {
    stream: TcpStream,
    read: Vec<u8>,
    since: Instant,
}

struct Sending {
    stream: TcpStream,
    head: Vec<u8>,
    body: &'static [u8],
    sent: usize,
    since: Instant,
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
            read: Vec::new(),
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
        if self.sending.len() == KEPT {
            self.sending.remove(0);
        }
        self.sending.push(Sending {
            stream,
            head,
            body,
            sent: 0,
            since: Instant::now(),
        });
        Ok(())
    }

    /// Reads and writes what can be at once. The next request whose head is whole, if any.
    pub(crate) fn advance(&mut self) -> Option<Asked> {
        self.sending
            .retain_mut(|sending| matches!(sending.advance(), Ok(Step::Wait)));
        let mut asked = None;
        self.waiting.retain_mut(|waiting| {
            if asked.is_some() {
                return true;
            }
            match waiting.advance() {
                Ok(None) => true,
                Ok(Some(whole)) => {
                    asked = Some(whole);
                    false
                }
                Err(_) => false,
            }
        });
        asked
    }
}

impl Waiting {
    fn advance(&mut self) -> io::Result<Option<Asked>> {
        if self.since.elapsed() > TIMEOUT {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let mut chunk = [0; 512];
        loop {
            let n = match self.stream.read(&mut chunk) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
                Err(e) => return Err(e),
            };
            // The end may straddle two reads.
            let from = self.read.len().saturating_sub(3);
            self.read.extend_from_slice(&chunk[..n]);
            if let Some(at) = self.read[from..].windows(4).position(|w| w == b"\r\n\r\n") {
                self.stream.set_nonblocking(false)?;
                self.stream.set_read_timeout(Some(TIMEOUT))?;
                self.stream.set_write_timeout(Some(TIMEOUT))?;
                return Ok(Some(Asked {
                    stream: self.stream.try_clone()?,
                    read: std::mem::take(&mut self.read),
                    end: from + at + 4,
                }));
            }
            if self.read.len() >= HEADER {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
    }
}

impl Sending {
    fn advance(&mut self) -> io::Result<Step> {
        if self.since.elapsed() > SENDING {
            return Err(io::ErrorKind::TimedOut.into());
        }
        loop {
            let rest = match self.head.get(self.sent..) {
                Some(head) if !head.is_empty() => head,
                _ => &self.body[self.sent - self.head.len()..],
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
