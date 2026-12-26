//! Memory images of a fixed size, made on the heap: the board's stacks hold no 64 KB array.

use std::sync::Arc;

/// `image` as exactly `N` bytes, `blank` after its end.
pub(crate) fn exact<const N: usize>(mut image: Vec<u8>, blank: u8) -> Box<[u8; N]> {
    image.resize(N, blank);
    match image.into_boxed_slice().try_into() {
        Ok(image) => image,
        Err(_) => unreachable!("resized to N bytes"),
    }
}

/// The ROM image, `N` bytes (a power of two), from `bytes` placed at `at`; the rest `0xFF`.
pub(crate) fn placed<const N: usize>(parts: &[(usize, &[u8])]) -> Arc<[u8; N]> {
    let mut bytes = vec![0xff; N];
    for &(at, part) in parts {
        let end = (at + part.len()).min(N);
        if at < end {
            bytes[at..end].copy_from_slice(&part[..end - at]);
        }
    }
    let bytes: Arc<[u8]> = Arc::from(bytes);
    // Built on the heap: an array this size would not fit a small task's stack.
    Arc::<[u8; N]>::try_from(bytes).unwrap_or_else(|_| unreachable!("the image has N bytes"))
}

/// What a processor reads of its two ROMs, sixteen bits at a time: the even bytes' (`-u`) and the
/// odd bytes' (`-l`).
pub(crate) fn interleave(even: &[u8], odd: &[u8]) -> Vec<u8> {
    even.iter().zip(odd).flat_map(|(&e, &o)| [e, o]).collect()
}

#[cfg(test)]
mod tests {
    use super::exact;

    #[test]
    fn fills_and_cuts() {
        assert_eq!(*exact::<4>(vec![1, 2], 0xff), [1, 2, 0xff, 0xff]);
        assert_eq!(*exact::<2>(vec![1, 2, 3], 0), [1, 2]);
    }
}
