//! The simulator's HTTPS client, over ureq (rustls). Headers are never logged: they may hold
//! the Lichess token.

use std::io;
use std::time::Duration;

use femtochess_platform::{Http, HttpRequest, HttpResponse, Method};

#[derive(Debug)]
pub(crate) struct UreqHttp {
    agent: ureq::Agent,
}

impl UreqHttp {
    pub(crate) fn new() -> UreqHttp {
        let config = ureq::Agent::config_builder()
            // Every status is an answer: the callers read Lichess's error bodies.
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(10)))
            .user_agent("FemtoChess")
            .build();
        UreqHttp {
            agent: config.into(),
        }
    }
}

impl Http for UreqHttp {
    fn send(&self, r: &HttpRequest<'_>) -> io::Result<HttpResponse> {
        let result = match r.method {
            Method::Get => {
                let mut b = self.agent.get(r.url);
                for &(k, v) in r.headers {
                    b = b.header(k, v);
                }
                b.call()
            }
            Method::Delete => {
                let mut b = self.agent.delete(r.url);
                for &(k, v) in r.headers {
                    b = b.header(k, v);
                }
                b.call()
            }
            Method::Post => {
                let mut b = self.agent.post(r.url);
                for &(k, v) in r.headers {
                    b = b.header(k, v);
                }
                b.send(r.body)
            }
        };
        let response = result.map_err(|e| io::Error::other(e.to_string()))?;
        Ok(HttpResponse {
            status: response.status().as_u16(),
            body: Box::new(response.into_body().into_reader()),
        })
    }
}
