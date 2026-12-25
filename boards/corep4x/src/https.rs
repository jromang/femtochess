//! HTTPS ([`platform::Http`]): ESP-IDF's HTTP client (`esp_http_client`, through
//! `esp-idf-svc`), its TLS by mbedTLS with ESP-IDF's certificate bundle, mbedTLS's buffers in
//! PSRAM (`CONFIG_MBEDTLS_EXTERNAL_MEM_ALLOC`: some 40 to 50 KB a session). One connection a
//! request, closed when its body is dropped.
//!
//! Bodies are read as they come: Lichess's streams (a game's moves, NDJSON) last a whole game, and
//! each line must reach the application when it arrives. ESP-IDF's `esp_http_client_read` fills
//! the whole buffer it is given, waiting up to its timeout for the rest; so a read here waits for
//! one byte (as long as the stream is silent, up to the request's limit), then takes what has already
//! come without waiting (the client's timeout set to 0 for that read).
//!
//! Timeouts: the PC's (`sim/src/net.rs`), 10 s to connect, and 10 s here for the response's
//! headers and each write; a body may be silent as long as its request says
//! ([`HttpRequest::silence`]), else [`HTTP_SILENCE`], so that a connection the network lost does
//! not hold its thread for ever. TCP keep-alives may notice a dead connection sooner.
//!
//! Redirects (#58): a GET follows them here, not in ESP-IDF's client, which refuses a relative
//! `Location` from an HTTPS server (`esp_http_client_set_redirection`: only `https://…` targets),
//! and Hugging Face answers its small files' `resolve/` URLs with one (`/api/resolve-cache/…`);
//! its large files go to its CDN, by a signed URL of some 1.1 KB. Each hop is a connection of its
//! own, the last one closed first (one TLS session at a time), up to [`MAX_REDIRECTS`]; never
//! from HTTPS down to HTTP; the `Authorization` header never follows one (as ureq's default on the
//! PC). A POST or a DELETE answered by a redirect gets that answer, as before.
//!
//! The buffers, against Hugging Face's answers measured on 2026-12-18 (`curl --http1.1`): its
//! redirect's headers 2.7 to 2.9 KB, their longest line its `Location` (1,049 to 1,162 bytes); the
//! request line to its CDN 1,029 to 1,142 bytes. **The request line must fit the send buffer**
//! (`buffer_size_tx`: ESP-IDF's client writes it whole, else "Out of buffer"), hence
//! [`SEND_BUFFER`] at more than three times that. The response's headers are not bound by the
//! receive buffer: ESP-IDF's parser takes them as they come, each value appended across reads
//! (`http_on_header_value`), up to its parser's limit of 80 KB in all (`HTTP_MAX_HEADER_SIZE`).
//! Both buffers are allocated by ESP-IDF with each connection, in PSRAM (above
//! `CONFIG_SPIRAM_MALLOC_ALWAYSINTERNAL`, 1 KB).
//!
//! Headers are never logged: they may hold the Lichess token. A redirect is logged by its hosts
//! only (a CDN's URL carries its signature).

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use esp_idf_svc::handle::RawHandle;
use esp_idf_svc::http::Method as EspMethod;
use esp_idf_svc::http::client::{Configuration, EspHttpConnection, FollowRedirectsPolicy};
use esp_idf_svc::sys::{self, EspError};
use femtochess_platform::{
    HTTP_SILENCE, Http, HttpRequest, HttpResponse, Method, REDIRECTS, redirect_target,
    response_headers,
};
use log::info;

/// Connecting, the response's headers, each write (the PC's connect timeout).
const TIMEOUT: Duration = Duration::from_secs(10);
/// The client's buffers: received (what each read of the connection takes; not a bound on the
/// headers), sent (the request line whole, then the headers in turn: a CDN's signed URL is some
/// 1.1 KB).
const RECEIVE_BUFFER: usize = 4096;
const SEND_BUFFER: usize = 4096;
/// The redirects a GET follows (ureq on the PC: 10). Hugging Face's files take one.
const MAX_REDIRECTS: usize = 5;
/// TCP keep-alives: after 20 s of silence, every 5 s, 3 unanswered and the connection is dead.
const KEEP_ALIVE: (usize, usize, usize) = (20, 5, 3);
/// The same as the PC's.
const USER_AGENT: &str = "FemtoChess";

/// The first request is logged with its time and the memory it took, for the bring-up.
static FIRST: AtomicBool = AtomicBool::new(true);

/// ESP-IDF's HTTPS client.
#[derive(Debug, Default)]
pub(crate) struct Https;

impl Http for Https {
    fn send(&self, request: &HttpRequest<'_>) -> io::Result<HttpResponse> {
        let first = FIRST.swap(false, Ordering::Relaxed);
        let before = first.then(|| (Instant::now(), crate::tasks::heap()));
        let mut url = request.url.to_string();
        let mut headers: Vec<(&str, &str)> = request.headers.to_vec();
        let mut redirects = 0;
        loop {
            let (connection, status) = open(&url, request.method, &headers, request.body)?;
            let location = (request.method == Method::Get && REDIRECTS.contains(&status))
                .then(|| connection.header("Location").map(str::to_owned))
                .flatten();
            let Some(location) = location else {
                if let Some((started, (internal, psram))) = before {
                    let (now_internal, now_psram) = crate::tasks::heap();
                    info!(
                        "https: the first request ({}): {status} in {:?}; while its connection \
                         is open, internal RAM {} KB less, PSRAM {} KB less",
                        host(&url),
                        started.elapsed(),
                        internal.saturating_sub(now_internal) / 1024,
                        psram.saturating_sub(now_psram) / 1024
                    );
                }
                return Ok(HttpResponse {
                    status,
                    headers: response_headers(|name| connection.header(name).map(str::to_owned)),
                    body: Box::new(Body {
                        connection,
                        silence: request.silence.unwrap_or(HTTP_SILENCE),
                        done: false,
                    }),
                });
            };
            // This hop's connection closed before the next one opens.
            drop(connection);
            let from = host(&url).to_string();
            if redirects == MAX_REDIRECTS {
                return Err(io::Error::other(format!(
                    "{from}: more than {MAX_REDIRECTS} redirects"
                )));
            }
            redirects += 1;
            url = redirect_target(&url, &location).ok_or_else(|| {
                io::Error::other(format!("{from}: a redirect ({status}) not followed"))
            })?;
            headers.retain(|(name, _)| !name.eq_ignore_ascii_case("Authorization"));
            info!("https: {status} from {from}: on to {}", host(&url));
        }
    }
}

/// One request to `url` on a connection of its own, its headers fetched: the connection, the
/// response's status. Redirects are the caller's.
fn open(
    url: &str,
    method: Method,
    headers: &[(&str, &str)],
    body: &[u8],
) -> io::Result<(EspHttpConnection, u16)> {
    let host = host(url).to_string();
    let error = |e: EspError| io::Error::other(format!("{host}: {e}"));
    let mut connection = EspHttpConnection::new(&Configuration {
        buffer_size: Some(RECEIVE_BUFFER),
        buffer_size_tx: Some(SEND_BUFFER),
        timeout: Some(TIMEOUT),
        // Followed by `Https::send`, a GET's only (as ureq on the PC).
        follow_redirects_policy: FollowRedirectsPolicy::FollowNone,
        crt_bundle_attach: Some(sys::esp_crt_bundle_attach),
        keep_alive_enable: true,
        keep_alive_idle: Some(KEEP_ALIVE.0),
        keep_alive_interval: Some(KEEP_ALIVE.1),
        keep_alive_count: Some(KEEP_ALIVE.2),
        ..Default::default()
    })
    .map_err(error)?;
    let length = body.len().to_string();
    let mut headers = headers.to_vec();
    if !headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("User-Agent"))
    {
        headers.push(("User-Agent", USER_AGENT));
    }
    // A length always for a POST (without it, ESP-IDF's client sends the body chunked).
    if method == Method::Post || !body.is_empty() {
        headers.push(("Content-Length", &length));
    }
    let esp_method = match method {
        Method::Get => EspMethod::Get,
        Method::Post => EspMethod::Post,
        Method::Delete => EspMethod::Delete,
    };
    connection
        .initiate_request(esp_method, url, &headers)
        .map_err(error)?;
    connection.write_all(body).map_err(error)?;
    connection.initiate_response().map_err(error)?;
    let status = connection.status();
    Ok((connection, status))
}

/// A response's body, read as it arrives.
struct Body {
    connection: EspHttpConnection,
    /// How long a read waits for the first byte.
    silence: Duration,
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
                EspError::from(n).map_or_else(|| format!("error {n}"), |e| e.to_string()),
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
            let left = self.silence.saturating_sub(silent_since.elapsed());
            if left.is_zero() {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("no data for {} s", self.silence.as_secs()),
                ));
            }
            // At least a millisecond: 0 would not wait at all.
            let wait = left.min(TIMEOUT).as_millis().max(1) as i32;
            if let Some(n) = self.read_with(&mut buf[..1], wait)? {
                break n;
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
