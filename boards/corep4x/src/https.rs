//! HTTPS ([`platform::Http`]): ESP-IDF's HTTP client (`esp_http_client`, through
//! `esp-idf-svc`), its TLS by mbedTLS with ESP-IDF's certificate bundle, mbedTLS's buffers in
//! PSRAM (`CONFIG_MBEDTLS_EXTERNAL_MEM_ALLOC`: some 40 to 50 KB a session). One connection a
//! request, closed when its body is dropped.
//!
//! Bodies are read as they come: Lichess's streams (a game's moves, NDJSON) last a whole game, and
//! each line must reach the application when it arrives. ESP-IDF's `esp_http_client_read` fills
//! the whole buffer it is given, waiting up to its timeout for the rest; so a read here waits for
//! one byte (as long as the stream is silent, up to [`SILENCE`]), then takes what has already
//! come without waiting (the client's timeout set to 0 for that read).
//!
//! Timeouts: the PC's (`sim/src/net.rs`), 10 s to connect, and 10 s here for the response's
//! headers and each write; a body may be silent [`SILENCE`] (the application's own limits are
//! shorter: `femtochess_lichess::board::IDLE`, `SEEK_IDLE`), so that a connection the network lost
//! does not hold its thread for ever. TCP keep-alives notice a dead connection sooner.
//!
//! Headers are never logged: they may hold the Lichess token.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use esp_idf_svc::handle::RawHandle;
use esp_idf_svc::http::Method as EspMethod;
use esp_idf_svc::http::client::{Configuration, EspHttpConnection, FollowRedirectsPolicy};
use esp_idf_svc::sys::{self, EspError};
use femtochess_platform::{Http, HttpRequest, HttpResponse, Method};
use log::info;

/// Connecting, the response's headers, each write (the PC's connect timeout).
const TIMEOUT: Duration = Duration::from_secs(10);
/// How long a body may be silent before its read gives up.
const SILENCE: Duration = Duration::from_secs(90);
/// The client's buffers: received (a response's header lines must fit: ESP-IDF's strict header
/// buffer), sent (the request line, a long URL, the headers).
const RECEIVE_BUFFER: usize = 4096;
const SEND_BUFFER: usize = 2048;
/// TCP keep-alives: after 20 s of silence, every 5 s, 3 unanswered and the connection is dead.
const KEEP_ALIVE: (usize, usize, usize) = (20, 5, 3);
/// The same as the PC's.
const USER_AGENT: &str = "FemtoChess";

/// The first request is logged with its time and the memory it took, for the bring-up.
static FIRST: AtomicBool = AtomicBool::new(true);

/// ESP-IDF's HTTPS client.
#[derive(Debug, Default)]
pub struct Https;

impl Http for Https {
    fn send(&self, request: &HttpRequest<'_>) -> io::Result<HttpResponse> {
        let first = FIRST.swap(false, Ordering::Relaxed);
        let before = first.then(|| (Instant::now(), crate::tasks::heap()));
        let host = host(request.url).to_string();
        let error = |e: EspError| io::Error::other(format!("{host}: {e}"));
        let mut connection = EspHttpConnection::new(&Configuration {
            buffer_size: Some(RECEIVE_BUFFER),
            buffer_size_tx: Some(SEND_BUFFER),
            timeout: Some(TIMEOUT),
            // As ureq on the PC: only GET and HEAD follow redirects.
            follow_redirects_policy: FollowRedirectsPolicy::FollowGetHead,
            crt_bundle_attach: Some(sys::esp_crt_bundle_attach),
            keep_alive_enable: true,
            keep_alive_idle: Some(KEEP_ALIVE.0),
            keep_alive_interval: Some(KEEP_ALIVE.1),
            keep_alive_count: Some(KEEP_ALIVE.2),
            ..Default::default()
        })
        .map_err(error)?;
        let length = request.body.len().to_string();
        let mut headers: Vec<(&str, &str)> = request.headers.to_vec();
        if !headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("User-Agent"))
        {
            headers.push(("User-Agent", USER_AGENT));
        }
        // A length always for a POST (without it, ESP-IDF's client sends the body chunked).
        if request.method == Method::Post || !request.body.is_empty() {
            headers.push(("Content-Length", &length));
        }
        let method = match request.method {
            Method::Get => EspMethod::Get,
            Method::Post => EspMethod::Post,
            Method::Delete => EspMethod::Delete,
        };
        connection
            .initiate_request(method, request.url, &headers)
            .map_err(error)?;
        connection.write_all(request.body).map_err(error)?;
        connection.initiate_response().map_err(error)?;
        let status = connection.status();
        if let Some((started, (internal, psram))) = before {
            let (now_internal, now_psram) = crate::tasks::heap();
            info!(
                "https: the first request ({host}): {status} in {:?}; while its connection is \
                 open, internal RAM {} KB less, PSRAM {} KB less",
                started.elapsed(),
                internal.saturating_sub(now_internal) / 1024,
                psram.saturating_sub(now_psram) / 1024
            );
        }
        Ok(HttpResponse {
            status,
            body: Box::new(Body {
                connection,
                done: false,
            }),
        })
    }
}

/// A response's body, read as it arrives.
struct Body {
    connection: EspHttpConnection,
    done: bool,
}

// SAFETY: ESP-IDF's HTTP client has no thread affinity, and the connection is used only through
// this body, by one thread at a time (`&mut self`). The connection's event handler, which holds
// a pointer into it, is set only while its headers are fetched (`initiate_response`, before the
// body exists) and removed after.
unsafe impl Send for Body {}

impl Body {
    /// One `esp_http_client_read` into `buf`, with the client's timeout set to `timeout_ms`:
    /// the bytes read, 0 at the body's end, `None` when nothing came in time.
    fn read_with(&mut self, buf: &mut [u8], timeout_ms: i32) -> io::Result<Option<usize>> {
        let client = self.connection.handle();
        // SAFETY: the client is alive as long as `self.connection`; setting its timeout only
        // writes a field of it.
        EspError::convert(unsafe { sys::esp_http_client_set_timeout_ms(client, timeout_ms) })
            .map_err(io::Error::other)?;
        let len = i32::try_from(buf.len()).unwrap_or(i32::MAX);
        // SAFETY: `buf` is valid for `len` bytes, which the client writes at most; the response's
        // headers are fetched (`initiate_response`).
        let n = unsafe { sys::esp_http_client_read(client, buf.as_mut_ptr().cast(), len) };
        match n {
            n if n >= 0 => Ok(Some(n as usize)),
            n if n == -sys::ESP_ERR_HTTP_EAGAIN => Ok(None),
            n => Err(io::Error::other(
                EspError::from(n)
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| format!("error {n}")),
            )),
        }
    }
}

impl io::Read for Body {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.done {
            return Ok(0);
        }
        // The first byte, waiting as long as the stream is silent.
        let silent_since = Instant::now();
        let first = loop {
            match self.read_with(&mut buf[..1], TIMEOUT.as_millis() as i32)? {
                Some(n) => break n,
                None if silent_since.elapsed() >= SILENCE => {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        format!("no data for {} s", SILENCE.as_secs()),
                    ));
                }
                None => {}
            }
        };
        if first == 0 {
            self.done = true;
            return Ok(0);
        }
        // Then what has already come, without waiting (an error shows at the next read).
        let more = self.read_with(&mut buf[1..], 0).ok().flatten().unwrap_or(0);
        Ok(1 + more)
    }
}

/// The host of `url`, for errors (never the path or the query, never a header).
fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}
