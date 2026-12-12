//! Neural network layers in plain f32, the same code on the PC and on the board.
//!
//! Tensors are row-major slices; a matrix of `rows × cols` is `rows` contiguous rows. Weights
//! keep PyTorch's layouts (a `Linear` weight is `out × in`). Functions write into buffers the
//! caller owns: nothing allocates, so a forward pass can run from preallocated memory.
//! Hot kernels can later get SIMD or int8 versions behind the same signatures.

/// `a · b` with several accumulators (vectorises well and keeps rounding close to BLAS).
#[inline]
pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    debug_assert_eq!(a.len(), b.len());
    let (a8, a_rest) = a.as_chunks::<8>();
    let (b8, b_rest) = b.as_chunks::<8>();
    let mut acc = [0.0f32; 8];
    for (ca, cb) in a8.iter().zip(b8) {
        for ((s, x), y) in acc.iter_mut().zip(ca).zip(cb) {
            *s += x * y;
        }
    }
    let mut sum = (acc[0] + acc[4]) + (acc[1] + acc[5]) + (acc[2] + acc[6]) + (acc[3] + acc[7]);
    for (x, y) in a_rest.iter().zip(b_rest) {
        sum += x * y;
    }
    sum
}

/// A fully connected layer: `y = x · wᵀ + b`, for `x` of `rows × w_in` and `w` of `out × w_in`.
pub fn linear(x: &[f32], w: &[f32], b: Option<&[f32]>, out: usize, y: &mut [f32]) {
    let w_in = w.len() / out;
    debug_assert_eq!(w.len(), out * w_in);
    debug_assert_eq!(x.len() % w_in, 0);
    for (x_row, y_row) in x.chunks_exact(w_in).zip(y.chunks_exact_mut(out)) {
        for (o, (y_o, w_row)) in y_row.iter_mut().zip(w.chunks_exact(w_in)).enumerate() {
            *y_o = dot(x_row, w_row) + b.map_or(0.0, |b| b[o]);
        }
    }
}

/// RMS normalisation of each row of `x`, in place. `eps` as in PyTorch (`RMSNorm(eps=None)`
/// uses `f32::EPSILON`).
pub fn rms_norm(x: &mut [f32], weight: &[f32], eps: f32) {
    let dim = weight.len();
    for row in x.chunks_exact_mut(dim) {
        let mean_square = row.iter().map(|v| v * v).sum::<f32>() / dim as f32;
        let scale = 1.0 / (mean_square + eps).sqrt();
        for (v, w) in row.iter_mut().zip(weight) {
            *v = *v * scale * w;
        }
    }
}

/// Layer normalisation of each row of `x`, in place (biased variance, as PyTorch).
pub fn layer_norm(x: &mut [f32], weight: &[f32], bias: &[f32], eps: f32) {
    let dim = weight.len();
    for row in x.chunks_exact_mut(dim) {
        let mean = row.iter().sum::<f32>() / dim as f32;
        let var = row.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / dim as f32;
        let scale = 1.0 / (var + eps).sqrt();
        for ((v, w), b) in row.iter_mut().zip(weight).zip(bias) {
            *v = (*v - mean) * scale * w + b;
        }
    }
}

/// Exact GELU (`erf` form, PyTorch's default), in place.
pub fn gelu(x: &mut [f32]) {
    for v in x {
        *v = 0.5 * *v * (1.0 + libm::erff(*v * std::f32::consts::FRAC_1_SQRT_2));
    }
}

/// ReLU, in place.
pub fn relu(x: &mut [f32]) {
    for v in x {
        *v = v.max(0.0);
    }
}

/// Softmax of a vector, in place.
pub fn softmax(x: &mut [f32]) {
    let max = x.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut sum = 0.0;
    for v in x.iter_mut() {
        *v = (*v - max).exp();
        sum += *v;
    }
    for v in x.iter_mut() {
        *v /= sum;
    }
}

/// `x[i] += y[i]`.
pub fn add_assign(x: &mut [f32], y: &[f32]) {
    for (a, b) in x.iter_mut().zip(y) {
        *a += b;
    }
}

/// Mean of the rows of `x` (`rows × dim`) into `out` (`dim`).
pub fn mean_rows(x: &[f32], out: &mut [f32]) {
    let dim = out.len();
    out.fill(0.0);
    let rows = x.len() / dim;
    for row in x.chunks_exact(dim) {
        add_assign(out, row);
    }
    for v in out.iter_mut() {
        *v /= rows as f32;
    }
}

/// Multi-head self-attention over `tokens` rows, with an additive bias per head.
///
/// `q`, `k`, `v` are `tokens × (heads · head_dim)`; `bias` is `heads × tokens × tokens`
/// (query rows, key columns); `scores` is scratch of `tokens` floats; the concatenated heads go
/// to `out` (`tokens × (heads · head_dim)`).
#[allow(clippy::too_many_arguments)]
pub fn attention(
    q: &[f32],
    k: &[f32],
    v: &[f32],
    bias: &[f32],
    heads: usize,
    tokens: usize,
    scores: &mut [f32],
    out: &mut [f32],
) {
    let dim = q.len() / tokens;
    let head_dim = dim / heads;
    let scale = 1.0 / (head_dim as f32).sqrt();
    out.fill(0.0);
    for h in 0..heads {
        let cols = h * head_dim..(h + 1) * head_dim;
        for i in 0..tokens {
            let qi = &q[i * dim..][cols.clone()];
            let bias_row = &bias[(h * tokens + i) * tokens..][..tokens];
            for (j, s) in scores[..tokens].iter_mut().enumerate() {
                *s = dot(qi, &k[j * dim..][cols.clone()]) * scale + bias_row[j];
            }
            softmax(&mut scores[..tokens]);
            let oi = &mut out[i * dim..][cols.clone()];
            for (j, &p) in scores[..tokens].iter().enumerate() {
                for (o, vv) in oi.iter_mut().zip(&v[j * dim..][cols.clone()]) {
                    *o += p * vv;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: &[f32], b: &[f32]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    #[test]
    fn linear_matches_a_hand_computation() {
        let x = [1.0, 2.0, 3.0, 4.0]; // 2 rows of 2
        let w = [1.0, 0.0, 0.5, -1.0, 2.0, 2.0]; // 3 outputs of 2 inputs
        let b = [0.0, 1.0, -1.0];
        let mut y = [0.0; 6];
        linear(&x, &w, Some(&b), 3, &mut y);
        assert!(close(&y, &[1.0, -0.5, 5.0, 3.0, -1.5, 13.0]));
    }

    #[test]
    fn norms_and_activations() {
        let mut x = [1.0, 2.0, 3.0, 4.0];
        layer_norm(&mut x, &[1.0; 4], &[0.0; 4], 1e-5);
        let expected = [-1.341_635, -0.447_212, 0.447_212, 1.341_635];
        assert!(x.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-4));
        let mut r = [3.0, 4.0];
        rms_norm(&mut r, &[1.0, 2.0], f32::EPSILON);
        let rms = (12.5f32).sqrt();
        assert!(close(&r, &[3.0 / rms, 8.0 / rms]));
        let mut g = [0.0, 1.0, -1.0];
        gelu(&mut g);
        assert!(close(&g, &[0.0, 0.841_344_7, -0.158_655_3]));
        let mut s = [1.0, 1.0, 1.0, 1.0];
        softmax(&mut s);
        assert!(close(&s, &[0.25; 4]));
    }

    #[test]
    fn attention_with_a_strong_bias_copies_the_chosen_value() {
        // 2 tokens, 1 head of 2: token 0 attends only to token 1 because of the bias.
        let q = [1.0, 0.0, 1.0, 0.0];
        let k = [1.0, 0.0, 1.0, 0.0];
        let v = [1.0, 2.0, 3.0, 4.0];
        let bias = [-1e9, 0.0, 0.0, 0.0];
        let mut scores = [0.0; 2];
        let mut out = [0.0; 4];
        attention(&q, &k, &v, &bias, 1, 2, &mut scores, &mut out);
        assert!(close(&out[..2], &[3.0, 4.0]));
        assert!(close(&out[2..], &[2.0, 3.0]));
    }
}
