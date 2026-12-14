//! An engine on a computer of the local network, for deep analysis and a stronger opponent:
//! the computer runs `femtochess-bridge`, a light program that serves a UCI engine installed
//! there (Gaia, Stockfish…) and announces itself over mDNS ([`SERVICE`]); the board finds it,
//! pairs with it once, and then speaks UCI to it (`client::RemoteEngine`, feature `board`).
//! When the computer cannot be reached, the board's own engine plays
//! (`client::RemoteOrLocal`). Never in an online game: the session asks no engine there.
//!
//! The conversation, in lines of text over TCP:
//!
//! 1. the bridge greets: `femtochess-bridge 1 <bridge id> <nonce>`;
//! 2. a paired board proves it holds its token, `auth <board id> <proof>`, where the proof is
//!    HMAC-SHA256(token, `femtochess <nonce> <board id>`) in hex, so that the token never goes
//!    over the network again; the bridge answers `ok <its name>` or `refused <why>`;
//! 3. a board not paired yet asks `pair <board id> <code> <board name>`: the board shows the
//!    six-digit code, the bridge's owner checks it is the same on the computer and accepts; the
//!    bridge answers `paired <token>` (and closes), or `refused <why>`;
//! 4. after `ok`, UCI: the board is the GUI. The bridge passes on only the options a board may
//!    set (never a file's path); the computer's owner sets the rest.

#[cfg(feature = "board")]
pub mod client;
pub mod server;
#[cfg(feature = "board")]
pub mod service;

use std::io::{self, Read};
use std::time::Duration;

use sha2::{Digest, Sha256};

/// The service the bridges announce over mDNS.
pub const SERVICE: &str = "_femtochess-uci._tcp";

/// The bridge's port, unless its owner chose another.
pub const PORT: u16 = 8648;

/// The protocol's version.
pub const VERSION: u32 = 1;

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

/// HMAC-SHA256 (RFC 2104).
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let pad = |byte: u8| block.map(|b| b ^ byte);
    let mut inner = Sha256::new();
    inner.update(pad(0x36));
    inner.update(message);
    let mut outer = Sha256::new();
    outer.update(pad(0x5c));
    outer.update(inner.finalize());
    outer.finalize().into()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `bytes` random bytes, in hex.
pub fn random_hex(bytes: usize) -> io::Result<String> {
    let mut buf = vec![0; bytes];
    getrandom::fill(&mut buf).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(hex(&buf))
}

/// A pairing code: six digits.
pub fn pairing_code() -> io::Result<String> {
    let mut buf = [0; 4];
    getrandom::fill(&mut buf).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(format!("{:06}", u32::from_le_bytes(buf) % 1_000_000))
}

/// "123 456", to be read aloud or compared.
pub fn spaced(code: &str) -> String {
    match code.len() {
        6 => format!("{} {}", &code[..3], &code[3..]),
        _ => code.to_string(),
    }
}

/// The proof that a board holds `token`, for the greeting's `nonce`.
pub fn proof(token: &str, nonce: &str, board: &str) -> String {
    hex(&hmac_sha256(
        token.as_bytes(),
        format!("femtochess {nonce} {board}").as_bytes(),
    ))
}

/// Compares two proofs in a time that does not depend on where they differ.
pub fn same_proof(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0, |acc, (x, y)| acc | (x ^ y))
            == 0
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

    /// RFC 4231, test cases 2 and 6 (a key longer than a block).
    #[test]
    fn hmac_as_the_rfc() {
        assert_eq!(
            hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        assert_eq!(
            hex(&hmac_sha256(
                &[0xaa; 131],
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            )),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn proofs_and_codes() {
        let proof = proof("token", "nonce", "board");
        assert_eq!(proof.len(), 64);
        assert!(same_proof(&proof, &proof.clone()));
        assert!(!same_proof(&proof, &proof.replace('a', "b")) || !proof.contains('a'));
        assert!(!same_proof(&proof, "short"));
        let code = pairing_code().expect("random");
        assert_eq!(code.len(), 6);
        assert_eq!(spaced("123456"), "123 456");
        assert!(is_word("a1b2-c3") && !is_word("two words") && !is_word(""));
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
