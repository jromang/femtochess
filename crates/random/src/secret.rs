//! What nobody can guess: the system's random bytes, and identifiers and tokens made of them.

use std::io;

/// So many random bytes.
pub fn bytes<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes)?;
    Ok(bytes)
}

/// `N` random bytes in lowercase hexadecimal, two figures each.
pub fn hex<const N: usize>() -> io::Result<String> {
    Ok(hex::encode(bytes::<N>()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_hexadecimal_and_never_the_same() {
        let id = hex::<16>().expect("random");
        assert_eq!(id.len(), 32);
        assert!(id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
        assert_ne!(id, hex::<16>().expect("random"));
    }
}
