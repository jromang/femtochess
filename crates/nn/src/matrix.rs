//! A matrix in a caller's buffer, its shape checked once, when the view is made.

/// Rows of `cols` values, one every `stride` values of a buffer: a whole matrix
/// ([`Matrix::new`]), or some of its columns ([`Matrix::columns`]).
#[derive(Clone, Copy, Debug)]
pub struct Matrix<'a> {
    data: &'a [f32],
    rows: usize,
    cols: usize,
    stride: usize,
}

impl<'a> Matrix<'a> {
    /// `data` as rows of `cols` values, back to back.
    ///
    /// # Panics
    ///
    /// If `data` is not a whole number of rows.
    pub fn new(data: &'a [f32], cols: usize) -> Matrix<'a> {
        Matrix {
            data,
            rows: whole_rows(data.len(), cols),
            cols,
            stride: cols,
        }
    }

    /// The `cols` columns from `first`.
    ///
    /// # Panics
    ///
    /// If the matrix does not have them.
    #[must_use]
    pub fn columns(self, first: usize, cols: usize) -> Matrix<'a> {
        assert!(
            first
                .checked_add(cols)
                .is_some_and(|end| 0 < cols && end <= self.cols),
            "{cols} columns from {first} in rows of {}",
            self.cols
        );
        Matrix {
            data: self.data.get(first..).unwrap_or_default(),
            cols,
            ..self
        }
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn row(&self, r: usize) -> &'a [f32] {
        &self.data[r * self.stride..][..self.cols]
    }

    /// The value at row `r` and column `c`, which the caller's loops keep within the shape.
    #[inline(always)]
    pub(crate) fn at(&self, r: usize, c: usize) -> f32 {
        self.data[r * self.stride + c]
    }
}

/// How many rows of `cols` values `len` values make.
///
/// # Panics
///
/// If they are not a whole number of rows.
pub(crate) fn whole_rows(len: usize, cols: usize) -> usize {
    assert!(
        cols > 0 && len.is_multiple_of(cols),
        "{len} values are not whole rows of {cols}"
    );
    len / cols
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_are_a_part_of_each_row() {
        let data = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0];
        let whole = Matrix::new(&data, 4);
        assert_eq!((whole.rows(), whole.cols()), (2, 4));
        assert_eq!(whole.row(1), [4.0, 5.0, 6.0, 7.0]);
        let last = whole.columns(1, 3).columns(1, 2);
        assert_eq!((last.rows(), last.cols()), (2, 2));
        assert_eq!((last.row(0), last.row(1)), (&data[2..4], &data[6..]));
        assert_eq!(last.at(1, 0), 6.0);
        assert_eq!(Matrix::new(&[], 4).columns(1, 3).rows(), 0);
    }
}
