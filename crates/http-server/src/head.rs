//! A request's head, as anyone on the network may write it.

use std::collections::HashMap;
use std::io;

/// The most bytes of a head: more is not one of a browser that shows our pages.
pub const LONGEST: usize = 4096;
const MOST_HEADERS: usize = 40;

/// Where the head in `read` ends, after its empty line. What precedes `from` was looked at in
/// earlier reads.
pub(crate) fn end(read: &[u8], from: usize) -> Option<usize> {
    // The empty line may straddle two reads.
    let from = from.saturating_sub(3);
    let at = read
        .get(from..)?
        .windows(4)
        .position(|w| w == b"\r\n\r\n")?;
    Some(from + at + 4)
}

/// A request's method, path and headers.
#[derive(Debug)]
pub struct Head<'a> {
    pub method: &'a str,
    pub path: &'a str,
    headers: Vec<httparse::Header<'a>>,
}

impl<'a> Head<'a> {
    /// Reads a whole head, its empty line included.
    pub fn parse(bytes: &'a [u8]) -> io::Result<Head<'a>> {
        let invalid = || io::Error::from(io::ErrorKind::InvalidData);
        if bytes.len() > LONGEST {
            return Err(invalid());
        }
        let mut headers = [httparse::EMPTY_HEADER; MOST_HEADERS];
        let mut request = httparse::Request::new(&mut headers);
        if request.parse(bytes).map_err(|_| invalid())?.is_partial() {
            return Err(invalid());
        }
        Ok(Head {
            method: request.method.ok_or_else(invalid)?,
            path: request.path.ok_or_else(invalid)?,
            headers: request.headers.to_vec(),
        })
    }

    fn all(&self, key: &str) -> impl Iterator<Item = &'a [u8]> {
        self.headers
            .iter()
            .filter(move |h| h.name.eq_ignore_ascii_case(key))
            .map(|h| h.value)
    }

    /// A header's first value; empty without one, or when it is not text.
    pub fn get(&self, key: &str) -> &'a str {
        self.all(key)
            .next()
            .and_then(|value| std::str::from_utf8(value).ok())
            .unwrap_or("")
    }

    /// The body's length: 0 when nothing says it. None when the head leaves it in doubt (said
    /// twice, not a number, or a transfer encoding), so that no body is taken for a request.
    pub fn body_length(&self) -> Option<usize> {
        if self.all("transfer-encoding").next().is_some() {
            return None;
        }
        let mut said = self.all("content-length");
        let (first, second) = (said.next(), said.next());
        match (first, second) {
            (None, _) => Some(0),
            (Some(value), None) if value.iter().all(u8::is_ascii_digit) => {
                std::str::from_utf8(value).ok()?.parse().ok()
            }
            _ => None,
        }
    }
}

/// The fields of an address (what follows its `?`) or of a form
/// (`application/x-www-form-urlencoded`), decoded.
pub fn fields(encoded: &[u8]) -> HashMap<String, String> {
    form_urlencoded::parse(encoded).into_owned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_decoded() {
        let form = b"ssid=Caf%C3%A9+%3CWi-Fi%3E&&other&password=p%40ss%2Bword&odd=100%&hex=%+4";
        let read = fields(form);
        let expected = [
            ("ssid", "Caf\u{e9} <Wi-Fi>"),
            ("other", ""),
            ("password", "p@ss+word"),
            ("odd", "100%"),
            ("hex", "% 4"),
        ];
        assert_eq!(read.len(), expected.len());
        for (name, value) in expected {
            assert_eq!(read[name], value, "{name}");
        }
    }

    fn length(headers: &str) -> Option<usize> {
        let text = format!("POST / HTTP/1.1\r\n{headers}\r\n");
        let head = Head::parse(text.as_bytes()).expect("a head");
        head.body_length()
    }

    #[test]
    fn a_length_said_once_in_digits() {
        assert_eq!(length(""), Some(0));
        assert_eq!(length("Content-Length: 12\r\n"), Some(12));
        for doubtful in [
            "Content-Length: +12\r\n",
            "Content-Length: twelve\r\n",
            "Content-Length:\r\n",
            "Content-Length: 99999999999999999999999\r\n",
            "Content-Length: 12\r\ncontent-length: 12\r\n",
            "Transfer-Encoding: chunked\r\n",
            "Transfer-Encoding:\r\n",
        ] {
            assert_eq!(length(doubtful), None, "{doubtful}");
        }
    }

    #[test]
    fn a_head_ends_at_its_empty_line_even_across_reads() {
        let text = b"GET / HTTP/1.1\r\nHost: a\r\n\r\nbody\r\n\r\n";
        let whole = text.len() - 8;
        for looked_at in 0..whole {
            assert_eq!(end(text, looked_at), Some(whole), "{looked_at}");
        }
        assert_eq!(end(&text[..whole - 1], 0), None);
        assert_eq!(end(text, usize::MAX), None);
    }

    #[test]
    fn what_is_not_a_whole_head_is_refused() {
        let many = format!(
            "GET / HTTP/1.1\r\n{}\r\n",
            "A: b\r\n".repeat(MOST_HEADERS + 1)
        );
        let long = format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(LONGEST));
        for head in ["", "GET / HTTP/1.1\r\nHost", "\0\r\n\r\n", &many, &long] {
            assert!(Head::parse(head.as_bytes()).is_err());
        }
    }
}
