//! What 7-segment digits show: a pattern has segment a in bit 0 … g in bit 6, the dot in bit 7.
//! The machines draw their letters and digits alike but for a few, which are values here.

use shakmaty::{File, Rank, Role, Square};

/// The files a to h: `A b C d E F G H`.
pub(crate) const FILES: [u8; 8] = [0x77, 0x7c, 0x39, 0x5e, 0x79, 0x71, 0x3d, 0x76];
/// The files a to h as the Chess Challengers and the SC 2 show them: `A b C d E F g H`, the g
/// like a 9.
pub(crate) const FILES_LOW_G: [u8; 8] = [0x77, 0x7c, 0x39, 0x5e, 0x79, 0x71, 0x6f, 0x76];
/// The files a to h as the Renaissance's LCD shows them: `A b c d E F G h`.
pub(crate) const FILES_LOW_C_H: [u8; 8] = [0x77, 0x7c, 0x58, 0x5e, 0x79, 0x71, 0x3d, 0x74];
/// The ranks 1 to 8.
pub(crate) const RANKS: [u8; 8] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f];

/// The digit `pattern` shows, its 9 with a lower bar or without.
pub(crate) fn digit(pattern: u8) -> Option<u8> {
    match pattern {
        0x3f => Some(0),
        0x67 | 0x6f => Some(9),
        _ => (1..=8)
            .zip(RANKS)
            .find(|&(_, shown)| shown == pattern)
            .map(|(n, _)| n),
    }
}

/// The square a letter and a digit show, in [`FILES`] and [`RANKS`] (the dots ignored).
pub(crate) fn square(file: u8, rank: u8) -> Option<Square> {
    square_in(file, rank, &FILES, &RANKS)
}

/// The square a file's and a rank's segments show, in the tables `files` and `ranks` (the dots
/// ignored).
pub(crate) fn square_in(file: u8, rank: u8, files: &[u8; 8], ranks: &[u8; 8]) -> Option<Square> {
    let f = files.iter().position(|&d| d == file & 0x7f)?;
    let r = ranks.iter().position(|&d| d == rank & 0x7f)?;
    Some(Square::from_coords(
        File::new(f as u32),
        Rank::new(r as u32),
    ))
}

/// The piece of a promotion by its letter, `q`, `r`, `b` or `n` (the dot ignored).
pub(crate) fn piece(pattern: u8) -> Option<Role> {
    match pattern & 0x7f {
        0x67 => Some(Role::Queen),
        0x50 => Some(Role::Rook),
        0x7c => Some(Role::Bishop),
        0x54 => Some(Role::Knight),
        _ => None,
    }
}

/// The piece of a promotion by its letter on the Mephistos: D(ame), T(urm), L(äufer),
/// S(pringer) (the dot ignored).
pub(crate) fn german_piece(pattern: u8) -> Option<Role> {
    match pattern & 0x7f {
        0x5e => Some(Role::Queen),
        0x31 => Some(Role::Rook),
        0x38 => Some(Role::Bishop),
        0x6d => Some(Role::Knight),
        _ => None,
    }
}

/// The piece Saitek's LCDs draw, with the segments of a symbol of its own.
pub(crate) fn piece_symbol(pattern: u8) -> Option<Role> {
    match pattern {
        0x3e => Some(Role::Queen),
        0x3f => Some(Role::Rook),
        0x36 => Some(Role::Bishop),
        0x7c => Some(Role::Knight),
        _ => None,
    }
}

/// The pattern as a character, `?` if it is none that a machine shows.
pub(crate) fn character(pattern: u8) -> char {
    match pattern {
        0x00 => ' ',
        0x3f => '0',
        0x06 => '1',
        0x5b => '2',
        0x4f => '3',
        0x66 => '4',
        0x6d => '5',
        0x7d => '6',
        0x07 => '7',
        0x7f => '8',
        0x6f => '9',
        0x77 => 'A',
        0x7c => 'b',
        0x39 => 'C',
        0x5e => 'd',
        0x79 => 'E',
        0x71 => 'F',
        0x3d => 'G',
        0x76 => 'H',
        0x38 => 'L',
        0x54 => 'n',
        0x5c => 'o',
        0x73 => 'P',
        0x6e => 'y',
        0x50 => 'r',
        0x31 => 'T',
        0x30 => 'I',
        0x40 => '-',
        0x08 => '_',
        _ => '?',
    }
}

/// A digit of the LCDs of Novag, whose segments are on four commons by two lines: `lit` says
/// whether the segment of a common (0 to 3) and a line (0 or 1) is on.
pub(crate) fn on_four_commons(lit: impl Fn(usize, usize) -> bool) -> u8 {
    [(0, 1), (1, 1), (2, 1), (3, 0), (2, 0), (0, 0), (1, 0)]
        .into_iter()
        .enumerate()
        .fold(0, |digit, (segment, (common, line))| {
            digit | u8::from(lit(common, line)) << segment
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_and_a_digit_are_a_square() {
        assert_eq!(square(0x79, 0x66), Some(Square::E4));
        assert_eq!(square(0x79 | 0x80, 0x66 | 0x80), Some(Square::E4));
        assert_eq!(square(0x6f, 0x06), None);
        assert_eq!(
            square_in(0x6f, 0x06, &FILES_LOW_G, &RANKS),
            Some(Square::G1)
        );
        assert_eq!(square(0x79, 0x3f), None);
    }

    #[test]
    fn the_digits_read_as_they_are_drawn() {
        let digits: Vec<u8> = (0..=0xff).filter(|&p| digit(p).is_some()).collect();
        assert_eq!(digits.len(), 11);
        for pattern in digits.into_iter().filter(|&p| p != 0x67) {
            let read = digit(pattern).map(|n| char::from(b'0' + n));
            assert_eq!(read, Some(character(pattern)));
        }
        assert_eq!(digit(0x67), Some(9));
    }

    #[test]
    fn a_promotion_is_a_letter_or_a_symbol() {
        assert_eq!(piece(0x67 | 0x80), Some(Role::Queen));
        assert_eq!(piece(0x7c), Some(Role::Bishop));
        assert_eq!(german_piece(0x5e), Some(Role::Queen));
        assert_eq!(german_piece(0x7c), None);
        assert_eq!(piece_symbol(0x7c), Some(Role::Knight));
        assert_eq!(piece(0), None);
    }

    #[test]
    fn four_commons_hold_a_digit() {
        // `L`: the segments d, e and f are on the first line.
        assert_eq!(
            on_four_commons(|common, line| line == 0 && common != 1),
            0x38
        );
    }
}
