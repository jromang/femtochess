//! The answers that a board's hashes must give, known from elsewhere.

use digest::{FixedOutput, Update};

use super::{Hashes, Sha256, Sha512, scoped};

/// A known answer: what was hashed or checked, and whether the answer was the known one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub what: String,
    pub right: bool,
}

/// The message the known answers' signature signs ([`TEST_SIGNATURE`]).
pub const TEST_MESSAGE: &[u8] = b"FemtoChess: the hashes' known answers, signed by the test key\n";

/// The test key's signature of [`TEST_MESSAGE`] (Ed25519 signatures are deterministic).
pub const TEST_SIGNATURE: [u8; 64] = [
    0x73, 0x60, 0x85, 0xdb, 0x31, 0x99, 0x70, 0x1d, 0x16, 0xd9, 0x5e, 0xb3, 0x95, 0xa5, 0xb6, 0x2a,
    0x21, 0x2f, 0xe3, 0x63, 0x7c, 0x9c, 0x5a, 0x8e, 0x8b, 0xf0, 0x9b, 0x1e, 0xae, 0x56, 0x99, 0xec,
    0xdf, 0x41, 0xd6, 0x69, 0xb2, 0xb8, 0xaa, 0xf8, 0xa9, 0x8c, 0xf7, 0x54, 0xe9, 0x49, 0x0b, 0x87,
    0xa2, 0x67, 0x19, 0x29, 0xa2, 0xec, 0xd7, 0xac, 0xe5, 0x0a, 0x85, 0xdb, 0x14, 0x87, 0x13, 0x01,
];

/// FIPS 180-4's examples (and the NIST's one million `a`) for SHA-256 and SHA-512, fed whole and
/// in uneven pieces (across the blocks and the sizes an accelerator's DMA takes), then the test
/// key's signature of [`TEST_MESSAGE`] checked, good and altered: each answer `hashes`'s.
pub fn known_answers(hashes: Hashes) -> Vec<Answer> {
    let million = vec![b'a'; 1_000_000];
    let messages: [(&str, &[u8]); 4] = [
        ("\"\"", b""),
        ("\"abc\"", b"abc"),
        (
            "448 bits",
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
        ),
        ("one million a", &million),
    ];
    let sha256 = [
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0",
    ];
    let sha512 = [
        "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce\
         47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e",
        "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a\
         2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f",
        "204a8fc6dda82f0a0ced7beb8e08a41657c16ef468b228a8279be331a703c335\
         96fd15c13b1b07f9aa1d3bea57789ca031ad85c7a71dd70354ec631238ca3445",
        "e718483d0ce769644e2e42c7bc15b4638e1f98b13b2044285632a803afa973eb\
         de0ff244877ea60a4cb0432ce577c31beb009c5c2c49aa2e4eadb217ad8cc09b",
    ];
    // Across SHA-256's 64-byte blocks and SHA-512's 128-byte ones, and the ESP32-P4's DMA (from
    // 513 bytes, at most 3968 at once).
    const PIECES: [usize; 9] = [1, 63, 65, 127, 129, 511, 513, 3969, 16 * 1024];
    let mut answers = Vec::new();
    for (((name, message), want256), want512) in messages.iter().zip(sha256).zip(sha512) {
        let whole = Sha256::with(hashes).chain(message).finalize();
        answers.push(Answer {
            what: format!("SHA-256 of {name}"),
            right: whole.map(|sum| crate::hex(&sum)).as_deref() == Some(want256),
        });
        let whole512 = sha512_of(hashes, &[message]);
        answers.push(Answer {
            what: format!("SHA-512 of {name}"),
            right: whole512.as_deref() == Some(want512),
        });
        if message.len() > 1000 {
            let pieces = in_pieces(message, &PIECES);
            let mut hash = Sha256::with(hashes);
            for piece in &pieces {
                hash.update(piece);
            }
            answers.push(Answer {
                what: format!("SHA-256 of {name} in uneven pieces"),
                right: hash.finalize().map(|sum| crate::hex(&sum)).as_deref() == Some(want256),
            });
            answers.push(Answer {
                what: format!("SHA-512 of {name} in uneven pieces"),
                right: sha512_of(hashes, &pieces).as_deref() == Some(want512),
            });
        }
    }
    let trusted = crate::Trusted::ReleaseAndTest;
    let good = crate::keys::verify_using(TEST_MESSAGE, &TEST_SIGNATURE, trusted, hashes);
    answers.push(Answer {
        what: "Ed25519: the test key's signature accepted".into(),
        right: good == Ok(crate::Signer::Test),
    });
    let mut altered = TEST_MESSAGE.to_vec();
    altered[0] ^= 1;
    let bad = crate::keys::verify_using(&altered, &TEST_SIGNATURE, trusted, hashes);
    answers.push(Answer {
        what: "Ed25519: an altered message refused".into(),
        right: bad == Err(crate::Error::Signature),
    });
    answers
}

/// `pieces`'s SHA-512 with `hashes`'s, in hexadecimal; none if it failed (or there is none).
pub(super) fn sha512_of(hashes: Hashes, pieces: &[&[u8]]) -> Option<String> {
    let mut sum = None;
    scoped(hashes, || {
        let mut hash = Sha512::default();
        for piece in pieces {
            Update::update(&mut hash, piece);
        }
        sum = Some(crate::hex(&hash.finalize_fixed()));
        true
    })
    .then_some(sum)
    .flatten()
}

/// `data` cut into pieces of the sizes `sizes`, in turn, again and again.
pub(super) fn in_pieces<'a>(mut data: &'a [u8], sizes: &[usize]) -> Vec<&'a [u8]> {
    let mut pieces = Vec::new();
    for &size in sizes.iter().cycle() {
        if data.is_empty() {
            break;
        }
        let (piece, rest) = data.split_at(size.min(data.len()));
        pieces.push(piece);
        data = rest;
    }
    pieces
}
