//! Neural network layers in plain f32, the same code on the PC and on the board, and their int8
//! matrix products as the board's PIE computes them ([`int8`]).
//!
//! Tensors are row-major slices; a matrix of `rows × cols` is `rows` contiguous rows. Weights
//! keep PyTorch's layouts (a `Linear` weight is `out × in`). Functions write into buffers the
//! caller owns: nothing allocates, so a forward pass can run from preallocated memory.

pub mod int8;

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

/// Fused multiply-add where the target has it (`fmadd.s` on the board's RISC-V cores); a plain
/// multiply and add elsewhere, since a software `fma` would be slower than both.
#[inline(always)]
fn fma(a: f32, b: f32, c: f32) -> f32 {
    #[cfg(any(target_feature = "fma", target_arch = "riscv32"))]
    {
        a.mul_add(b, c)
    }
    #[cfg(not(any(target_feature = "fma", target_arch = "riscv32")))]
    {
        a * b + c
    }
}

/// Outputs per panel: 6 on the board (4 × 6 accumulators fit its 32 scalar float registers),
/// 8 elsewhere (a SIMD register's worth on the PC).
#[cfg(target_arch = "riscv32")]
pub const PANEL: usize = 6;
#[cfg(not(target_arch = "riscv32"))]
pub const PANEL: usize = 8;

/// A fully connected layer packed for this target.
pub type Packed = PackedWith<PANEL>;

/// A fully connected layer with its weights packed for a blocked matrix product.
///
/// The board's cores have no floating-point SIMD and one multiply-add per cycle at best, with
/// a latency of several cycles: the product must keep many independent accumulators in
/// registers and read each weight once for all the rows. The weights are stored in panels of
/// `NR` outputs, input-major, and a 4 × `NR` micro-kernel runs over all the rows for each
/// panel.
#[derive(Clone)]
pub struct PackedWith<const NR: usize> {
    out: usize,
    inputs: usize,
    panels: Vec<f32>,
    bias: Option<Vec<f32>>,
}

impl<const NR: usize> std::fmt::Debug for PackedWith<NR> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Packed")
            .field("out", &self.out)
            .field("inputs", &self.inputs)
            .finish_non_exhaustive()
    }
}

impl<const NR: usize> PackedWith<NR> {
    /// Outputs per panel.
    pub const NR: usize = NR;
    /// Rows per micro-kernel call.
    pub const MR: usize = 4;

    /// Packs a weight matrix of `out × inputs` (PyTorch's layout), with an optional bias.
    pub fn new(weights: &[f32], out: usize, bias: Option<Vec<f32>>) -> PackedWith<NR> {
        let inputs = weights.len() / out;
        debug_assert_eq!(weights.len(), out * inputs);
        PackedWith::pack(out, inputs, bias, |i| weights[i])
    }

    /// Packs a weight matrix stored as little-endian `f32` bytes (a weights file's layout),
    /// with no copy of it in between: loading needs only the file's bytes for one tensor.
    pub fn from_le_bytes(bytes: &[u8], out: usize, bias: Option<Vec<f32>>) -> PackedWith<NR> {
        let floats = bytes.as_chunks::<4>().0;
        let inputs = floats.len() / out;
        debug_assert_eq!(floats.len(), out * inputs);
        PackedWith::pack(out, inputs, bias, |i| f32::from_le_bytes(floats[i]))
    }

    /// `weight(o * inputs + k)` is the weight from input `k` to output `o`.
    fn pack(
        out: usize,
        inputs: usize,
        bias: Option<Vec<f32>>,
        weight: impl Fn(usize) -> f32,
    ) -> PackedWith<NR> {
        let n_panels = out.div_ceil(Self::NR);
        let mut panels = vec![0.0; n_panels * inputs * Self::NR];
        for o in 0..out {
            let (p, c) = (o / Self::NR, o % Self::NR);
            let panel = &mut panels[p * inputs * Self::NR..][..inputs * Self::NR];
            for k in 0..inputs {
                panel[k * Self::NR + c] = weight(o * inputs + k);
            }
        }
        PackedWith {
            out,
            inputs,
            panels,
            bias,
        }
    }

    pub fn out(&self) -> usize {
        self.out
    }

    pub fn inputs(&self) -> usize {
        self.inputs
    }

    /// The weight from input `k` to output `o`.
    pub fn weight(&self, o: usize, k: usize) -> f32 {
        self.panels[(o / Self::NR) * self.inputs * Self::NR + k * Self::NR + o % Self::NR]
    }

    pub fn bias(&self) -> Option<&[f32]> {
        self.bias.as_deref()
    }

    /// Bytes taken (panels padded to a whole number of outputs, and the bias).
    pub fn bytes(&self) -> usize {
        (self.panels.len() + self.bias.as_ref().map_or(0, Vec::len)) * std::mem::size_of::<f32>()
    }

    /// Bytes the same layer takes in panels of `panel` outputs (another target's).
    pub fn bytes_with_panel(&self, panel: usize) -> usize {
        let padded = self.out.div_ceil(panel) * panel;
        (padded * self.inputs + self.bias.as_ref().map_or(0, Vec::len)) * std::mem::size_of::<f32>()
    }

    /// `y = x · wᵀ + b`, for `x` of `rows × inputs` and `y` of `rows × out`.
    pub fn apply(&self, x: &[f32], y: &mut [f32]) {
        let rows = x.len() / self.inputs;
        debug_assert_eq!(y.len(), rows * self.out);
        for (p, panel) in self.panels.chunks_exact(self.inputs * Self::NR).enumerate() {
            let first = p * Self::NR;
            let width = Self::NR.min(self.out - first);
            let mut row = 0;
            while row < rows {
                match rows - row {
                    1 => self.block::<1>(x, panel, row, first, width, y),
                    2 => self.block::<2>(x, panel, row, first, width, y),
                    3 => self.block::<3>(x, panel, row, first, width, y),
                    _ => self.block::<4>(x, panel, row, first, width, y),
                }
                row += Self::MR.min(rows - row);
            }
        }
    }

    /// `R` rows by one panel: `R × NR` accumulators, one pass over the inputs.
    #[inline(always)]
    fn block<const R: usize>(
        &self,
        x: &[f32],
        panel: &[f32],
        row: usize,
        first: usize,
        width: usize,
        y: &mut [f32],
    ) {
        let k = self.inputs;
        let rows: [&[f32]; R] = std::array::from_fn(|r| &x[(row + r) * k..][..k]);
        let mut acc = [[0.0f32; NR]; R];
        for (i, w) in panel.as_chunks::<NR>().0.iter().enumerate() {
            for r in 0..R {
                let xv = rows[r][i];
                for c in 0..Self::NR {
                    acc[r][c] = fma(xv, w[c], acc[r][c]);
                }
            }
        }
        for (r, sums) in acc.iter().enumerate() {
            let out = &mut y[(row + r) * self.out + first..][..width];
            for (c, o) in out.iter_mut().enumerate() {
                *o = sums[c] + self.bias.as_ref().map_or(0.0, |b| b[first + c]);
            }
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
#[expect(clippy::too_many_arguments, reason = "a matrix type comes with #302")]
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

    #[test]
    fn the_packed_product_matches_the_plain_one() {
        // Sizes with remainders on both the rows (not a multiple of 4) and the outputs (of 6).
        for (rows, inputs, out) in [(64, 352, 256), (1, 64, 512), (7, 33, 13), (3, 5, 1)] {
            let mut seed = 0x1234_5678u32;
            let mut random = || {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed as f32 / u32::MAX as f32 - 0.5
            };
            let x: Vec<f32> = (0..rows * inputs).map(|_| random()).collect();
            let w: Vec<f32> = (0..out * inputs).map(|_| random()).collect();
            let b: Vec<f32> = (0..out).map(|_| random()).collect();
            let mut plain = vec![0.0; rows * out];
            let mut packed = vec![0.0; rows * out];
            linear(&x, &w, Some(&b), out, &mut plain);
            let bytes: Vec<u8> = w.iter().flat_map(|v| v.to_le_bytes()).collect();
            let from_bytes = PackedWith::<6>::from_le_bytes(&bytes, out, None);
            assert_eq!(
                from_bytes.panels,
                PackedWith::<6>::new(&w, out, None).panels
            );
            assert_eq!(from_bytes.weight(out - 1, inputs - 1), w[out * inputs - 1]);
            assert_eq!(
                from_bytes.weight(out / 2, 1 % inputs),
                w[out / 2 * inputs + 1 % inputs]
            );
            // Both panel widths: the board's (6) and the PC's (8).
            for packed_layer in [
                |w: &[f32], out, b, x: &[f32], y: &mut [f32]| {
                    PackedWith::<6>::new(w, out, b).apply(x, y);
                },
                |w: &[f32], out, b, x: &[f32], y: &mut [f32]| {
                    PackedWith::<8>::new(w, out, b).apply(x, y);
                },
            ] {
                packed_layer(&w, out, Some(b.clone()), &x, &mut packed);
                let worst = plain
                    .iter()
                    .zip(&packed)
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0, f32::max);
                assert!(worst < 1e-4, "{rows}×{inputs}→{out}: {worst}");
            }
        }
    }
}
