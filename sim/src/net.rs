//! The simulator's HTTPS client, over ureq (rustls). Headers are never logged: they may hold
//! the Lichess token.

use std::io;
use std::time::Duration;

use femtochess_platform::{
    HTTP_SILENCE, Http, HttpRequest, HttpResponse, Method, response_headers,
};
use ureq::{Agent, RequestBuilder};

/// Connecting, then the response's headers: the board's limits (`boards/corep4x/src/https.rs`).
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub(crate) struct UreqHttp {
    agent: Agent,
}

impl UreqHttp {
    pub(crate) fn new() -> UreqHttp {
        let config = Agent::config_builder()
            // Every status is an answer: the callers read Lichess's error bodies.
            .http_status_as_error(false)
            .timeout_connect(Some(TIMEOUT))
            .timeout_recv_response(Some(TIMEOUT))
            .user_agent("FemtoChess")
            .build();
        UreqHttp {
            agent: config.into(),
        }
    }
}

/// The request's own headers, and how long the server may be silent.
fn prepared<Any>(
    mut builder: RequestBuilder<Any>,
    request: &HttpRequest<'_>,
) -> RequestBuilder<Any> {
    for &(name, value) in request.headers {
        builder = builder.header(name, value);
    }
    builder
        .config()
        .timeout_per_read(Some(request.silence.unwrap_or(HTTP_SILENCE)))
        .build()
}

impl Http for UreqHttp {
    fn send(&self, r: &HttpRequest<'_>) -> io::Result<HttpResponse> {
        let result = match r.method {
            Method::Get => prepared(self.agent.get(r.url), r).call(),
            Method::Delete => prepared(self.agent.delete(r.url), r).call(),
            Method::Post => prepared(self.agent.post(r.url), r).send(r.body),
        };
        let response = result.map_err(|e| timed_out(e.into_io()))?;
        let headers = response_headers(|name| {
            let value = response.headers().get(name)?;
            Some(String::from_utf8_lossy(value.as_bytes()).into_owned())
        });
        Ok(HttpResponse {
            status: response.status().as_u16(),
            headers,
            body: Box::new(Body(response.into_body().into_reader())),
        })
    }
}

/// A response's body, whose silence is an [`io::ErrorKind::TimedOut`].
struct Body(ureq::BodyReader<'static>);

impl io::Read for Body {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf).map_err(timed_out)
    }
}

/// ureq's timeouts come as [`io::ErrorKind::Other`]: given their kind.
fn timed_out(e: io::Error) -> io::Error {
    let timeout = e
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<ureq::Error>())
        .is_some_and(|inner| matches!(inner, ureq::Error::Timeout(_)));
    if timeout {
        io::Error::new(io::ErrorKind::TimedOut, e)
    } else {
        e
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};

    /// A server of one request, on this PC: it sends `answer`, then nothing more. Its URL, and
    /// its thread, which ends with the connection it holds.
    fn serve(answer: &'static str) -> (String, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        let url = format!("http://{}/", listener.local_addr().expect("address"));
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("a client");
            read_head(&stream);
            stream.write_all(answer.as_bytes()).expect("sent");
            // Until the client hangs up.
            let _ = stream.read(&mut [0]);
        });
        (url, server)
    }

    fn read_head(stream: &TcpStream) {
        let mut lines = BufReader::new(stream).lines();
        while lines.next().is_some_and(|l| !l.expect("a line").is_empty()) {}
    }

    fn get(url: &str, silence: Duration) -> HttpResponse {
        UreqHttp::new()
            .send(&HttpRequest {
                method: Method::Get,
                url,
                headers: &[],
                body: &[],
                silence: Some(silence),
            })
            .expect("an answer")
    }

    /// The connection is still open, but nothing comes: the read gives up by itself, and closes
    /// it.
    #[test]
    fn a_dead_connection_does_not_hold_its_reader() {
        let (url, server) =
            serve("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\n{}\n\r\n");
        let mut response = get(&url, Duration::from_millis(100));
        let mut line = [0; 3];
        response.body.read_exact(&mut line).expect("the first line");
        assert_eq!(&line, b"{}\n");
        let error = response.body.read(&mut line).expect_err("silence");
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        drop(response);
        server.join().expect("the connection closed");
    }

    #[test]
    fn hands_over_the_wait_a_server_asks_for() {
        let (url, server) = serve(
            "HTTP/1.1 429 Too Many Requests\r\nretry-after: 120\r\nContent-Length: 0\r\n\r\n",
        );
        let response = get(&url, Duration::from_secs(5));
        assert_eq!(response.status, 429);
        assert_eq!(response.header("Retry-After"), Some("120"));
        // The agent keeps an idle connection: gone with it.
        drop(response);
        server.join().expect("the connection closed");
    }
}
