//! ESP-IDF's HTTP client, below what `esp-idf-svc` gives: a response's body read with a wait of
//! its own.

use std::io;

use esp_idf_svc::handle::RawHandle;
use esp_idf_svc::http::client::EspHttpConnection;
use esp_idf_svc::sys::{self, EspError};

/// A connection whose request is sent and whose response's headers are fetched: its body is left
/// to read.
pub(crate) struct Response(EspHttpConnection);

// SAFETY: ESP-IDF's HTTP client has no thread affinity, and the connection's body is read by one
// thread at a time (`&mut self`). The connection's event handler, which holds a pointer into it, is
// set only while its headers are fetched (`initiate_response`, before the `Response` exists) and
// removed after.
unsafe impl Send for Response {}

impl Response {
    /// Fetches the headers of the response to `connection`'s request.
    pub(crate) fn fetch(mut connection: EspHttpConnection) -> Result<Response, EspError> {
        connection.initiate_response()?;
        Ok(Response(connection))
    }

    pub(crate) fn status(&self) -> u16 {
        self.0.status()
    }

    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.0.header(name)
    }

    /// One `esp_http_client_read` into `buf`, with the client's timeout set to `timeout_ms`:
    /// the bytes read, 0 at the body's end, `None` when nothing came in time.
    pub(crate) fn read_within(
        &mut self,
        buf: &mut [u8],
        timeout_ms: i32,
    ) -> io::Result<Option<usize>> {
        let client = self.0.handle();
        // SAFETY: the client is alive as long as the connection; setting its timeout only
        // writes a field of it.
        EspError::convert(unsafe { sys::esp_http_client_set_timeout_ms(client, timeout_ms) })
            .map_err(io::Error::other)?;
        let len = i32::try_from(buf.len()).unwrap_or(i32::MAX);
        // SAFETY: `buf` is valid for `len` bytes, which the client writes at most; the response's
        // headers are fetched (`fetch`).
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
