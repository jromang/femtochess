//! The updates' hashes: SHA-512 for the signatures (Ed25519's, [`crate::verify`]), SHA-256 for
//! the files ([`Sha256`]: the downloads, a card's files, the firmware's image).
//!
//! A board with a hash accelerator installs its own at start ([`install`], [`Hashes`]): every
//! signature checked and every [`Sha256`] then runs on it. Without it, the `sha2` crate's:
//! SHA-256 always (it is small, and shared with Lichess's sign-in and the ROMs' checks), SHA-512
//! with the `software-sha512` feature (the PC's). A board's build leaves that feature out and
//! installs its own SHA-512, so that `sha2`'s takes none of its flash (some 36 KB on the
//! ESP32-P4). Without either, there is no SHA-512: every signature is refused.
//!
//! A hash that fails (the board's hardware) is no hash: a signature it checked is refused, a file
//! it hashed is not the file ([`Sha256::finalize`] says `None`).
//!
//! The board's hashes are reached through this hook only, so that the `unsafe` of their foreign
//! calls stays in the board's crate.

use std::cell::Cell;
use std::sync::{PoisonError, RwLock};

use digest::consts::U64;
use digest::{FixedOutput, HashMarker, Output, OutputSizeUser, Update};

#[cfg(any(test, feature = "test-key"))]
mod known;

#[cfg(any(test, feature = "test-key"))]
pub use known::{Answer, TEST_MESSAGE, TEST_SIGNATURE, known_answers};

/// A hash under way on a board's accelerator: its data, then its digest.
pub trait Hasher: Send {
    fn update(&mut self, data: &[u8]);
    /// Writes the digest into `out` (32 bytes for SHA-256, 64 for SHA-512): whether the hash
    /// was made. When it was not (the hardware failed, now or at the start), `out` means nothing.
    fn finish(self: Box<Self>, out: &mut [u8]) -> bool;
}

/// Starts a hash on a board's accelerator.
pub type NewHasher = fn() -> Box<dyn Hasher>;

/// A board's hashes: each one it has, the `sha2` crate's for the others.
#[derive(Clone, Copy, Debug, Default)]
pub struct Hashes {
    pub sha256: Option<NewHasher>,
    pub sha512: Option<NewHasher>,
}

impl Hashes {
    /// The `sha2` crate's, both (SHA-512 with the `software-sha512` feature only).
    pub const SOFTWARE: Hashes = Hashes {
        sha256: None,
        sha512: None,
    };
}

/// The hashes a board installed.
static INSTALLED: RwLock<Hashes> = RwLock::new(Hashes::SOFTWARE);

/// Installs a board's hashes: every signature checked and every [`Sha256`] made from then on runs
/// on them ([`Hashes::SOFTWARE`]: the `sha2` crate's again). A board does it once at start, before
/// anything is checked; the PC never does.
pub fn install(hashes: Hashes) {
    *INSTALLED.write().unwrap_or_else(PoisonError::into_inner) = hashes;
}

/// The hashes installed.
pub fn installed() -> Hashes {
    *INSTALLED.read().unwrap_or_else(PoisonError::into_inner)
}

/// A SHA-256 under way: the board's if it installed one, else the `sha2` crate's.
pub struct Sha256(Inner256);

enum Inner256 {
    Board(Box<dyn Hasher>),
    Software(sha2::Sha256),
}

impl Default for Sha256 {
    fn default() -> Sha256 {
        Sha256::new()
    }
}

impl std::fmt::Debug for Sha256 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let on = match self.0 {
            Inner256::Board(_) => "the board's",
            Inner256::Software(_) => "sha2's",
        };
        write!(f, "Sha256({on})")
    }
}

impl Sha256 {
    /// The installed one ([`install`]).
    pub fn new() -> Sha256 {
        Sha256::with(installed())
    }

    /// `hashes`'s.
    pub fn with(hashes: Hashes) -> Sha256 {
        Sha256(match hashes.sha256 {
            Some(new) => Inner256::Board(new()),
            None => Inner256::Software(<sha2::Sha256 as sha2::Digest>::new()),
        })
    }

    pub fn update(&mut self, data: &[u8]) {
        match &mut self.0 {
            Inner256::Board(hasher) => hasher.update(data),
            Inner256::Software(hash) => sha2::Digest::update(hash, data),
        }
    }

    /// The digest; `None` when the board's hash failed.
    pub fn finalize(self) -> Option<[u8; 32]> {
        match self.0 {
            Inner256::Board(hasher) => {
                let mut out = [0; 32];
                hasher.finish(&mut out).then_some(out)
            }
            Inner256::Software(hash) => Some(sha2::Digest::finalize(hash).into()),
        }
    }

    /// The digest of `data`, with the installed SHA-256.
    pub fn digest(data: &[u8]) -> Option<[u8; 32]> {
        Sha256::new().chain(data).finalize()
    }

    fn chain(mut self, data: &[u8]) -> Sha256 {
        self.update(data);
        self
    }
}

thread_local! {
    /// The SHA-512 of the signatures checked on this thread, while [`scoped`] runs: the board's,
    /// or none (the `sha2` crate's, with the `software-sha512` feature).
    static SHA512: Cell<Option<NewHasher>> = const { Cell::new(None) };
    /// Whether a SHA-512 failed, while [`scoped`] runs.
    static FAILED: Cell<bool> = const { Cell::new(false) };
}

/// Runs `check` (a signature's, [`Sha512`] its hash) with `hashes`'s SHA-512: its verdict, false
/// if a hash failed.
pub(crate) fn scoped(hashes: Hashes, check: impl FnOnce() -> bool) -> bool {
    let before = SHA512.replace(hashes.sha512);
    FAILED.set(false);
    let verdict = check();
    let failed = FAILED.replace(false);
    SHA512.set(before);
    verdict && !failed
}

/// The SHA-512 of Ed25519 ([`ed25519_dalek::hazmat::raw_verify`]'s digest): the one [`scoped`]
/// gives this thread. A hash that fails, or none at all, is told to [`scoped`].
pub(crate) struct Sha512(Inner512);

enum Inner512 {
    Board(Box<dyn Hasher>),
    #[cfg(feature = "software-sha512")]
    Software(sha2::Sha512),
    /// No SHA-512 in this build: the board installed none.
    #[cfg(not(feature = "software-sha512"))]
    Missing,
}

impl Default for Sha512 {
    fn default() -> Sha512 {
        Sha512(match SHA512.get() {
            Some(new) => Inner512::Board(new()),
            #[cfg(feature = "software-sha512")]
            None => Inner512::Software(<sha2::Sha512 as sha2::Digest>::new()),
            #[cfg(not(feature = "software-sha512"))]
            None => Inner512::Missing,
        })
    }
}

impl Update for Sha512 {
    fn update(&mut self, data: &[u8]) {
        match &mut self.0 {
            Inner512::Board(hasher) => hasher.update(data),
            #[cfg(feature = "software-sha512")]
            Inner512::Software(hash) => sha2::Digest::update(hash, data),
            #[cfg(not(feature = "software-sha512"))]
            Inner512::Missing => {}
        }
    }
}

impl OutputSizeUser for Sha512 {
    type OutputSize = U64;
}

impl FixedOutput for Sha512 {
    fn finalize_into(self, out: &mut Output<Self>) {
        let made = match self.0 {
            Inner512::Board(hasher) => hasher.finish(out.as_mut_slice()),
            #[cfg(feature = "software-sha512")]
            Inner512::Software(hash) => {
                out.copy_from_slice(&sha2::Digest::finalize(hash));
                true
            }
            #[cfg(not(feature = "software-sha512"))]
            Inner512::Missing => false,
        };
        if !made {
            FAILED.set(true);
        }
    }
}

impl HashMarker for Sha512 {}

#[cfg(test)]
mod tests {
    use super::known::{in_pieces, sha512_of};
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// SHA-256 or SHA-512 through the hook, `sha2`'s underneath.
    enum Software {
        Sha256(sha2::Sha256),
        Sha512(sha2::Sha512),
    }

    impl Software {
        fn update(&mut self, data: &[u8]) {
            match self {
                Software::Sha256(hash) => sha2::Digest::update(hash, data),
                Software::Sha512(hash) => sha2::Digest::update(hash, data),
            }
        }

        fn finish(self, out: &mut [u8]) {
            match self {
                Software::Sha256(hash) => out.copy_from_slice(&sha2::Digest::finalize(hash)),
                Software::Sha512(hash) => out.copy_from_slice(&sha2::Digest::finalize(hash)),
            }
        }
    }

    /// A board's hash that works, counted.
    struct Counted(Software);

    static MADE: AtomicUsize = AtomicUsize::new(0);

    impl Hasher for Counted {
        fn update(&mut self, data: &[u8]) {
            self.0.update(data);
        }

        fn finish(self: Box<Self>, out: &mut [u8]) -> bool {
            self.0.finish(out);
            true
        }
    }

    fn counted_256() -> Box<dyn Hasher> {
        MADE.fetch_add(1, Ordering::Relaxed);
        Box::new(Counted(Software::Sha256(sha2::Digest::new())))
    }

    fn counted_512() -> Box<dyn Hasher> {
        MADE.fetch_add(1, Ordering::Relaxed);
        Box::new(Counted(Software::Sha512(sha2::Digest::new())))
    }

    /// A hardware that fails: its digest is the right one, but it says it failed.
    struct Failing(Software);

    impl Hasher for Failing {
        fn update(&mut self, data: &[u8]) {
            self.0.update(data);
        }

        fn finish(self: Box<Self>, out: &mut [u8]) -> bool {
            self.0.finish(out);
            false
        }
    }

    fn failing_256() -> Box<dyn Hasher> {
        Box::new(Failing(Software::Sha256(sha2::Digest::new())))
    }

    fn failing_512() -> Box<dyn Hasher> {
        Box::new(Failing(Software::Sha512(sha2::Digest::new())))
    }

    const COUNTED: Hashes = Hashes {
        sha256: Some(counted_256),
        sha512: Some(counted_512),
    };

    #[cfg(feature = "software-sha512")]
    #[test]
    fn the_known_answers_are_right_in_software() {
        for answer in known_answers(Hashes::SOFTWARE) {
            assert!(answer.right, "{}", answer.what);
        }
    }

    #[test]
    fn the_known_answers_are_right_through_a_boards_hashes() {
        let before = MADE.load(Ordering::Relaxed);
        let answers = known_answers(COUNTED);
        assert_eq!(answers.len(), 12);
        for answer in &answers {
            assert!(answer.right, "{}", answer.what);
        }
        assert!(
            MADE.load(Ordering::Relaxed) - before >= 12,
            "the board's ran"
        );
    }

    #[test]
    fn the_test_signature_is_the_test_keys() {
        use ed25519_dalek::{Signer as _, SigningKey};
        let seed = crate::parse_key(include_bytes!("../keys/test.key")).expect("keys/test.key");
        let signature = SigningKey::from_bytes(&seed).sign(TEST_MESSAGE).to_bytes();
        assert_eq!(crate::hex(&signature), crate::hex(&TEST_SIGNATURE));
    }

    #[test]
    fn a_hash_that_fails_is_no_hash() {
        let failing = Hashes {
            sha256: Some(failing_256),
            sha512: Some(failing_512),
        };
        assert_eq!(Sha256::with(failing).chain(b"abc").finalize(), None);
        assert_eq!(sha512_of(failing, &[b"abc"]), None);
        // The signature is good, the hash right, but said to have failed: refused.
        assert_eq!(
            crate::keys::verify_using(
                TEST_MESSAGE,
                &TEST_SIGNATURE,
                crate::Trusted::ReleaseAndTest,
                failing
            ),
            Err(crate::Error::Signature)
        );
        let answers = known_answers(failing);
        assert!(
            answers
                .iter()
                .all(|a| !a.right || a.what.contains("refused"))
        );
        // The failure does not stay with the thread.
        assert_eq!(
            crate::keys::verify_using(
                TEST_MESSAGE,
                &TEST_SIGNATURE,
                crate::Trusted::ReleaseAndTest,
                COUNTED
            ),
            Ok(crate::Signer::Test)
        );
    }

    /// A build without `software-sha512` (a board's) and no SHA-512 installed: nothing is signed.
    #[cfg(not(feature = "software-sha512"))]
    #[test]
    fn without_any_sha512_every_signature_is_refused() {
        assert_eq!(sha512_of(Hashes::SOFTWARE, &[b"abc"]), None);
        assert_eq!(
            crate::keys::verify_using(
                TEST_MESSAGE,
                &TEST_SIGNATURE,
                crate::Trusted::ReleaseAndTest,
                Hashes::SOFTWARE
            ),
            Err(crate::Error::Signature)
        );
        let answers = known_answers(COUNTED);
        assert!(answers.iter().all(|a| a.right), "the board's own");
    }

    #[test]
    fn installed_hashes_are_used() {
        // A board's hashes, right ones: other tests running meanwhile get right answers too.
        install(COUNTED);
        assert!(installed().sha256.is_some() && installed().sha512.is_some());
        let before = MADE.load(Ordering::Relaxed);
        assert_eq!(
            Sha256::digest(b"abc")
                .map(|sum| crate::hex(&sum))
                .as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert_eq!(
            crate::verify(
                TEST_MESSAGE,
                &TEST_SIGNATURE,
                crate::Trusted::ReleaseAndTest
            ),
            Ok(crate::Signer::Test)
        );
        assert!(MADE.load(Ordering::Relaxed) - before >= 2);
        install(Hashes::SOFTWARE);
        assert_eq!(format!("{:?}", Sha256::new()), "Sha256(sha2's)");
    }

    #[test]
    fn cuts_in_pieces() {
        let data: Vec<u8> = (0..20).collect();
        let pieces = in_pieces(&data, &[1, 3, 7]);
        assert_eq!(
            pieces.iter().map(|p| p.len()).collect::<Vec<_>>(),
            [1, 3, 7, 1, 3, 5]
        );
        assert_eq!(pieces.concat(), data);
    }
}
