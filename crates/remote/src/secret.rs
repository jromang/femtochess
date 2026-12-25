//! What a board and a bridge know of each other, and how each proves it. No I/O: the lines
//! that carry this are in [`crate::client`] and [`crate::server`].
//!
//! **Pairing.** Both sides make a key for this occasion (X25519). The bridge first sends a
//! commitment to its key, the board sends its own, then the bridge opens its commitment. Both
//! derive from the exchange a six-digit code, to be compared by the owner, and the [`Token`],
//! which never goes over the network. Someone who stands between the two holds a different
//! exchange with each, whose codes agree once in a million; and as the bridge opens last, just as
//! it shows the code, nobody can look for a good one in silence: each try is a question on the
//! owner's screen.
//!
//! **Coming back.** Each side proves that it holds the token over a number the other has just
//! drawn, so that a proof heard on the network is worth nothing later.

use std::io;

use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use x25519_dalek::{PublicKey, StaticSecret};

/// `N` random bytes.
fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes)
}

/// `N` bytes written in hexadecimal; `None` for anything else.
fn read<const N: usize>(text: &str) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    hex::decode_to_slice(text, &mut bytes)
        .is_ok()
        .then_some(bytes)
}

/// What a board and a bridge share once paired.
#[derive(Clone, PartialEq, Eq)]
pub struct Token([u8; 32]);

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token(…)")
    }
}

impl Token {
    /// As [`Token::to_text`] wrote it.
    pub fn from_text(text: &str) -> Option<Token> {
        read(text).map(Token)
    }

    /// To be kept: whoever reads it can pass for the board.
    pub fn to_text(&self) -> String {
        hex::encode(self.0)
    }

    fn mac(&self, message: &str) -> Hmac<Sha256> {
        // HMAC completes a short key with zeros up to the hash's block.
        let mut key = [0; 64];
        key[..32].copy_from_slice(&self.0);
        let mut mac = Hmac::<Sha256>::new(&key.into());
        mac.update(message.as_bytes());
        mac
    }
}

/// One visit of a board to a bridge: who they are, and the number each drew for it.
#[derive(Clone, Copy, Debug)]
pub struct Visit<'a> {
    pub bridge: &'a str,
    pub bridge_nonce: &'a str,
    pub board: &'a str,
    pub board_nonce: &'a str,
}

/// Who proves that it holds the token: a proof of one side is not one of the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Board,
    Bridge,
}

impl Visit<'_> {
    /// The names are words ([`crate::is_word`]), so the line reads in one way only.
    fn message(&self, side: Side) -> String {
        let side = match side {
            Side::Board => "board",
            Side::Bridge => "bridge",
        };
        format!(
            "femtochess 2 {side} {} {} {} {}",
            self.bridge, self.bridge_nonce, self.board, self.board_nonce
        )
    }

    /// The proof that `side` holds `token`.
    pub fn proof(&self, side: Side, token: &Token) -> String {
        hex::encode(token.mac(&self.message(side)).finalize().into_bytes())
    }

    /// Whether `given` proves that `side` holds `token`, in a time that says nothing of the
    /// right answer.
    pub fn proves(&self, side: Side, token: &Token, given: &str) -> bool {
        read::<32>(given)
            .is_some_and(|given| token.mac(&self.message(side)).verify_slice(&given).is_ok())
    }
}

/// What both sides derive from a pairing's exchange.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agreement {
    /// Six digits, the same on both screens.
    pub code: String,
    pub token: Token,
    /// The bridge's last word once its owner has accepted: only who made the exchange has it.
    pub receipt: String,
}

/// The names of a pairing's two sides, and the bridge's number for the visit.
#[derive(Clone, Copy, Debug)]
pub struct Meeting<'a> {
    pub bridge: &'a str,
    pub bridge_nonce: &'a str,
    pub board: &'a str,
}

fn digest(domain: &str, fields: &[&[u8]]) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(domain.as_bytes());
    for field in fields {
        // Each field with its length: two lists of fields never read as the same bytes.
        hash.update((field.len() as u64).to_be_bytes());
        hash.update(field);
    }
    hash.finalize().into()
}

fn agree(
    meeting: Meeting<'_>,
    secret: &StaticSecret,
    their: &PublicKey,
    bridge_key: &PublicKey,
    salt: &[u8; 16],
    board_key: &PublicKey,
) -> Option<Agreement> {
    let shared = secret.diffie_hellman(their);
    // A key made so that the secret is known in advance.
    if !shared.was_contributory() {
        return None;
    }
    let transcript = digest(
        "femtochess pairing 2",
        &[
            meeting.bridge.as_bytes(),
            meeting.bridge_nonce.as_bytes(),
            meeting.board.as_bytes(),
            bridge_key.as_bytes(),
            salt,
            board_key.as_bytes(),
        ],
    );
    let keys = Hkdf::<Sha256>::new(Some(&transcript), shared.as_bytes());
    let (mut code, mut token, mut receipt) = ([0; 8], [0; 32], [0; 32]);
    let derived = keys
        .expand(b"code", &mut code)
        .and_then(|()| keys.expand(b"token", &mut token))
        .and_then(|()| keys.expand(b"receipt", &mut receipt));
    if derived.is_err() {
        return None;
    }
    Some(Agreement {
        code: format!("{:06}", u64::from_be_bytes(code) % 1_000_000),
        token: Token(token),
        receipt: hex::encode(receipt),
    })
}

fn commitment(key: &PublicKey, salt: &[u8; 16]) -> [u8; 32] {
    digest("femtochess commitment 2", &[key.as_bytes(), salt])
}

/// The bridge's half of a pairing.
pub struct BridgeOffer {
    secret: StaticSecret,
    key: PublicKey,
    salt: [u8; 16],
}

impl std::fmt::Debug for BridgeOffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BridgeOffer").finish_non_exhaustive()
    }
}

impl BridgeOffer {
    pub fn new() -> io::Result<BridgeOffer> {
        let secret = StaticSecret::from(random::<32>()?);
        Ok(BridgeOffer {
            key: PublicKey::from(&secret),
            secret,
            salt: random()?,
        })
    }

    /// Sent first: the board's key comes only after it.
    pub fn commitment(&self) -> String {
        hex::encode(commitment(&self.key, &self.salt))
    }

    /// The key and the salt committed to, sent once the board's key is known.
    pub fn opening(&self) -> (String, String) {
        (hex::encode(self.key.as_bytes()), hex::encode(self.salt))
    }

    /// With the board's key; `None` if it is not one.
    pub fn agree(&self, meeting: Meeting<'_>, board_key: &str) -> Option<Agreement> {
        let their = PublicKey::from(read::<32>(board_key)?);
        agree(meeting, &self.secret, &their, &self.key, &self.salt, &their)
    }
}

/// The board's half of a pairing.
pub struct BoardOffer {
    secret: StaticSecret,
    key: PublicKey,
}

impl std::fmt::Debug for BoardOffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BoardOffer").finish_non_exhaustive()
    }
}

impl BoardOffer {
    pub fn new() -> io::Result<BoardOffer> {
        let secret = StaticSecret::from(random::<32>()?);
        Ok(BoardOffer {
            key: PublicKey::from(&secret),
            secret,
        })
    }

    pub fn key(&self) -> String {
        hex::encode(self.key.as_bytes())
    }

    /// With what the bridge committed to and then opened; `None` if the two differ.
    pub fn agree(
        &self,
        meeting: Meeting<'_>,
        committed: &str,
        bridge_key: &str,
        salt: &str,
    ) -> Option<Agreement> {
        let committed = read::<32>(committed)?;
        let their = PublicKey::from(read::<32>(bridge_key)?);
        let salt = read::<16>(salt)?;
        if !bool::from(committed.ct_eq(&commitment(&their, &salt))) {
            return None;
        }
        agree(meeting, &self.secret, &their, &their, &salt, &self.key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEETING: Meeting<'_> = Meeting {
        bridge: "b1d9e",
        bridge_nonce: "0123",
        board: "a1b2c3",
    };

    fn exchange(
        bridge: &BridgeOffer,
        board: &BoardOffer,
    ) -> (Option<Agreement>, Option<Agreement>) {
        let (key, salt) = bridge.opening();
        (
            bridge.agree(MEETING, &board.key()),
            board.agree(MEETING, &bridge.commitment(), &key, &salt),
        )
    }

    #[test]
    fn both_sides_agree() {
        let (bridge, board) = (
            BridgeOffer::new().expect("random"),
            BoardOffer::new().expect("random"),
        );
        let (one, other) = exchange(&bridge, &board);
        let one = one.expect("an agreement");
        assert_eq!(Some(&one), other.as_ref());
        assert_eq!(one.code.len(), 6);
        assert_eq!(Token::from_text(&one.token.to_text()), Some(one.token));
        // Another meeting of the same keys is another agreement.
        let elsewhere = Meeting {
            bridge_nonce: "0124",
            ..MEETING
        };
        assert_ne!(bridge.agree(elsewhere, &board.key()), other);
    }

    /// Someone in the middle has one exchange with each: two tokens, two codes.
    #[test]
    fn a_man_in_the_middle_shows_other_codes() {
        let new = || (BridgeOffer::new().unwrap(), BoardOffer::new().unwrap());
        let ((bridge, board), (false_bridge, false_board)) = (new(), new());
        let (shown_there, _) = exchange(&bridge, &false_board);
        let (_, shown_here) = exchange(&false_bridge, &board);
        let (there, here) = (shown_there.unwrap(), shown_here.unwrap());
        assert_ne!(there.token, here.token);
        assert_ne!((there.code, there.receipt), (here.code, here.receipt));
    }

    /// The bridge cannot choose its key after it has seen the board's.
    #[test]
    fn a_bridge_keeps_to_its_commitment() {
        let (first, second) = (BridgeOffer::new().unwrap(), BridgeOffer::new().unwrap());
        let board = BoardOffer::new().unwrap();
        let (key, salt) = second.opening();
        assert_eq!(board.agree(MEETING, &first.commitment(), &key, &salt), None);
    }

    /// The keys of small order, whose secret everyone knows, and what is no key at all.
    #[test]
    fn a_key_that_gives_the_secret_away_is_refused() {
        let bridge = BridgeOffer::new().unwrap();
        let mut one = "00".repeat(32);
        assert_eq!(bridge.agree(MEETING, &one), None);
        one.replace_range(..2, "01");
        assert_eq!(bridge.agree(MEETING, &one), None);
        assert_eq!(bridge.agree(MEETING, "not a key"), None);
    }

    #[test]
    fn a_proof_is_of_one_side_and_one_visit() {
        let (token, other) = (Token([7; 32]), Token([8; 32]));
        let visit = Visit {
            bridge: "b1d9e",
            bridge_nonce: "11",
            board: "a1b2c3",
            board_nonce: "22",
        };
        let proof = visit.proof(Side::Board, &token);
        assert!(visit.proves(Side::Board, &token, &proof));
        assert!(!visit.proves(Side::Bridge, &token, &proof));
        assert!(!visit.proves(Side::Board, &other, &proof));
        assert!(!visit.proves(Side::Board, &token, "short"));
        let later = Visit {
            bridge_nonce: "12",
            ..visit
        };
        assert!(!later.proves(Side::Board, &token, &proof));
    }

    #[test]
    fn a_token_is_not_logged() {
        assert_eq!(format!("{:?}", Token([1; 32])), "Token(…)");
        assert_eq!(Token::from_text("abc"), None);
    }
}
