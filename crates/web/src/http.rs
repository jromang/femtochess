//! What goes out: an answer's head, and the content after it.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::time::{Duration, Instant};

use femtochess_storage::Opened;
use serde::Serialize;

use crate::api::{ErrorBody, WebError};

/// The game, the player's files and the keys are kept by no browser.
pub(super) const PRIVATE: &[(&str, &str)] = &[("Cache-Control", "no-store")];

/// How long a browser that is still sending may take to read why it was refused.
const LINGERS: Duration = Duration::from_secs(1);
/// What is read, of a stranger's body, once the answer is sent.
const STRANGERS_BODY: usize = 16 * 1024;

/// What a request is answered with.
#[derive(Debug)]
pub(crate) enum Content {
    Json(Vec<u8>),
    Bytes(Vec<u8>),
    /// A file on the card, sent as it is read.
    File(Opened, &'static str),
}

impl Content {
    pub(crate) fn games(file: Opened) -> Content {
        Content::File(file, "application/x-chess-pgn")
    }

    pub(crate) fn json(value: &impl Serialize) -> Result<Content, WebError> {
        serde_json::to_vec(value)
            .map(Content::Json)
            .map_err(|error| {
                log::error!("web: an answer that is not JSON: {error}");
                WebError::NoAnswer
            })
    }
}

/// An answer's head: the browser guesses no type and runs our own scripts alone. `more` says among
/// others what the browser may keep.
pub(crate) fn head(status: &str, mime: &str, length: u64, more: &[(&str, &str)]) -> Vec<u8> {
    headers(status, mime, length, more, None)
}

pub(crate) fn headers(
    status: &str,
    mime: &str,
    length: u64,
    more: &[(&str, &str)],
    asset: Option<&str>,
) -> Vec<u8> {
    let connections = match asset {
        Some("/club.html") => "ws:",
        _ => "https:",
    };
    let policy = format!(
        "default-src 'self'; media-src 'self' blob:; connect-src 'self' {connections}; frame-ancestors 'none'; object-src 'none'; base-uri 'none'"
    );
    let mut headers = vec![
        ("Content-Type", mime),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("Content-Security-Policy", policy.as_str()),
    ];
    headers.extend(more);
    femtochess_http_server::head(status, &headers, length).into_bytes()
}

fn reply(mut stream: &TcpStream, status: &str, mime: &str, data: &[u8]) -> io::Result<()> {
    stream.write_all(&head(status, mime, data.len() as u64, PRIVATE))?;
    stream.write_all(data)
}

/// Turns away what is not a request of our page.
pub(crate) fn deny(stream: &TcpStream) -> io::Result<()> {
    reply(stream, "403 Forbidden", "text/plain", b"Access denied")
}

pub(crate) fn not_found(stream: &TcpStream) -> io::Result<()> {
    reply(stream, "404 Not Found", "text/plain", b"Not found")
}

pub(crate) fn answer(mut stream: &TcpStream, outcome: Result<Content, WebError>) -> io::Result<()> {
    match outcome {
        Ok(Content::Json(data)) => reply(stream, "200 OK", "application/json", &data),
        Ok(Content::Bytes(data)) => reply(stream, "200 OK", "application/octet-stream", &data),
        Ok(Content::File(file, mime)) => {
            let head = head("200 OK", mime, file.length(), PRIVATE);
            stream.write_all(&head)?;
            let length = file.length();
            io::copy(&mut file.take(length), &mut stream).map(drop)
        }
        Err(code) => {
            let body = serde_json::to_vec(&ErrorBody { code })?;
            reply(stream, code.status(), "application/json", &body)
        }
    }
}

/// Closes a connection whose request was not read to its end. A close with bytes unread resets
/// the connection, and the browser then loses the answer with it. A stranger keeps nobody
/// waiting: of theirs, only what has already come is read.
pub(crate) fn close(mut stream: TcpStream, trusted: bool) -> io::Result<()> {
    stream.shutdown(Shutdown::Write)?;
    if trusted {
        stream.set_read_timeout(Some(LINGERS))?;
    } else {
        stream.set_nonblocking(true)?;
    }
    let until = Instant::now() + LINGERS;
    let mut block = [0; 1024];
    let mut read = 0;
    while Instant::now() < until && (trusted || read < STRANGERS_BODY) {
        match stream.read(&mut block)? {
            0 => break,
            n => read += n,
        }
    }
    Ok(())
}
