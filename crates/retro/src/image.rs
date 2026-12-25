//! Memory images of a fixed size, made on the heap: the board's stacks hold no 64 KB array.

/// `image` as exactly `N` bytes, `blank` after its end.
pub(crate) fn exact<const N: usize>(mut image: Vec<u8>, blank: u8) -> Box<[u8; N]> {
    image.resize(N, blank);
    match image.into_boxed_slice().try_into() {
        Ok(image) => image,
        Err(_) => unreachable!("resized to N bytes"),
    }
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
