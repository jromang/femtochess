//! The keys a build trusts, and the check of a detached signature.
//!
//! A key file is text: comment lines starting with `#`, then the key on a line of its own, as 64
//! hexadecimal digits (an Ed25519 public key, or a private key's 32-byte seed). A signature
//! (`latest.json.sig`) is the 64 raw bytes of the Ed25519 signature of the signed file's exact
//! bytes.

use ed25519_dalek::hazmat::raw_verify;
use ed25519_dalek::{Signature, VerifyingKey};

use crate::Error;
use crate::hash::{self, Hashes};

/// The release key, which signs what FemtoChess publishes: every build trusts it. Its private
/// half never enters the repository.
pub const RELEASE_KEY: [u8; 32] = match parse_key(include_bytes!("../keys/release.pub")) {
    Some(key) => key,
    None => panic!("keys/release.pub is not a key file"),
};

/// The set of release keys that this build trusts, which grows by one when a key is replaced
/// (`docs/book/board/updates.md`, "Replacing the release key").
pub const KEY_SET: u32 = 1;

/// The test key, committed with its private half (`keys/test.key`): for the tests, the
/// simulator's end-to-end runs and the firmware's emulator builds, and only when they ask for it
/// ([`Trusted::ReleaseAndTest`]). Nothing published is ever signed with it, and a released firmware
/// does not have it (the `test-key` feature).
#[cfg(any(test, feature = "test-key"))]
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
    #[cfg(any(test, feature = "test-key"))]
    ReleaseAndTest,
}

impl Trusted {
    /// The public keys, each with whose it is.
    pub fn keys(self) -> &'static [([u8; 32], Signer)] {
        match self {
            Trusted::Release => &[(RELEASE_KEY, Signer::Release)],
            #[cfg(any(test, feature = "test-key"))]
            Trusted::ReleaseAndTest => &[(RELEASE_KEY, Signer::Release), (TEST_KEY, Signer::Test)],
        }
    }
}

/// Which trusted key made a good signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signer {
    Release,
    #[cfg(any(test, feature = "test-key"))]
    Test,
}

/// Checks that `signature` (64 raw bytes) is a trusted key's over exactly `data`: whose it is.
/// Strict Ed25519: no weak key, no malleable signature. Its SHA-512 is the installed one
/// ([`hash::install`]).
pub fn verify(data: &[u8], signature: &[u8], trusted: Trusted) -> Result<Signer, Error> {
    verify_using(data, signature, trusted, hash::installed())
}

/// [`verify`] with `hashes`'s SHA-512 (a board's check of its own hashes).
pub fn verify_using(
    data: &[u8],
    signature: &[u8],
    trusted: Trusted,
    hashes: Hashes,
) -> Result<Signer, Error> {
    let signature = Signature::from_slice(signature).map_err(|_| Error::Signature)?;
    trusted
        .keys()
        .iter()
        .find(|(key, _)| {
            VerifyingKey::from_bytes(key).is_ok_and(|key| {
                hash::scoped(hashes, || {
                    strict(&key, data, &signature, raw_verify::<hash::Sha512>)
                })
            })
        })
        .map(|(_, signer)| *signer)
        .ok_or(Error::Signature)
}

/// Ed25519's check of a signature, with a SHA-512 of its own ([`raw_verify`]).
type Check = fn(&VerifyingKey, &[u8], &Signature) -> Result<(), ed25519_dalek::SignatureError>;

/// `VerifyingKey::verify_strict`, its hash `check`'s: the key and the signature's R both points
/// not of small order (R decompressed), then `check` (its s reduced, and the group equation).
fn strict(key: &VerifyingKey, data: &[u8], signature: &Signature, check: Check) -> bool {
    // R decompressed as `verify_strict` does it (`CompressedEdwardsY::decompress`), as a key is.
    let r_strong = VerifyingKey::from_bytes(signature.r_bytes()).is_ok_and(|r| !r.is_weak());
    !key.is_weak() && r_strong && check(key, data, signature).is_ok()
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

    /// Signatures made by hand, as an attacker would, checked by `verify_strict` and by ours
    /// (its SHA-512 sha2's, directly and through the hook): the same verdicts.
    #[test]
    #[expect(clippy::too_many_lines, reason = "a table of expectations")]
    fn checks_as_verify_strict_does() {
        use curve25519_dalek::constants::ED25519_BASEPOINT_POINT;
        use curve25519_dalek::scalar::Scalar;
        use ed25519_dalek::hazmat::ExpandedSecretKey;
        use sha2::Digest;

        let seed = parse_key(include_bytes!("../keys/test.key")).expect("keys/test.key");
        let secret = ExpandedSecretKey::from(&seed).scalar;
        let public = SigningKey::from_bytes(&seed).verifying_key().to_bytes();
        // Ed25519's k: SHA-512(R ‖ A ‖ M), reduced.
        let k = |r: &[u8; 32], key: &[u8; 32], message: &[u8]| {
            Scalar::from_hash(
                sha2::Sha512::new()
                    .chain_update(r)
                    .chain_update(key)
                    .chain_update(message),
            )
        };
        let signature = |r: [u8; 32], s: [u8; 32]| {
            let mut bytes = [0u8; 64];
            bytes[..32].copy_from_slice(&r);
            bytes[32..].copy_from_slice(&s);
            bytes
        };
        let identity: [u8; 32] = {
            let mut y = [0; 32];
            y[0] = 1;
            y
        };
        // A point of order 8 ("Taming the many EdDSAs", Chalkias et al.).
        let order_8: [u8; 32] = [
            0xc7, 0x17, 0x6a, 0x70, 0x3d, 0x4d, 0xd8, 0x4f, 0xba, 0x3c, 0x0b, 0x76, 0x0d, 0x10,
            0x67, 0x0f, 0x2a, 0x20, 0x53, 0xfa, 0x2c, 0x39, 0xcc, 0xc6, 0x4e, 0xc7, 0xfd, 0x77,
            0x92, 0xac, 0x03, 0x7a,
        ];
        // ℓ, the group's order, little-endian.
        let order: [u8; 32] = [
            0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9,
            0xde, 0x14, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10,
        ];

        // (what, key, signature, message, whether the cofactorless equation holds).
        type Case = (&'static str, [u8; 32], [u8; 64], Vec<u8>, bool);
        let mut cases: Vec<Case> = Vec::new();
        let good = test_signing_key().sign(DATA).to_bytes();
        cases.push(("a good signature", public, good, DATA.to_vec(), true));
        let mut other = DATA.to_vec();
        other.push(b' ');
        cases.push(("another message", public, good, other, false));
        // R the identity, s = k·a: [s]B = R + [k]A holds, R of small order.
        let s = k(&identity, &public, DATA) * secret;
        cases.push((
            "R of small order",
            public,
            signature(identity, s.to_bytes()),
            DATA.to_vec(),
            true,
        ));
        // A weak key (the identity): R = [s]B passes for any message.
        let s = Scalar::from_bytes_mod_order([42; 32]);
        let r = (ED25519_BASEPOINT_POINT * s).compress().to_bytes();
        cases.push((
            "a key of order 1",
            identity,
            signature(r, s.to_bytes()),
            DATA.to_vec(),
            true,
        ));
        // A weak key of order 8: R = [s]B passes when 8 divides k.
        let mut seed_s = 0u8;
        let (r, s) = loop {
            seed_s += 1;
            let s = Scalar::from_bytes_mod_order([seed_s; 32]);
            let r = (ED25519_BASEPOINT_POINT * s).compress().to_bytes();
            if k(&r, &order_8, DATA).to_bytes()[0] % 8 == 0 {
                break (r, s);
            }
        };
        cases.push((
            "a key of order 8",
            order_8,
            signature(r, s.to_bytes()),
            DATA.to_vec(),
            true,
        ));
        // s + ℓ: the same equation, s not reduced.
        let mut unreduced = [0u8; 32];
        let mut carry = 0u16;
        for i in 0..32 {
            let sum = u16::from(good[32 + i]) + u16::from(order[i]) + carry;
            unreduced[i] = sum as u8;
            carry = sum >> 8;
        }
        let mut r = [0u8; 32];
        r.copy_from_slice(&good[..32]);
        cases.push((
            "s not reduced",
            public,
            signature(r, unreduced),
            DATA.to_vec(),
            false,
        ));
        // R not a point (y = 2 has no x on the curve).
        let mut not_a_point = [0u8; 32];
        not_a_point[0] = 2;
        assert!(VerifyingKey::from_bytes(&not_a_point).is_err());
        cases.push((
            "R not a point",
            public,
            signature(not_a_point, good[32..].try_into().expect("32 bytes")),
            DATA.to_vec(),
            false,
        ));

        for (what, key, bytes, message, cofactorless) in cases {
            let signature = Signature::from_bytes(&bytes);
            let Ok(key) = VerifyingKey::from_bytes(&key) else {
                panic!("{what}: not a key");
            };
            let theirs = key.verify_strict(&message, &signature).is_ok();
            let ours = strict(&key, &message, &signature, raw_verify::<sha2::Sha512>);
            assert_eq!(ours, theirs, "{what}");
            // Through the hook, its software SHA-512 (a board's build has none).
            #[cfg(feature = "software-sha512")]
            {
                let hooked = hash::scoped(Hashes::SOFTWARE, || {
                    strict(&key, &message, &signature, raw_verify::<hash::Sha512>)
                });
                assert_eq!(hooked, theirs, "{what}, through the hook");
            }
            assert_eq!(
                raw_verify::<sha2::Sha512>(&key, &message, &signature).is_ok(),
                cofactorless,
                "{what}: the equation alone"
            );
        }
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
