//! Multi-head self-attention.

use crate::{Matrix, softmax, sum_of_products};

/// What an attention computes from, in f32 ([`attention()`]) or in int8
/// ([`crate::int8::attention()`]): every token's query, key and value, a row a token, each row the
/// heads' values one head after the other; and the additive bias.
#[derive(Clone, Copy, Debug)]
pub struct Attention<'a> {
    pub q: Matrix<'a>,
    pub k: Matrix<'a>,
    pub v: Matrix<'a>,
    /// `heads × tokens × tokens`: query rows, key columns.
    pub bias: &'a [f32],
    pub heads: usize,
}

/// One head's part of an [`Attention`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Head<'a> {
    pub(crate) q: Matrix<'a>,
    pub(crate) k: Matrix<'a>,
    pub(crate) v: Matrix<'a>,
    /// `tokens × tokens`.
    pub(crate) bias: &'a [f32],
}

impl<'a> Attention<'a> {
    pub(crate) fn tokens(&self) -> usize {
        self.q.rows()
    }

    /// The width of a token's row, in the queries and in the output.
    pub(crate) fn dim(&self) -> usize {
        self.q.cols()
    }

    pub(crate) fn head_dim(&self) -> usize {
        self.dim() / self.heads
    }

    /// Panics if the shapes do not fit together, `out` the length of the output.
    pub(crate) fn check(&self, out: usize) {
        let (tokens, dim) = (self.tokens(), self.dim());
        for (name, m) in [("keys", self.k), ("values", self.v)] {
            assert!(
                m.rows() == tokens && m.cols() == dim,
                "{} × {} {name} for {tokens} × {dim} queries",
                m.rows(),
                m.cols()
            );
        }
        assert!(
            self.heads > 0 && dim.is_multiple_of(self.heads),
            "{dim} values a token for {} heads",
            self.heads
        );
        assert!(
            self.bias.len() == self.heads * tokens * tokens,
            "{} biases for {} heads of {tokens} tokens",
            self.bias.len(),
            self.heads
        );
        assert!(
            out == tokens * dim,
            "an output of {out} for {tokens} tokens of {dim}"
        );
    }

    pub(crate) fn head(&self, h: usize) -> Head<'a> {
        let (tokens, head_dim) = (self.tokens(), self.head_dim());
        let of = |m: Matrix<'a>| m.columns(h * head_dim, head_dim);
        Head {
            q: of(self.q),
            k: of(self.k),
            v: of(self.v),
            bias: &self.bias[h * tokens * tokens..][..tokens * tokens],
        }
    }
}

/// Multi-head self-attention with an additive bias per head: the concatenated heads go to `out`
/// (`tokens × dim`, as the queries); `scores` is scratch of `tokens` floats.
///
/// # Panics
///
/// If the shapes do not fit together.
pub fn attention(input: &Attention, scores: &mut [f32], out: &mut [f32]) {
    input.check(out.len());
    let (tokens, dim, head_dim) = (input.tokens(), input.dim(), input.head_dim());
    assert_eq!(scores.len(), tokens, "the scratch of an attention");
    let scale = 1.0 / (head_dim as f32).sqrt();
    out.fill(0.0);
    for h in 0..input.heads {
        let head = input.head(h);
        for i in 0..tokens {
            let qi = head.q.row(i);
            let bias = &head.bias[i * tokens..][..tokens];
            for (j, (s, b)) in scores.iter_mut().zip(bias).enumerate() {
                *s = sum_of_products(qi, head.k.row(j)) * scale + b;
            }
            softmax(scores);
            let oi = &mut out[i * dim + h * head_dim..][..head_dim];
            for (j, &p) in scores.iter().enumerate() {
                for (o, vv) in oi.iter_mut().zip(head.v.row(j)) {
                    *o += p * vv;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attention_with_a_strong_bias_copies_the_chosen_value() {
        // 2 tokens, 1 head of 2: token 0 attends only to token 1 because of the bias.
        let input = Attention {
            q: Matrix::new(&[1.0, 0.0, 1.0, 0.0], 2),
            k: Matrix::new(&[1.0, 0.0, 1.0, 0.0], 2),
            v: Matrix::new(&[1.0, 2.0, 3.0, 4.0], 2),
            bias: &[-1e9, 0.0, 0.0, 0.0],
            heads: 1,
        };
        let mut out = [0.0; 4];
        attention(&input, &mut [0.0; 2], &mut out);
        let close = |a: &[f32], b: [f32; 2]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5);
        assert!(close(&out[..2], [3.0, 4.0]));
        assert!(close(&out[2..], [2.0, 3.0]));
    }
}
