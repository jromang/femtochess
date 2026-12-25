//! Where two frames differ: the install's screen with its progress bar empty and full.

use std::ops::Range;

/// A box of a frame, in the order of its memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Area {
    pub columns: Range<u32>,
    pub rows: Range<u32>,
}

/// The smallest box out of which two frames of `width` columns (one at least) are the same; `None`
/// when they are the same everywhere.
#[inline]
pub fn difference<P: PartialEq>(a: &[P], b: &[P], width: u32) -> Option<Area> {
    let width = width as usize;
    let (mut x0, mut x1, mut y0, mut y1) = (usize::MAX, 0, usize::MAX, 0);
    for (i, (p, q)) in a.iter().zip(b).enumerate() {
        if p != q {
            let (x, y) = (i % width, i / width);
            x0 = x0.min(x);
            x1 = x1.max(x + 1);
            y0 = y0.min(y);
            y1 = y1.max(y + 1);
        }
    }
    (x1 > 0).then_some(Area {
        columns: x0 as u32..x1 as u32,
        rows: y0 as u32..y1 as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: u32 = 8;

    /// A black frame of 8 × 6 with the given pixels lit.
    fn frame(lit: &[(usize, usize)]) -> Vec<u16> {
        let mut frame = vec![0; 48];
        for (x, y) in lit {
            frame[y * 8 + x] = 0xffff;
        }
        frame
    }

    #[test]
    fn frames_that_are_the_same_have_no_difference() {
        assert_eq!(difference(&frame(&[]), &frame(&[]), WIDTH), None);
        assert_eq!(difference::<u16>(&[], &[], WIDTH), None);
    }

    #[test]
    fn one_pixel_is_a_box_of_one() {
        for (x, y) in [(0, 0), (7, 0), (0, 5), (7, 5), (3, 2)] {
            let area = difference(&frame(&[]), &frame(&[(x, y)]), WIDTH);
            let (x, y) = (x as u32, y as u32);
            let expected = Area {
                columns: x..x + 1,
                rows: y..y + 1,
            };
            assert_eq!(area, Some(expected));
        }
    }

    #[test]
    fn the_box_holds_every_pixel_that_differs() {
        // The lowest column and the lowest row come from different pixels.
        let area = difference(&frame(&[(5, 1), (2, 3)]), &frame(&[(4, 4)]), WIDTH);
        let expected = Area {
            columns: 2..6,
            rows: 1..5,
        };
        assert_eq!(area, Some(expected));
    }

    #[test]
    fn only_what_both_frames_have_is_compared() {
        let short = &frame(&[])[..8];
        assert_eq!(difference(short, &frame(&[(0, 1)]), WIDTH), None);
    }
}
