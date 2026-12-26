//! The ESP32-P4's SHA accelerator for the updates (#203): Ed25519's SHA-512 (the releases'
//! signatures) and the large SHA-256s (each download, the install mode's image, the files of a
//! card without a record), installed at start as the updates' hashes
//! (`femtochess_sdpack::hash`). The PC keeps the `sha2` crate's; this firmware has no SHA-512 of
//! its own besides the accelerator's (`sha2`'s, some 36 KB, left out of its flash).
//!
//! The accelerator (ESP32-P4 TRM v1.0, chapter 32) hashes SHA-1, SHA-224, SHA-256, SHA-384,
//! SHA-512, SHA-512/224, SHA-512/256 and SHA-512/t, a block at a time or by DMA. It is reached
//! through ESP-IDF's PSA Crypto (`psa_hash_*`, mbedTLS 4), whose ESP driver runs SHA-256 and
//! SHA-512 on it (`CONFIG_MBEDTLS_HARDWARE_SHA`, on by default; the driver is already in the
//! firmware for TLS): blocks of 513 bytes or more by DMA (3968 at a time), straight from PSRAM. Each
//! hash keeps its state in its own context (in internal RAM, allocated by the driver), and the
//! accelerator is taken for each update under ESP-IDF's lock, which it shares with the AES
//! accelerator (TLS's): hashes on several threads, and TLS beside them, each wait their turn, for
//! the time of one update (16 or 64 KB: well under a millisecond on the board).
//!
//! Built for esp-emu or with `pie-check`, the start checks known answers on the accelerator and
//! times it against `sha2` ([`hashes`]). esp-emu 1.6.0's documentation lists SHA-1, SHA-224 and
//! SHA-256 for its accelerators, yet it runs the P4's SHA-512 too: every known answer is right
//! there. Built for esp-emu, which has `sha2`'s SHA-512 for the comparison (the `emu` feature), a
//! SHA-512 that gave wrong answers would be left to `sha2`'s for the run.

use femtochess_sdpack::hash::Hashes;

#[cfg(not(any(feature = "emu", feature = "pie-check")))]
use crate::ffi::sha::HASHES;

/// The updates' hashes to install at start: the accelerator's. Built for esp-emu or with
/// `pie-check`, its known answers checked and timed first.
pub(crate) fn hashes() -> Hashes {
    #[cfg(any(feature = "emu", feature = "pie-check"))]
    return check::run();
    #[cfg(not(any(feature = "emu", feature = "pie-check")))]
    HASHES
}

/// The accelerator's known answers and its times against `sha2`'s, at start (`emu`, `pie-check`).
#[cfg(any(feature = "emu", feature = "pie-check"))]
mod check {
    use std::time::{Duration, Instant};

    use femtochess_sdpack::hash::{self, Hashes, Sha256, TEST_MESSAGE, TEST_SIGNATURE};
    use femtochess_sdpack::{Trusted, verify_using};
    use log::{error, info, warn};

    use crate::ffi::sha::HASHES;

    /// The size of the images timed (in PSRAM), and of the firmware's (`femtochess.bin`, 0.2.0).
    const TIMED: usize = 4 << 20;
    const IMAGE: f64 = 14_277_488.0;

    /// Checks the accelerator's known answers, times it, and says which hashes to install.
    pub(crate) fn run() -> Hashes {
        let start = Instant::now();
        let answers = hash::known_answers(HASHES);
        for answer in answers.iter().filter(|a| !a.right) {
            error!("sha: {}: WRONG on the accelerator", answer.what);
        }
        let right = |prefixes: &[&str]| {
            answers
                .iter()
                .filter(|a| prefixes.iter().any(|p| a.what.starts_with(p)))
                .all(|a| a.right)
        };
        let sha256 = right(&["SHA-256"]);
        let sha512 = right(&["SHA-512", "Ed25519"]);
        info!(
            "sha: the accelerator's known answers: {} of {} right (SHA-256: {}, SHA-512 and \
             Ed25519: {}), in {:?}",
            answers.iter().filter(|a| a.right).count(),
            answers.len(),
            if sha256 { "ok" } else { "WRONG" },
            if sha512 { "ok" } else { "WRONG" },
            start.elapsed()
        );
        time();
        if cfg!(feature = "emu") && !sha512 {
            warn!(
                "sha: the accelerator's SHA-512 gives wrong answers under this emulator: Ed25519's \
                 SHA-512 in software (sha2) for this run, SHA-256 on the accelerator"
            );
            return Hashes {
                sha256: HASHES.sha256,
                sha512: None,
            };
        }
        if !sha256 || !sha512 {
            error!("sha: the accelerator gives wrong answers: the updates will be refused");
        }
        info!("sha: the updates' SHA-256 and SHA-512 on the accelerator");
        HASHES
    }

    /// The SHA-256 of `data` hashed `piece` bytes at a time with `hashes`'s, and its time.
    fn sha256(hashes: Hashes, data: &[u8], piece: usize) -> (Option<[u8; 32]>, Duration) {
        let start = Instant::now();
        let mut hash = Sha256::with(hashes);
        for chunk in data.chunks(piece) {
            hash.update(chunk);
        }
        (hash.finalize(), start.elapsed())
    }

    /// One Ed25519 check of `message` with `hashes`'s SHA-512, and its time: the release key's
    /// signature of it, refused at the check's end (the same work as one accepted).
    fn ed25519(hashes: Hashes, message: &[u8]) -> Duration {
        let start = Instant::now();
        let refused = verify_using(message, &TEST_SIGNATURE, Trusted::Release, hashes).is_err();
        let took = start.elapsed();
        if !refused {
            error!("sha: the test key's signature taken for the release key's");
        }
        took
    }

    /// The accelerator against `sha2`: SHA-256 over a 4 MiB image in PSRAM, read as the install
    /// mode reads it (64 KiB at a time) and as a download comes (16 KiB); one Ed25519 check, of
    /// the known answers' message and of a manifest's 20 KB.
    fn time() {
        let data: Vec<u8> = (0..TIMED).map(|i| (i ^ (i >> 11)) as u8).collect();
        let rate = |t: Duration| TIMED as f64 / t.as_secs_f64() / 1e6;
        for (what, piece) in [
            ("as the install mode reads it, 64 KiB at a time", 64 << 10),
            ("as a download comes, 16 KiB at a time", 16 << 10),
        ] {
            let (software, slow) = sha256(Hashes::SOFTWARE, &data, piece);
            let (hardware, fast) = sha256(HASHES, &data, piece);
            info!(
                "sha: SHA-256 of 4 MiB in PSRAM {what}: sha2 {slow:?} ({:.1} MB/s), the \
                 accelerator {fast:?} ({:.1} MB/s), {}; for the 14 MB image: {:.2} s and {:.2} s",
                rate(slow),
                rate(fast),
                if software.is_some() && software == hardware {
                    "the same digest"
                } else {
                    "DIGESTS DIFFER"
                },
                IMAGE / (rate(slow) * 1e6),
                IMAGE / (rate(fast) * 1e6),
            );
        }
        let manifest = &data[..20_000];
        let short = TEST_MESSAGE.len();
        let hardware = (ed25519(HASHES, TEST_MESSAGE), ed25519(HASHES, manifest));
        // sha2's SHA-512 is in the `emu` build only.
        #[cfg(feature = "emu")]
        {
            let software = (
                ed25519(Hashes::SOFTWARE, TEST_MESSAGE),
                ed25519(Hashes::SOFTWARE, manifest),
            );
            info!(
                "sha: one Ed25519 check of {short} bytes: with sha2's SHA-512 {:?}, the \
                 accelerator's {:?}; of 20 KB (a manifest's size): {:?} and {:?}",
                software.0, hardware.0, software.1, hardware.1
            );
        }
        #[cfg(not(feature = "emu"))]
        info!(
            "sha: one Ed25519 check of {short} bytes with the accelerator's SHA-512: {:?}; of 20 \
             KB (a manifest's size): {:?}",
            hardware.0, hardware.1
        );
    }
}
