//! Self-attention with its products in int8.

use super::{Activations, Lanes, PackedI8, Sums, dequantize};

/// Scratch for [`attention`].
#[derive(Clone, Debug, Default)]
pub struct AttentionScratch {
    q: Activations,
    k: PackedI8,
    p: Activations,
    v: PackedI8,
    scores: Vec<f32>,
    sums: Vec<Sums>,
}

impl AttentionScratch {
    /// Room for `tokens` tokens and heads of `head_dim`.
    pub fn new(tokens: usize, head_dim: usize) -> AttentionScratch {
        AttentionScratch {
            q: Activations::with_capacity(tokens, head_dim),
            k: PackedI8::with_capacity(tokens, head_dim),
            p: Activations::with_capacity(tokens, tokens),
            v: PackedI8::with_capacity(head_dim, tokens),
            scores: vec![0.0; tokens * tokens],
            sums: vec![Sums::default(); tokens],
        }
    }

    /// Bytes reserved.
    pub fn bytes(&self) -> usize {
        self.q.bytes()
            + self.p.bytes()
            + self.k.panels.capacity() * std::mem::size_of::<Lanes>()
            + self.v.panels.capacity() * std::mem::size_of::<Lanes>()
            + (self.k.scales.capacity() + self.v.scales.capacity() + self.scores.capacity())
                * std::mem::size_of::<f32>()
            + self.sums.capacity() * std::mem::size_of::<Sums>()
    }
}

/// [`crate::attention`] with its two products in int8: per head, the scores `q · kᵀ` from `q`
/// and `k` quantized per token, then after the softmax (in `f32`, with the bias) the
/// probabilities quantized per query row times `v` quantized per channel (each of the head's
/// values over the tokens, the product's outputs).
#[expect(clippy::too_many_arguments, reason = "a matrix type comes with #302")]
pub fn attention(
    q: &[f32],
    k: &[f32],
    v: &[f32],
    bias: &[f32],
    heads: usize,
    tokens: usize,
    scratch: &mut AttentionScratch,
    out: &mut [f32],
) {
    let dim = q.len() / tokens;
    let head_dim = dim / heads;
    let scale = 1.0 / (head_dim as f32).sqrt();
    let s = scratch;
    for h in 0..heads {
        let first = h * head_dim;
        s.q.quantize(q, tokens, head_dim, dim, first);
        s.k.quantize_into(tokens, head_dim, |j, d| k[j * dim + first + d]);
        let (scores, kq, qq) = (&mut s.scores, &s.k, &s.q);
        let bias = &bias[h * tokens * tokens..][..tokens * tokens];
        kq.for_each_sum(qq, &mut s.sums, |i, j, sum| {
            scores[i * tokens + j] =
                dequantize(sum, kq.scales[j], qq.scales[i], 0.0) * scale + bias[i * tokens + j];
        });
        for row in scores.chunks_exact_mut(tokens) {
            crate::softmax(row);
        }
        s.p.quantize(scores, tokens, tokens, tokens, 0);
        s.v.quantize_into(head_dim, tokens, |d, j| v[j * dim + first + d]);
        let (vq, pq) = (&s.v, &s.p);
        vq.for_each_sum(pq, &mut s.sums, |i, d, sum| {
            out[i * dim + first + d] = dequantize(sum, vq.scales[d], pq.scales[i], 0.0);
        });
    }
}
