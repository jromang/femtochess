//! What goes out.

use std::fmt::Write as _;
use std::io::{self, Write};

/// How a request went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    /// Elsewhere, for this time.
    Found,
    BadRequest,
    NotFound,
    BadGateway,
}

impl Status {
    /// Its code and what the code means, as an answer's first line has them.
    pub const fn as_str(self) -> &'static str {
        match self {
            Status::Ok => "200 OK",
            Status::Found => "302 Found",
            Status::BadRequest => "400 Bad Request",
            Status::NotFound => "404 Not Found",
            Status::BadGateway => "502 Bad Gateway",
        }
    }
}

/// An answer's head, its empty line included: `headers`, then the length of the body, after which
/// the connection closes.
pub fn head(status: &str, headers: &[(&str, &str)], length: u64) -> String {
    let mut head = format!("HTTP/1.1 {status}\r\n");
    for (name, value) in headers {
        // Writing to a string cannot fail.
        let _ = write!(head, "{name}: {value}\r\n");
    }
    let _ = write!(
        head,
        "Content-Length: {length}\r\nConnection: close\r\n\r\n"
    );
    head
}

/// No browser keeps the answer.
const PRIVATE: (&str, &str) = ("Cache-Control", "no-store");

/// Answers with a page of HTML.
pub fn page(stream: &mut impl Write, status: Status, html: &str) -> io::Result<()> {
    let kind = ("Content-Type", "text/html; charset=utf-8");
    let answer = head(status.as_str(), &[kind, PRIVATE], html.len() as u64) + html;
    stream.write_all(answer.as_bytes())
}

/// Sends the browser on to `location`, a URL that holds no line's end.
pub fn redirect(stream: &mut impl Write, location: &str) -> io::Result<()> {
    let headers = [("Location", location), PRIVATE];
    let answer = head(Status::Found.as_str(), &headers, 0);
    stream.write_all(answer.as_bytes())
}

/// `text` as HTML shows it, between tags or in an attribute's double quotes.
pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_says_its_length_in_bytes_and_that_nobody_keeps_it() {
        let mut sent = Vec::new();
        page(&mut sent, Status::NotFound, "<p>été</p>").expect("sent");
        assert_eq!(
            String::from_utf8(sent).expect("text"),
            "HTTP/1.1 404 Not Found\r\nContent-Type: text/html; charset=utf-8\r\n\
             Cache-Control: no-store\r\nContent-Length: 12\r\nConnection: close\r\n\r\n<p>été</p>"
        );
    }

    #[test]
    fn a_redirect_has_no_body() {
        let mut sent = Vec::new();
        redirect(&mut sent, "http://192.168.4.1/").expect("sent");
        assert_eq!(
            String::from_utf8(sent).expect("text"),
            "HTTP/1.1 302 Found\r\nLocation: http://192.168.4.1/\r\nCache-Control: no-store\r\n\
             Content-Length: 0\r\nConnection: close\r\n\r\n"
        );
    }

    #[test]
    fn text_is_no_tag_and_closes_no_attribute() {
        assert_eq!(
            escape(r#"<a href="x">R&D&lt;"#),
            "&lt;a href=&quot;x&quot;&gt;R&amp;D&amp;lt;"
        );
    }
}
