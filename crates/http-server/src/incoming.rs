//! A request as it comes.

use std::io::{self, Read};

use crate::head::{Head, LONGEST, end};

/// A request whose head is not whole yet.
#[derive(Debug, Default)]
pub struct Incoming(Vec<u8>);

impl Incoming {
    /// Reads until the head is whole; `None` when nothing more comes for now, on a stream that
    /// does not block or gives up waiting.
    pub fn advance(&mut self, stream: &mut impl Read) -> io::Result<Option<Received>> {
        let mut chunk = [0; 512];
        loop {
            let n = match stream.read(&mut chunk) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            let from = self.0.len();
            let read = chunk.get(..n).ok_or(io::ErrorKind::InvalidData)?;
            self.0.extend_from_slice(read);
            match end(&self.0, from) {
                Some(end) if end <= LONGEST => {
                    let mut head = std::mem::take(&mut self.0);
                    let began = head.split_off(end);
                    return Ok(Some(Received { head, began }));
                }
                None if self.0.len() < LONGEST => {}
                _ => return Err(io::ErrorKind::InvalidData.into()),
            }
        }
    }
}

/// A request whose head is whole.
#[derive(Debug)]
pub struct Received {
    head: Vec<u8>,
    /// What came with it of the body.
    began: Vec<u8>,
}

impl Received {
    pub fn head(&self) -> io::Result<Head<'_>> {
        Head::parse(&self.head)
    }

    /// What came of the body with the head.
    pub fn began(&self) -> &[u8] {
        &self.began
    }

    /// The body, of the `length` that the caller takes: what came with the head, then what `rest`
    /// gives.
    pub fn body(&self, rest: impl Read, length: usize) -> io::Result<Vec<u8>> {
        let mut body = vec![0; length];
        self.began().chain(rest).read_exact(&mut body)?;
        Ok(body)
    }
}

/// The next request of a stream that blocks.
pub fn receive(stream: &mut impl Read) -> io::Result<Received> {
    let received = Incoming::default().advance(stream)?;
    received.ok_or_else(|| io::ErrorKind::TimedOut.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stream that gives its pieces one at a time, and has nothing for now between them.
    struct Pieces<'a>(Vec<&'a [u8]>);

    impl Read for Pieces<'_> {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            match self.0.pop() {
                None => Ok(0),
                Some([]) => Err(io::ErrorKind::WouldBlock.into()),
                Some(mut piece) => {
                    let n = piece.read(out)?;
                    self.0.push(piece);
                    Ok(n)
                }
            }
        }
    }

    #[test]
    fn a_request_in_two_pieces() {
        let text = b"POST /join HTTP/1.1\r\nContent-Length: 6\r\n\r\nssid=a";
        for cut in 1..text.len() {
            let (first, second) = text.split_at(cut);
            let mut stream = Pieces(vec![second, first]);
            let mut incoming = Incoming::default();
            let received = loop {
                if let Some(received) = incoming.advance(&mut stream).expect("read") {
                    break received;
                }
            };
            let head = received.head().expect("a head");
            assert_eq!((head.method, head.path), ("POST", "/join"));
            stream.0.retain(|piece| !piece.is_empty());
            let length = head.body_length().expect("said once");
            assert_eq!(received.body(&mut stream, length).expect("read"), b"ssid=a");
        }
    }

    #[test]
    fn a_head_without_end_is_given_up() {
        let kind = |read: io::Result<Received>| read.expect_err("no request").kind();
        let mut endless = io::repeat(b'a');
        assert_eq!(kind(receive(&mut endless)), io::ErrorKind::InvalidData);
        // The longest is taken, and not a byte more.
        let long = |length: usize| {
            let line = "GET / HTTP/1.1\r\nA: ";
            format!("{line}{}\r\n\r\n", "a".repeat(length - line.len() - 4))
        };
        let longest = receive(&mut long(LONGEST).as_bytes()).expect("read");
        assert_eq!(longest.head().expect("a head").get("a").len(), LONGEST - 23);
        let longer = receive(&mut long(LONGEST + 1).as_bytes());
        assert_eq!(kind(longer), io::ErrorKind::InvalidData);
        let mut cut = &b"GET / HTTP/1.1\r\n"[..];
        assert_eq!(kind(receive(&mut cut)), io::ErrorKind::UnexpectedEof);
        let mut silent = Pieces(vec![b""]);
        assert_eq!(kind(receive(&mut silent)), io::ErrorKind::TimedOut);
    }
}
