//! The keys a build trusts, and the check of a detached signature.
//!
//! A key file is text: comment lines starting with `#`, then the key on a line of its own, as 64
//! hexadecimal digits (an Ed25519 public key, or a private key's 32-byte seed). A signature
//! (`latest.json.sig`) is the 64 raw bytes of the Ed25519 signature of the signed file's exact
//! bytes.

use ed25519_dalek::{Signature, VerifyingKey};

use crate::Error;

/// The release key, which signs what FemtoChess publishes: every build trusts it. Its private
/// half never enters the repository.
pub const RELEASE_KEY: [u8; 32] = match parse_key(include_bytes!("../keys/release.pub")) {
    Some(key) => key,
    None => panic!("keys/release.pub is not a key file"),
};

/// The test key, committed with its private half (`keys/test.key`): for the tests, the
/// simulator's end-to-end runs and the firmware's emulator builds, and only when they ask for it
/// ([`Trusted::ReleaseAndTest`]). Nothing published is ever signed with it.
pub const TEST_KEY: [u8; 32] = match parse_key(include_bytes!("../keys/test.pub")) {
    Some(key) => key,
    None => panic!("keys/test.pub is not a key file"),
};

/// The keys whose signatures a build accepts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Trusted {
    /// The release key alone: what every build trusts.
    #[default]
    Release,
    /// The release key and the test key: only for a caller that asks for it explicitly (the
    /// tests, the simulator with its option, the firmware's emulator builds).
    ReleaseAndTest,
}

impl Trusted {
    /// The public keys, each with whose it is.
    pub fn keys(self) -> &'static [([u8; 32], Signer)] {
        match self {
            Trusted::Release => &[(RELEASE_KEY, Signer::Release)],
            Trusted::ReleaseAndTest => &[(RELEASE_KEY, Signer::Release), (TEST_KEY, Signer::Test)],
        }
    }
}

/// Which trusted key made a good signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signer {
    Release,
    Test,
}

/// Checks that `signature` (64 raw bytes) is a trusted key's over exactly `data`: whose it is.
/// Strict Ed25519: no weak key, no malleable signature.
pub fn verify(data: &[u8], signature: &[u8], trusted: Trusted) -> Result<Signer, Error> {
    let signature = Signature::from_slice(signature).map_err(|_| Error::Signature)?;
    trusted
        .keys()
        .iter()
        .find(|(key, _)| {
            VerifyingKey::from_bytes(key)
                .is_ok_and(|key| key.verify_strict(data, &signature).is_ok())
        })
        .map(|(_, signer)| *signer)
        .ok_or(Error::Signature)
}

/// A key file's key (see the module): the line of 64 hexadecimal digits after the comments; none
/// if the file is not that. A `const fn`, so that a build with a bad key file fails.
pub const fn parse_key(text: &[u8]) -> Option<[u8; 32]> {
    let mut key = [0u8; 32];
    let mut found = false;
    let mut at = 0;
    while at < text.len() {
        // A line: from `at` to its end.
        let mut end = at;
        while end < text.len() && text[end] != b'\n' {
            end += 1;
        }
        let mut last = end;
        while last > at && (text[last - 1] == b'\r' || text[last - 1] == b' ') {
            last -= 1;
        }
        if last > at && text[at] != b'#' {
            if found || last - at != 64 {
                return None;
            }
            let mut i = 0;
            while i < 32 {
                match (digit(text[at + 2 * i]), digit(text[at + 2 * i + 1])) {
                    (Some(high), Some(low)) => key[i] = high << 4 | low,
                    _ => return None,
                }
                i += 1;
            }
            found = true;
        }
        at = end + 1;
    }
    if found { Some(key) } else { None }
}

const fn digit(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// Bytes in lowercase hexadecimal (a SHA-256 as the manifest writes it, a key).
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(2 * bytes.len());
    for &b in bytes {
        out.push(DIGITS[usize::from(b >> 4)] as char);
        out.push(DIGITS[usize::from(b & 15)] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer as _, SigningKey};

    /// The committed test key's private half.
    fn test_signing_key() -> SigningKey {
        let seed = parse_key(include_bytes!("../keys/test.key")).expect("keys/test.key");
        SigningKey::from_bytes(&seed)
    }

    const DATA: &[u8] = b"{\"schema\": 2, \"release\": \"0.2.0\", \"items\": []}\n";

    #[test]
    fn the_test_key_files_are_a_pair() {
        assert_eq!(test_signing_key().verifying_key().to_bytes(), TEST_KEY);
        assert_ne!(RELEASE_KEY, TEST_KEY);
        assert!(VerifyingKey::from_bytes(&RELEASE_KEY).is_ok_and(|k| !k.is_weak()));
    }

    #[test]
    fn a_good_signature_is_accepted_and_says_whose_it_is() {
        let signature = test_signing_key().sign(DATA).to_bytes();
        assert_eq!(
            verify(DATA, &signature, Trusted::ReleaseAndTest),
            Ok(Signer::Test)
        );
    }

    #[test]
    fn the_test_key_is_refused_unless_asked_for() {
        let signature = test_signing_key().sign(DATA).to_bytes();
        assert_eq!(
            verify(DATA, &signature, Trusted::Release),
            Err(Error::Signature)
        );
        assert_eq!(
            verify(DATA, &signature, Trusted::default()),
            Err(Error::Signature)
        );
    }

    #[test]
    fn another_keys_signature_is_refused() {
        let other = SigningKey::from_bytes(&[7; 32]);
        let signature = other.sign(DATA).to_bytes();
        assert_eq!(
            verify(DATA, &signature, Trusted::ReleaseAndTest),
            Err(Error::Signature)
        );
    }

    #[test]
    fn a_modified_byte_is_refused() {
        let signature = test_signing_key().sign(DATA).to_bytes();
        for at in [0, DATA.len() / 2, DATA.len() - 1] {
            let mut data = DATA.to_vec();
            data[at] ^= 1;
            assert_eq!(
                verify(&data, &signature, Trusted::ReleaseAndTest),
                Err(Error::Signature)
            );
        }
        let mut longer = DATA.to_vec();
        longer.push(b'\n');
        assert_eq!(
            verify(&longer, &signature, Trusted::ReleaseAndTest),
            Err(Error::Signature)
        );
        for at in [0, 31, 32, 63] {
            let mut bad = signature;
            bad[at] ^= 0x40;
            assert_eq!(
                verify(DATA, &bad, Trusted::ReleaseAndTest),
                Err(Error::Signature)
            );
        }
    }

    #[test]
    fn a_signature_of_another_length_is_refused() {
        let signature = test_signing_key().sign(DATA).to_bytes();
        assert_eq!(
            verify(DATA, &signature[..63], Trusted::ReleaseAndTest),
            Err(Error::Signature)
        );
        let mut longer = signature.to_vec();
        longer.push(b'\n');
        assert_eq!(
            verify(DATA, &longer, Trusted::ReleaseAndTest),
            Err(Error::Signature)
        );
        assert_eq!(
            verify(DATA, &[], Trusted::ReleaseAndTest),
            Err(Error::Signature)
        );
    }

    #[test]
    fn reads_key_files() {
        let key = [0xab; 32];
        let text = format!("# a comment\n\n{}\n", hex(&key));
        assert_eq!(parse_key(text.as_bytes()), Some(key));
        assert_eq!(parse_key(hex(&key).as_bytes()), Some(key), "a bare line");
        assert_eq!(
            parse_key(format!("{}\r\n", hex(&key)).as_bytes()),
            Some(key)
        );
        assert_eq!(parse_key(hex(&key).to_uppercase().as_bytes()), Some(key));
        for bad in [
            String::new(),
            "# only a comment\n".to_owned(),
            hex(&key[..31]),
            format!("{}0", hex(&key)),
            format!("{}\n{}\n", hex(&key), hex(&key)),
            hex(&key).replace('a', "g"),
        ] {
            assert_eq!(parse_key(bad.as_bytes()), None, "{bad:?}");
        }
    }

    #[test]
    fn writes_hex() {
        assert_eq!(hex(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
    }
}
