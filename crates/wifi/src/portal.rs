//! The page a phone opens on the board's network: the networks the board sees, a field for the
//! password, and what came of it. A phone first checks for the Internet at an address of its
//! maker's; any request for another host is sent to the board's page, which makes the phone
//! show it as a sign-in page.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use femtochess_i18n::Language;
use femtochess_platform::{WifiFailure, WifiNetwork};

/// Where the board stands, for the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Progress {
    /// The player chooses a network: those the board sees, and the last one that failed.
    Choosing {
        networks: Vec<WifiNetwork>,
        failed: Option<(String, WifiFailure)>,
    },
    Joining {
        ssid: String,
    },
    Joined {
        ssid: String,
    },
}

/// What a phone did on the page.
#[derive(Clone, PartialEq, Eq)]
pub enum Visit {
    /// It shows the page.
    Seen,
    /// The player chose a network.
    Join { ssid: String, password: String },
}

impl std::fmt::Debug for Visit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Visit::Seen => write!(f, "Seen"),
            Visit::Join { ssid, .. } => f
                .debug_struct("Join")
                .field("ssid", ssid)
                .finish_non_exhaustive(),
        }
    }
}

/// The board's web server on its own network.
#[derive(Debug)]
pub struct Portal {
    listener: TcpListener,
    /// How the page's address names the board: `192.168.4.1`, or with a port.
    host: String,
    /// The page's language for a phone whose browser asks for none of the device's.
    language: Language,
}

impl Portal {
    /// Listens on `port` of every interface (80 on the board; 0: any free port); phones reach
    /// the board at `ip`, and read its page in their browser's language when the device has
    /// it, else in `language` (the device's).
    pub fn start(ip: IpAddr, port: u16, language: Language) -> io::Result<Portal> {
        let any = match ip {
            IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        };
        let listener = TcpListener::bind((any, port))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let name = match ip {
            IpAddr::V4(v4) => v4.to_string(),
            IpAddr::V6(v6) => format!("[{v6}]"),
        };
        let host = if port == 80 {
            name
        } else {
            format!("{name}:{port}")
        };
        Ok(Portal {
            listener,
            host,
            language,
        })
    }

    /// The page's address: `http://192.168.4.1/`.
    pub fn address(&self) -> String {
        format!("http://{}/", self.host)
    }

    /// Serves the phones that come within `wait`, and says what they did; returns at once when
    /// a network was chosen.
    pub fn serve(&mut self, progress: &Progress, wait: Duration) -> Vec<Visit> {
        let deadline = Instant::now() + wait;
        let mut visits = Vec::new();
        loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if let Some(visit) = self.answer(stream, progress) {
                        let chosen = matches!(visit, Visit::Join { .. });
                        visits.push(visit);
                        if chosen {
                            return visits;
                        }
                    }
                }
                Err(_) if Instant::now() >= deadline => return visits,
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }

    fn answer(&self, mut stream: TcpStream, progress: &Progress) -> Option<Visit> {
        let request = patient(&stream)
            .and_then(|()| Request::read(&stream))
            .ok()?;
        if request.host != self.host {
            // A phone checking for the Internet: show it the board's page.
            let _ = redirect(&mut stream, &self.address());
            return None;
        }
        // The phone's language, when the device has it; else the device's.
        let lang = request.language.unwrap_or(self.language);
        match (request.method.as_str(), request.path.as_str()) {
            ("GET", "/") => {
                let _ = respond(&mut stream, &page(lang, progress, None));
                Some(Visit::Seen)
            }
            ("POST", "/join") => {
                let form = request.form();
                let field = |name: &str| form.get(name).map_or("", |v| v.trim());
                let ssid = match field("other") {
                    "" => field("ssid"),
                    other => other,
                };
                if ssid.is_empty() {
                    let problem = lang.text("wifi-page-choose-one");
                    let _ = respond(&mut stream, &page(lang, progress, Some(&problem)));
                    return Some(Visit::Seen);
                }
                let joining = Progress::Joining {
                    ssid: ssid.to_string(),
                };
                let _ = respond(&mut stream, &page(lang, &joining, None));
                Some(Visit::Join {
                    ssid: ssid.to_string(),
                    // A password's spaces are its own: not trimmed.
                    password: form.get("password").cloned().unwrap_or_default(),
                })
            }
            _ => {
                let _ = redirect(&mut stream, &self.address());
                None
            }
        }
    }
}

/// A text of the page, its variables (names of networks…) and its words escaped for HTML.
fn text(lang: Language, id: &str, args: &[(&str, femtochess_i18n::Arg<'_>)]) -> String {
    escape(&lang.format(id, args))
}

/// Why a network could not be joined.
fn failed(lang: Language, ssid: &str, failure: &WifiFailure) -> String {
    let why = match failure {
        WifiFailure::WrongPassword => lang.text("wifi-page-wrong-password"),
        WifiFailure::NotFound => lang.text("wifi-page-not-found"),
        WifiFailure::NoAddress => lang.text("wifi-page-no-address"),
        WifiFailure::Other(why) => why.clone(),
    };
    text(
        lang,
        "wifi-page-failed",
        &[("ssid", ssid.into()), ("why", why.as_str().into())],
    )
}

/// A network's signal, as bars out of four.
fn bars(signal: u8) -> &'static str {
    match signal {
        75.. => "▂▄▆█",
        50..=74 => "▂▄▆",
        25..=49 => "▂▄",
        _ => "▂",
    }
}

/// The page for where the board stands, in `lang`; `problem`: what was wrong with the form.
pub fn page(lang: Language, progress: &Progress, problem: Option<&str>) -> String {
    let words = |id: &str| text(lang, id, &[]);
    let (refresh, body) = match progress {
        Progress::Choosing {
            networks,
            failed: last,
        } => {
            let mut body = String::new();
            let note = match (problem, last) {
                (Some(problem), _) => format!(r#"<p class="problem">{}</p>"#, escape(problem)),
                (None, Some((ssid, failure))) => {
                    format!(r#"<p class="problem">{}</p>"#, failed(lang, ssid, failure))
                }
                (None, None) => format!("<p>{}</p>", words("wifi-page-choose")),
            };
            body.push_str(&note);
            body.push_str(r#"<form method="post" action="/join">"#);
            if networks.is_empty() {
                let _ = write!(body, "<p>{}</p>", words("wifi-page-none-seen"));
            }
            let chosen = last.as_ref().map(|(ssid, _)| ssid.as_str());
            for (i, network) in networks.iter().enumerate() {
                let checked = chosen.map_or(i == 0, |c| c == network.ssid);
                let _ = write!(
                    body,
                    r#"<label class="network"><input type="radio" name="ssid" value="{name}"{checked}><span>{name}</span><span class="bars" aria-label="{signal}">{bars}</span></label>"#,
                    name = escape(&network.ssid),
                    checked = if checked { " checked" } else { "" },
                    signal = text(
                        lang,
                        "wifi-page-signal",
                        &[("percent", network.signal.into())]
                    ),
                    bars = bars(network.signal),
                );
            }
            let _ = write!(
                body,
                r#"<label>{other}<input name="other" autocapitalize="off" autocorrect="off" spellcheck="false"></label><label>{password}<input id="password" name="password" type="password" autocapitalize="off" autocorrect="off" spellcheck="false"></label><label class="show"><input type="checkbox" onclick="document.getElementById('password').type=this.checked?'text':'password'">{show}</label><button>{join}</button></form>"#,
                other = words("wifi-page-other"),
                password = words("wifi-page-password"),
                show = words("wifi-page-show"),
                join = words("wifi-page-join"),
            );
            (false, body)
        }
        Progress::Joining { ssid } => (
            true,
            format!(
                "<p class=\"big\">{}</p><p>{}</p>",
                text(lang, "wifi-page-joining", &[("ssid", ssid.into())]),
                words("wifi-page-keep-open")
            ),
        ),
        Progress::Joined { ssid } => (
            false,
            format!(
                "<p class=\"big\">{}</p><p>{}</p>",
                text(lang, "wifi-page-joined", &[("ssid", ssid.into())]),
                words("wifi-page-done")
            ),
        ),
    };
    let refresh = if refresh {
        r#"<meta http-equiv="refresh" content="2">"#
    } else {
        ""
    };
    format!(
        r#"<!doctype html><html lang="{code}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">{refresh}<title>{title}</title><style>{STYLE}</style></head><body><main><h1>{LOGO}FemtoChess</h1>{body}</main></body></html>"#,
        code = lang.code(),
        title = words("wifi-page-title"),
    )
}

const STYLE: &str = ":root{--ground:#f7f5f0;--surface:#fff;--line:#dedad2;--text:#1b1f22;--muted:#5a605a;--blue:#1f6fa8;--coral:#b4412c;color-scheme:light dark}@media (prefers-color-scheme:dark){:root{--ground:#0d1012;--surface:#1f252a;--line:#2c343a;--text:#eee9df;--muted:#a9aea6;--blue:#67b7ea;--coral:#ff8a75}}*{box-sizing:border-box}body{margin:0;background:var(--ground);color:var(--text);font:18px/1.45 system-ui,sans-serif}main{max-width:480px;margin:0 auto;padding:24px 16px}h1{display:flex;align-items:center;gap:12px;font-size:26px;margin:0 0 16px}h1 svg{width:36px;height:36px;fill:currentColor}p{margin:0 0 16px}.big{font-size:22px;font-weight:600}.problem{color:var(--coral);font-weight:600}form{display:flex;flex-direction:column;gap:12px}label{display:flex;flex-direction:column;gap:6px;color:var(--muted)}.network{flex-direction:row;align-items:center;gap:12px;padding:12px;border:1px solid var(--line);border-radius:10px;background:var(--surface);color:var(--text)}.network span:first-of-type{flex:1;overflow-wrap:anywhere}.bars{color:var(--muted);letter-spacing:-2px}.show{flex-direction:row;align-items:center;gap:8px}input[type=radio],input[type=checkbox]{width:22px;height:22px}input[name=other],input[name=password]{font:inherit;padding:12px;border:1px solid var(--line);border-radius:10px;background:var(--surface);color:var(--text)}button{font:inherit;font-weight:600;padding:14px;border:0;border-radius:10px;background:var(--blue);color:var(--ground)}";

/// The logo: a chessboard on a chip (docs/logo/).
const LOGO: &str = r#"<svg viewBox="0 0 100 100" aria-hidden="true"><path fill-rule="evenodd" d="M26 20H74A6 6 0 0 1 80 26V74A6 6 0 0 1 74 80H26A6 6 0 0 1 20 74V26A6 6 0 0 1 26 20Z M28 28H39V39H28Z M50 28H61V39H50Z M39 39H50V50H39Z M61 39H72V50H61Z M28 50H39V61H28Z M50 50H61V61H50Z M39 61H50V72H39Z M61 61H72V72H61Z"/><path d="M32 9h6v11h-6zM47 9h6v11h-6zM62 9h6v11h-6zM32 80h6v11h-6zM47 80h6v11h-6zM62 80h6v11h-6zM9 32h11v6H9zM9 47h11v6H9zM9 62h11v6H9zM80 32h11v6H80zM80 47h11v6H80zM80 62h11v6H80z"/></svg>"#;

/// What a phone's browser asks.
#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub host: String,
    /// The language its `Accept-Language` asks for, when the device has it.
    pub language: Option<Language>,
    pub body: Vec<u8>,
}

/// The body may hold a password: only its length is told.
impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Request")
            .field("method", &self.method)
            .field("path", &self.path)
            .field("host", &self.host)
            .field("body", &self.body.len())
            .finish_non_exhaustive()
    }
}

/// Bodies larger than this are not a network's name and password.
const MAX_BODY: usize = 4096;

/// Waits for the phone, but no more than two seconds at a time.
fn patient(stream: &TcpStream) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))
}

impl Request {
    /// Reads a request: no more than 16 KB, whatever length it claims.
    pub fn read(stream: impl Read) -> io::Result<Request> {
        let mut reader = BufReader::new(stream.take(16 * 1024));
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let mut parts = line.split_whitespace();
        let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "not an HTTP request",
            ));
        };
        let path = target.split('?').next().unwrap_or("/").to_string();
        let mut host = String::new();
        let mut language = None;
        let mut length = 0usize;
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
                break;
            }
            if let Some((name, value)) = header.split_once(':') {
                match name.trim().to_ascii_lowercase().as_str() {
                    "host" => host = value.trim().to_ascii_lowercase(),
                    "accept-language" => language = Language::from_accept_language(value),
                    "content-length" => length = value.trim().parse().unwrap_or(0),
                    _ => {}
                }
            }
        }
        let mut body = vec![0; length.min(MAX_BODY)];
        reader.read_exact(&mut body)?;
        Ok(Request {
            method: method.to_string(),
            path,
            host,
            language,
            body,
        })
    }

    /// The fields of a form, percent-decoded; those that are not UTF-8 are left out.
    pub fn form(&self) -> HashMap<String, String> {
        parse_form(&String::from_utf8_lossy(&self.body))
    }
}

fn respond(stream: &mut TcpStream, html: &str) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n{html}",
        html.len()
    )
}

fn redirect(stream: &mut TcpStream, location: &str) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n"
    )
}

/// An `application/x-www-form-urlencoded` body.
fn parse_form(body: &str) -> HashMap<String, String> {
    body.split('&')
        .filter(|pair| !pair.is_empty())
        .filter_map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            Some((decode(k)?, decode(v)?))
        })
        .collect()
}

/// Percent-decoding, `+` for a space; `None` for broken UTF-8 or escapes.
fn decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' => {
                let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 2;
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::Ipv4Addr;

    fn networks() -> Vec<WifiNetwork> {
        vec![
            WifiNetwork {
                ssid: "Home".into(),
                signal: 80,
                secure: true,
            },
            WifiNetwork {
                ssid: "Café <Wi-Fi>".into(),
                signal: 30,
                secure: false,
            },
        ]
    }

    /// Sends a raw request to the portal while it serves, and returns the response and what
    /// the portal saw.
    fn exchange(portal: &mut Portal, request: String) -> (String, Vec<Visit>) {
        let address = portal.listener.local_addr().expect("bound");
        let client = std::thread::spawn(move || {
            let mut stream = TcpStream::connect(("127.0.0.1", address.port())).expect("connect");
            stream.write_all(request.as_bytes()).expect("send");
            let mut response = String::new();
            stream.read_to_string(&mut response).expect("read");
            response
        });
        let progress = Progress::Choosing {
            networks: networks(),
            failed: None,
        };
        let mut visits = Vec::new();
        while !client.is_finished() {
            visits.extend(portal.serve(&progress, Duration::from_millis(50)));
        }
        visits.extend(portal.serve(&progress, Duration::from_millis(10)));
        (client.join().expect("client"), visits)
    }

    #[test]
    fn sends_other_hosts_to_the_page_and_takes_the_form() {
        let mut portal =
            Portal::start(IpAddr::V4(Ipv4Addr::LOCALHOST), 0, Language::En).expect("listening");
        let host = portal.host.clone();

        // Android checking for the Internet.
        let (response, visits) = exchange(
            &mut portal,
            "GET /generate_204 HTTP/1.1\r\nHost: connectivitycheck.gstatic.com\r\n\r\n".into(),
        );
        assert!(response.starts_with("HTTP/1.1 302"));
        assert!(response.contains(&format!("Location: http://{host}/")));
        assert!(visits.is_empty());

        let (response, visits) = exchange(
            &mut portal,
            format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n"),
        );
        assert!(response.contains("Café &lt;Wi-Fi&gt;"), "names escaped");
        assert!(response.contains(r#"value="Home" checked"#));
        assert_eq!(visits, [Visit::Seen]);

        let body = "ssid=Caf%C3%A9+%3CWi-Fi%3E&other=&password=p%40ss+word";
        let (response, visits) = exchange(
            &mut portal,
            format!(
                "POST /join HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        );
        assert!(response.contains("Joining “Café &lt;Wi-Fi&gt;”"));
        assert!(response.contains("http-equiv=\"refresh\""));
        assert_eq!(
            visits,
            [Visit::Join {
                ssid: "Café <Wi-Fi>".into(),
                password: "p@ss word".into()
            }]
        );
        assert!(
            !format!("{visits:?}").contains("p@ss"),
            "no password in logs"
        );

        // A typed name wins over the list; an empty choice asks again.
        let body = "ssid=Home&other=Hidden&password=x";
        let (_, visits) = exchange(
            &mut portal,
            format!(
                "POST /join HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        );
        assert!(matches!(&visits[..], [Visit::Join { ssid, .. }] if ssid == "Hidden"));
        let body = "other=+&password=";
        let (response, _) = exchange(
            &mut portal,
            format!(
                "POST /join HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        );
        assert!(response.contains("Choose a network, or type its name."));

        // The phone's language, when the device has it; else the device's.
        let (response, _) = exchange(
            &mut portal,
            format!("GET / HTTP/1.1\r\nHost: {host}\r\nAccept-Language: fr-FR,fr;q=0.9\r\n\r\n"),
        );
        assert!(response.contains("<html lang=\"fr\""), "{response}");
        let (response, _) = exchange(
            &mut portal,
            format!("GET / HTTP/1.1\r\nHost: {host}\r\nAccept-Language: pt-BR\r\n\r\n"),
        );
        assert!(response.contains("<html lang=\"en\""));
    }

    #[test]
    fn pages_say_what_happened() {
        let failed_page = page(
            Language::En,
            &Progress::Choosing {
                networks: networks(),
                failed: Some(("Home".into(), WifiFailure::WrongPassword)),
            },
            None,
        );
        assert!(failed_page.contains("Could not join “Home”: wrong password."));
        let joined_page = page(
            Language::En,
            &Progress::Joined {
                ssid: "Home".into(),
            },
            None,
        );
        assert!(joined_page.contains("Your board is on “Home”."));
        assert!(!joined_page.contains("refresh"));
    }
}
