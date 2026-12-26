//! An engine on a computer of the local network, for deep analysis and a stronger opponent:
//! the computer runs `femtochess-bridge`, a light program that serves a UCI engine installed
//! there (Gaia, Stockfish…) and announces itself over mDNS ([`SERVICE`]); the board finds it,
//! pairs with it once, and then speaks UCI to it (`client::RemoteEngine`, feature `board`).
//! When the computer cannot be reached, the board's own engine plays
//! (`client::RemoteOrLocal`). Never in an online game: the session asks no engine there.
//!
//! The conversation, in lines of text over TCP:
//!
//! 1. the bridge greets: `femtochess-bridge 2 <bridge id> <nonce>` (or `refused busy`);
//! 2. a paired board proves that it holds the token of their pairing, `auth <board id> <nonce>
//!    <proof>`, and the bridge proves it in turn, `ok <proof> <its name>`, or answers `refused
//!    <why>` ([`secret::Visit`]);
//! 3. a board not paired yet asks `pair <board id> <board name>`. The bridge answers `commit
//!    <commitment>`, the board `key <key>`, the bridge `open <key> <salt>`: both then show the same
//!    six-digit code. The bridge's owner checks that it is the same and accepts; the bridge answers
//!    `paired <receipt>` (and closes), or `refused <why>` ([`secret::BridgeOffer`]);
//! 4. after `ok`, UCI: the board is the GUI. The bridge passes on only the options a board may
//!    set (never a file's path); the computer's owner sets the rest.
//!
//! The moves and the analysis themselves go in clear (`docs/adr/0003-local-network-in-clear.md`).
//! In the protocol's first version the bridge sent the token in clear and proved nothing: what was
//! paired with it pairs again.

#[cfg(feature = "board")]
pub mod client;
pub mod secret;
pub mod server;
#[cfg(feature = "board")]
pub mod service;

use std::io::{self, Read};
use std::time::Duration;

/// The service the bridges announce over mDNS.
pub const SERVICE: &str = "_femtochess-uci._tcp";

/// The bridge's port, unless its owner chose another.
pub const PORT: u16 = 8648;

/// The protocol's version.
pub const VERSION: u32 = 2;

/// The first word of the bridge's greeting.
pub const GREETING: &str = "femtochess-bridge";

/// The options a board may set on the computer's engine; the owner sets the others.
pub const BOARD_OPTIONS: [&str; 7] = [
    "MultiPV",
    "UCI_AnalyseMode",
    "UCI_Chess960",
    "UCI_LimitStrength",
    "UCI_Elo",
    "UCI_ShowWDL",
    "Ponder",
];

/// Why a bridge refuses a board: what follows `refused` in the protocol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The computer's owner did not accept the pairing.
    NotAccepted,
    /// The owner did not answer in time.
    NotInTime,
    /// The board is not paired, or no longer.
    NotPaired,
    /// Too many boards are connected, or ask to pair.
    Busy,
    /// The bridge does not understand the board.
    NotUnderstood,
    /// In the words of another bridge.
    Other(String),
}

impl Refusal {
    /// As the bridge says it.
    pub fn words(&self) -> &str {
        match self {
            Refusal::NotAccepted => "not accepted",
            Refusal::NotInTime => "not accepted in time",
            Refusal::NotPaired => "not paired",
            Refusal::Busy => "busy",
            Refusal::NotUnderstood => "not understood",
            Refusal::Other(words) => words,
        }
    }

    /// What [`Refusal::words`] says.
    pub fn read(words: &str) -> Refusal {
        [
            Refusal::NotAccepted,
            Refusal::NotInTime,
            Refusal::NotPaired,
            Refusal::Busy,
            Refusal::NotUnderstood,
        ]
        .into_iter()
        .find(|refusal| refusal.words() == words)
        .unwrap_or_else(|| Refusal::Other(words.to_string()))
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.words())
    }
}

impl std::error::Error for Refusal {}

/// "123 456", to be read aloud or compared.
pub fn spaced(code: &str) -> String {
    match code.len() {
        6 => format!("{} {}", &code[..3], &code[3..]),
        _ => code.to_string(),
    }
}

/// Whether `word` can stand in the protocol's lines: an id, a code, a token.
pub fn is_word(word: &str) -> bool {
    !word.is_empty()
        && word.len() <= 64
        && word.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Reads lines from a stream whose reads give up after a while: what was read before a
/// timeout is kept for the next call.
#[derive(Debug, Default)]
pub struct LineReader {
    buf: Vec<u8>,
}

/// The longest line read: a UCI `info` line with a long principal variation fits easily.
const LONGEST: usize = 64 * 1024;

impl LineReader {
    /// The next line, without its end; `None` if the read timed out before a whole line came.
    /// An error when the stream ends.
    pub fn read_line(&mut self, source: &mut dyn Read) -> io::Result<Option<String>> {
        loop {
            if let Some(end) = self.buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.buf.drain(..=end).collect();
                let text = String::from_utf8_lossy(&line);
                return Ok(Some(text.trim_end_matches(['\r', '\n']).to_string()));
            }
            if self.buf.len() > LONGEST {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "a line too long",
                ));
            }
            let mut chunk = [0; 4096];
            match source.read(&mut chunk) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => self.buf.extend_from_slice(&chunk[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    return Ok(None);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }

    /// The next line within about `timeout`: the stream's reads must give up sooner.
    pub fn wait_line(&mut self, source: &mut dyn Read, timeout: Duration) -> io::Result<String> {
        let started = std::time::Instant::now();
        loop {
            if let Some(line) = self.read_line(source)? {
                return Ok(line);
            }
            if started.elapsed() >= timeout {
                return Err(io::ErrorKind::TimedOut.into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_and_codes() {
        assert_eq!(spaced("123456"), "123 456");
        assert!(is_word("a1b2-c3") && !is_word("two words") && !is_word(""));
        assert!(is_word(&"f".repeat(64)) && !is_word(&"f".repeat(65)));
    }

    /// The words of the bridges in use.
    #[test]
    fn a_refusal_is_read_as_it_is_said() {
        for (words, refusal) in [
            ("not accepted", Refusal::NotAccepted),
            ("not accepted in time", Refusal::NotInTime),
            ("not paired", Refusal::NotPaired),
            ("busy", Refusal::Busy),
            ("not understood", Refusal::NotUnderstood),
            ("asleep", Refusal::Other("asleep".into())),
        ] {
            assert_eq!(Refusal::read(words), refusal);
            assert_eq!(refusal.words(), words);
        }
    }

    #[test]
    fn lines_across_reads() {
        let mut reader = LineReader::default();
        let mut source: &[u8] = b"uciok\r\nreadyok\npartial";
        assert_eq!(
            reader.read_line(&mut source).expect("read"),
            Some("uciok".into())
        );
        assert_eq!(
            reader.read_line(&mut source).expect("read"),
            Some("readyok".into())
        );
        assert!(
            reader.read_line(&mut source).is_err(),
            "the stream ended mid-line"
        );
    }
}
