//! SHA-256 and SHA-512 on the accelerator, through ESP-IDF's PSA Crypto: why, `sha.rs` tells.

use esp_idf_svc::sys::{
    psa_algorithm_t, psa_hash_abort, psa_hash_finish, psa_hash_operation_t, psa_hash_setup,
    psa_hash_update,
};
use femtochess_sdpack::hash::{Hasher, Hashes};
use log::warn;

/// PSA's algorithms (`psa/crypto_values.h`) and its success.
const PSA_ALG_SHA_256: psa_algorithm_t = 0x0200_0009;
const PSA_ALG_SHA_512: psa_algorithm_t = 0x0200_000b;
const PSA_SUCCESS: i32 = 0;

/// SHA-256 and SHA-512 on the accelerator.
pub(crate) const HASHES: Hashes = Hashes {
    sha256: Some(sha256),
    sha512: Some(sha512),
};

fn sha256() -> Box<dyn Hasher> {
    Psa::start(PSA_ALG_SHA_256, 32)
}

fn sha512() -> Box<dyn Hasher> {
    Psa::start(PSA_ALG_SHA_512, 64)
}

/// A hash under way in PSA Crypto.
struct Psa {
    operation: psa_hash_operation_t,
    /// Its digest's size.
    size: usize,
    /// False once PSA refused it (at its start, an update): its digest is then no digest.
    ok: bool,
}

// SAFETY: the operation's context is this hash's own (the driver allocated it for it alone), used
// by one thread at a time (`&mut self`); the accelerator it drives is shared under ESP-IDF's lock,
// which every update and the finish take.
unsafe impl Send for Psa {}

impl Psa {
    /// A new hash of `algorithm`, whose digests are `size` bytes.
    fn start(algorithm: psa_algorithm_t, size: usize) -> Box<dyn Hasher> {
        // Boxed before it starts: PSA's operation is not moved once set up.
        let mut hash = Box::new(Psa {
            // PSA_HASH_OPERATION_INIT: all zeros.
            operation: psa_hash_operation_t::default(),
            size,
            ok: true,
        });
        // SAFETY: an operation in its initial state (zeros), alive until `Drop` aborts it.
        let status = unsafe { psa_hash_setup(&raw mut hash.operation, algorithm) };
        if status != PSA_SUCCESS {
            warn!("sha: PSA's hash 0x{algorithm:08x} not started (status {status})");
            hash.ok = false;
        }
        hash
    }
}

impl Hasher for Psa {
    fn update(&mut self, data: &[u8]) {
        if !self.ok || data.is_empty() {
            return;
        }
        // SAFETY: an operation set up and not finished; PSA reads `data`, valid for its length,
        // during the call only (by DMA from PSRAM or internal RAM, its caches written back first
        // by the driver).
        let status = unsafe { psa_hash_update(&raw mut self.operation, data.as_ptr(), data.len()) };
        if status != PSA_SUCCESS {
            warn!(
                "sha: PSA's hash refused {} bytes (status {status})",
                data.len()
            );
            self.ok = false;
        }
    }

    fn finish(mut self: Box<Self>, out: &mut [u8]) -> bool {
        if !self.ok || out.len() != self.size {
            return false;
        }
        let mut length = 0;
        // SAFETY: an operation set up and not finished; PSA writes at most `out.len()` bytes into
        // `out`, and the digest's length into `length`.
        let status = unsafe {
            psa_hash_finish(
                &raw mut self.operation,
                out.as_mut_ptr(),
                out.len(),
                &raw mut length,
            )
        };
        if status != PSA_SUCCESS || length != self.size {
            warn!("sha: PSA's hash not finished (status {status}, {length} bytes)");
            return false;
        }
        true
    }
}

impl Drop for Psa {
    fn drop(&mut self) {
        // SAFETY: aborting an operation in any state frees its context; one finished (or never
        // set up) is left as it is.
        unsafe { psa_hash_abort(&raw mut self.operation) };
    }
}
