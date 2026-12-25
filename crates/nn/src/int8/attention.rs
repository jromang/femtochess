//! Self-attention with its products in int8.

use super::{Activations, Kernels, Lanes, PackedI8, Sums, dequantize};
use crate::{Attention, Matrix};

/// Scratch for [`attention()`].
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

/// [`crate::attention()`] with its two products in int8: per head, the scores `q · kᵀ` from `q`
/// and `k` quantized per token, then after the softmax (in `f32`, with the bias) the
/// probabilities quantized per query row times `v` quantized per channel (each of the head's
/// values over the tokens, the product's outputs).
///
/// # Panics
///
/// If the shapes do not fit together, or `scratch` was not made for them.
pub fn attention(
    kernels: &Kernels,
    input: &Attention,
    scratch: &mut AttentionScratch,
    out: &mut [f32],
) {
    input.check(out.len());
    let (tokens, dim, head_dim) = (input.tokens(), input.dim(), input.head_dim());
    let s = scratch;
    assert!(
        s.scores.len() == tokens * tokens,
        "scratch of {} scores for {tokens} tokens",
        s.scores.len()
    );
    let scale = 1.0 / (head_dim as f32).sqrt();
    for h in 0..input.heads {
        let head = input.head(h);
        s.q.quantize(kernels, head.q);
        s.k.quantize_into(tokens, head_dim, |j, d| head.k.at(j, d));
        let (scores, kq, qq) = (&mut s.scores, &s.k, &s.q);
        kq.for_each_sum(kernels, qq, &mut s.sums, |i, j, sum| {
            scores[i * tokens + j] = dequantize(sum, kq.scales[j], qq.scales[i], 0.0) * scale
                + head.bias[i * tokens + j];
        });
        for row in scores.chunks_exact_mut(tokens) {
            crate::softmax(row);
        }
        s.p.quantize(kernels, Matrix::new(scores, tokens));
        s.v.quantize_into(head_dim, tokens, |d, j| head.v.at(j, d));
        let (vq, pq, first) = (&s.v, &s.p, h * head_dim);
        vq.for_each_sum(kernels, pq, &mut s.sums, |i, d, sum| {
            out[i * dim + first + d] = dequantize(sum, vq.scales[d], pq.scales[i], 0.0);
        });
    }
}
