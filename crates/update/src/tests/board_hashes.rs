use std::sync::atomic::{AtomicUsize, Ordering};

use femtochess_sdpack::hash::Hasher;

pub(super) static SHA256: AtomicUsize = AtomicUsize::new(0);
pub(super) static SHA512: AtomicUsize = AtomicUsize::new(0);

enum Counted {
    Sha256(sha2::Sha256),
    Sha512(sha2::Sha512),
}

impl Hasher for Counted {
    fn update(&mut self, data: &[u8]) {
        match self {
            Counted::Sha256(hash) => sha2::Digest::update(hash, data),
            Counted::Sha512(hash) => sha2::Digest::update(hash, data),
        }
    }

    fn finish(self: Box<Self>, out: &mut [u8]) -> bool {
        match *self {
            Counted::Sha256(hash) => out.copy_from_slice(&sha2::Digest::finalize(hash)),
            Counted::Sha512(hash) => out.copy_from_slice(&sha2::Digest::finalize(hash)),
        }
        true
    }
}

pub(super) fn sha256() -> Box<dyn Hasher> {
    SHA256.fetch_add(1, Ordering::Relaxed);
    Box::new(Counted::Sha256(sha2::Digest::new()))
}

pub(super) fn sha512() -> Box<dyn Hasher> {
    SHA512.fetch_add(1, Ordering::Relaxed);
    Box::new(Counted::Sha512(sha2::Digest::new()))
}

pub(super) fn made() -> (usize, usize) {
    (
        SHA256.load(Ordering::Relaxed),
        SHA512.load(Ordering::Relaxed),
    )
}
