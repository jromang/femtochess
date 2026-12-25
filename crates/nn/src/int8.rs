//! Int8 matrix products, computed as the ESP32-P4's PIE computes them (#155).
//!
//! The P4's cores have no floating-point SIMD and no half precision; their PIE extension
//! (`Xespv2p2`, ESP32-P4 Technical Reference Manual v1.0, chapter 4) multiplies integers only.
//! This module is the pure-Rust reference of the int8 path: what the board's PIE kernel must
//! compute bit for bit, and the PC's way of computing it.
//!
//! # The PIE, as this scheme uses it
//!
//! - Eight 128-bit registers `q0`–`q7`, each 16 × int8.
//! - `QACC`: the accumulator of the 16-lane multiply-accumulates, two 256-bit halves, each eight
//!   32-bit lanes for int8 operands: lane `c` is `QACC_L[32c+31:32c]` for `c` < 8 and
//!   `QACC_H[32(c−8)+31:32(c−8)]` for `c` ≥ 8.
//! - `esp.zero.qacc`: all 16 lanes to 0.
//! - `esp.vsmulas.s8.qacc[.ld.incp] qx, qy, sel16`: lane `c` += `qx[c]` × `qy[sel16]` (signed
//!   8 × 8 bits), saturated to a signed 32-bit integer at each step; `.ld.incp` also loads the
//!   next 16 bytes into a register and adds 16 to the address. `esp.vmulas.s8.qacc` with a
//!   broadcast load (`esp.vldbc.8.ip`) computes the same lanes (ESP-DL's int8 matrix product).
//! - `esp.vld.128.ip`: loads 16 bytes. The PIE clears the address's low four bits (the CFG
//!   register's `mis_ld` is 0 at reset): weights and activations are 16-byte aligned ([`Lanes`]).
//! - `esp.st.qacc.l.l.128.ip`, `.l.h`, `.h.l`, `.h.h`: store lanes 0–3, 4–7, 8–11 and 12–15 as
//!   little-endian `i32`, in that order 64 bytes: the 16 sums of a row, 16-byte aligned too
//!   ([`Sums`]).
//! - `esp.lp.setup`: zero-overhead loops.
//!
//! The PIE's own requantization (`esp.srcmb.s8.qacc`, `esp.srcmb.s8.q.qacc`: an arithmetic right
//! shift per lane with a rounding mode, then saturation to int8) only scales by powers of two.
//! This scheme does not use it: it scales by any `f32`, on the core's FPU, where the values
//! already go through the network's other operations (normalisation, GELU, softmax, residuals).
//!
//! # The arithmetic
//!
//! - **Weights:** int8 in −127…127, symmetric, one `f32` scale per output (row of a `Linear`
//!   weight): `scale = absmax / 127`, the weight `quantize(w, 127 / absmax)`.
//! - **Activations:** int8 in −127…127, symmetric, one `f32` scale per row (a token), computed
//!   from the row itself at each product (dynamic): no calibration, and a token's large values
//!   never crush another token's small ones. The scalar core makes the row's int8 values anyway,
//!   so its largest magnitude costs one pass more over the row.
//! - **Rounding:** [`quantize`]: `t = min(max(v · inverse, −127), 127)` (IEEE `maxNum`/`minNum`:
//!   a NaN gives −127), then `t + 1.5 · 2²³` in IEEE 754 single precision, which rounds `t` to an
//!   integer, ties to even, in the low bits of its significand: the value is the low byte of its
//!   bits, as `i8`. On the board: `fmul.s`, `fmax.s`, `fmin.s`, `fadd.s`, `fmv.x.w`, `sb`.
//! - **Accumulation:** the PIE's: 32-bit lanes, products added in increasing input order, each
//!   sum saturated to the `i32` range. A product is at most 2¹⁴ in magnitude (128 × 128), so a
//!   sum from 0 of fewer than 131 072 products never reaches the saturation: the sums are exact
//!   and their order does not matter. [`PackedI8::panel_product`] still saturates as the PIE
//!   would, step by step, beyond that bound.
//! - **Dequantization:** `y = (float(sum) · weight_scale) · row_scale + bias`, in that order, in
//!   `f32` (round to nearest even, no fused multiply-add): on the board, on its FPU, the same as
//!   here (the products' dequantization in a kernel of its own, the attention's and the policy's
//!   in this module's Rust).
//!
//! # The board's kernels
//!
//! The panel product: one call per panel of 16 outputs ([`PackedI8::panel_product`]), for all
//! the rows, so that the panel (`inputs` × 16 bytes, 4 KB for 256 inputs) stays in the data cache
//! while every row reads it, and the weights are read from the PSRAM once per pass:
//!
//! ```text
//! for each row r:
//!     esp.zero.qacc
//!     for each block b of 16 inputs:
//!         q_x ← esp.vld.128.ip   x[r][16b .. 16b+16]
//!         for j in 0..16:        esp.vsmulas.s8.qacc.ld.incp q_w', w, q_w, q_x, j
//!                                (q_w: the panel's row 16b+j, q_w' loaded with row 16b+j+2)
//!     esp.st.qacc.{l.l, l.h, h.l, h.h}.128.ip → sums[r][0..16]
//! ```
//!
//! 16 multiply-accumulates per instruction; per row and panel, `inputs` multiply-accumulate
//! instructions, `inputs` / 16 loads of the row and some 16 instructions more (the zeroing, the
//! first loads, the loop, the four stores). Its output, `rows` × 16 `i32`, must equal
//! [`panel_reference`]'s bit for bit. The board's (`boards/corep4x`,
//! `components/femtochess_pie/int8_panel.S`) is this, with its hardware loops.
//!
//! Around it, on the core's FPU (the PIE has no floating point), a row's quantization
//! ([`quantize_row_reference`], for [`Activations::quantize`]) and a panel's dequantization
//! ([`dequantize_reference`], for [`PackedI8::apply`]): the board writes them in assembly too, the
//! same operations in the same order, a few values at a time.
//!
//! A board hands its kernels to this module at start-up ([`install`], a [`Kernels`]); every
//! product then runs them. Without them, the pure-Rust kernels run ([`Kernels::REFERENCE`]): on
//! the PC, in the simulator, and on the board until it installs its own. The board's kernels are
//! reached through this hook only, so that the `unsafe` of their foreign calls stays in the
//! board's crate.

use std::sync::{PoisonError, RwLock};

/// Values per PIE register: 16 × int8.
pub const LANES: usize = 16;

/// The largest magnitude of a quantized value (the range is symmetric: −128 is never made).
pub const QMAX: f32 = 127.0;

/// 1.5 × 2²³: for |v| < 2²², the bits of `v + ROUND` are those of `ROUND` plus `v` rounded to an
/// integer, ties to even (their low byte: that integer as `i8` for |v| ≤ 127).
const ROUND: f32 = 12_582_912.0;

/// Sixteen int8 values, 16-byte aligned: one of the PIE's 128-bit registers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C, align(16))]
pub struct Lanes(pub [i8; LANES]);

/// The 16 sums of a row by a panel (lane `c`: the panel's output `c`), 16-byte aligned: the
/// 64 bytes the PIE's `esp.st.qacc.*` store.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C, align(16))]
pub struct Sums(pub [i32; LANES]);

/// A panel product, [`PackedI8::panel_product`]'s contract on its operands: `x` holds
/// `sums.len()` rows of `panel.len() / 16` [`Lanes`] each, back to back; `panel` the panel's
/// rows, one [`Lanes`] an input; and `sums[r].0[c]` becomes `Σₖ x[r][k] · panel[k][c]`, the
/// products added in increasing `k`, each sum saturated to the `i32` range.
pub type PanelKernel = fn(x: &[Lanes], panel: &[Lanes], sums: &mut [Sums]);

/// A row's quantization, [`quantize_row_reference`]'s contract: the values of `x` quantized
/// with the row's own scale ([`scales`] of their [`absmax`], each value by [`quantize`]) into the
/// first `x.len()` lanes of `row` (the rest of `row` left as it is); the scale returned.
pub type QuantizeKernel = fn(x: &[f32], row: &mut [Lanes]) -> f32;

/// A panel's sums dequantized, [`dequantize_reference`]'s contract: for each row `r` of `sums`
/// and each output `c` of the `scales.len()` (at most 16),
/// `y[r * stride + c] = dequantize(sums[r].0[c], scales[c], row_scales[r], bias[c])`.
pub type DequantizeKernel = fn(
    sums: &[Sums],
    scales: &[f32],
    row_scales: &[f32],
    bias: &[f32],
    y: &mut [f32],
    stride: usize,
);

/// The int8 kernels every product runs: the pure-Rust ones ([`Kernels::REFERENCE`]) unless a
/// board installed its own ([`install`]).
#[derive(Clone, Copy, Debug)]
pub struct Kernels {
    /// The panel product.
    pub panel: PanelKernel,
    /// A row's quantization ([`Activations::quantize`]).
    pub quantize: QuantizeKernel,
    /// A panel's dequantization ([`PackedI8::apply`]).
    pub dequantize: DequantizeKernel,
}

impl Kernels {
    /// The pure-Rust kernels: the reference of the board's, and the PC's.
    pub const REFERENCE: Kernels = Kernels {
        panel: panel_reference,
        quantize: quantize_row_reference,
        dequantize: dequantize_reference,
    };
}

/// The kernels a board installed, if any.
static INSTALLED: RwLock<Option<Kernels>> = RwLock::new(None);

/// Installs a board's kernels: every product from then on runs them (`None`: the pure-Rust ones
/// again). A board does it once at start-up, after checking its kernels against
/// [`Kernels::REFERENCE`]; the PC never does.
pub fn install(kernels: Option<Kernels>) {
    *INSTALLED.write().unwrap_or_else(PoisonError::into_inner) = kernels;
}

/// The kernels the products run: the board's if it installed some, else the pure-Rust ones.
pub fn kernels() -> Kernels {
    INSTALLED
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .unwrap_or(Kernels::REFERENCE)
}

/// Whether a board's kernels are installed.
pub fn installed() -> bool {
    INSTALLED
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some()
}

/// The scale of values whose largest magnitude is `absmax`, and its inverse: `absmax / 127` and
/// `127 / absmax`, both 0 when every value is 0 (or too small for an `f32` inverse).
#[inline]
pub fn scales(absmax: f32) -> (f32, f32) {
    if absmax >= f32::MIN_POSITIVE {
        (absmax / QMAX, QMAX / absmax)
    } else {
        (0.0, 0.0)
    }
}

/// `v` quantized with the inverse of its scale: `v · inverse` clamped to −127…127, rounded half
/// to even (a NaN gives −127).
#[inline]
// `max` then `min`, not `clamp`: `fmax.s` and `fmin.s` on the board, where `clamp` branches.
#[expect(clippy::manual_clamp, reason = "`clamp` branches on the board")]
pub fn quantize(v: f32, inverse: f32) -> i8 {
    let t = (v * inverse).max(-QMAX).min(QMAX);
    (t + ROUND).to_bits() as u8 as i8
}

/// The largest magnitude among `values` (0 if empty).
#[inline]
pub fn absmax(values: impl IntoIterator<Item = f32>) -> f32 {
    values.into_iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// The dequantization of a sum: `(sum · weight_scale) · row_scale + bias`.
#[inline(always)]
pub fn dequantize(sum: i32, weight_scale: f32, row_scale: f32, bias: f32) -> f32 {
    (sum as f32 * weight_scale) * row_scale + bias
}

/// Rows of int8 activations, each with its scale: the left operand of a product.
///
/// A row holds `cols` values padded with zeros to whole [`Lanes`] (16-byte aligned, as the
/// PIE's loads want them).
#[derive(Clone, Debug, Default)]
pub struct Activations {
    rows: usize,
    cols: usize,
    blocks: usize,
    data: Vec<Lanes>,
    scales: Vec<f32>,
}

impl Activations {
    /// Room for `rows` rows of `cols` values: quantizing within it allocates nothing.
    pub fn with_capacity(rows: usize, cols: usize) -> Activations {
        Activations {
            data: Vec::with_capacity(rows * cols.div_ceil(LANES)),
            scales: Vec::with_capacity(rows),
            ..Activations::default()
        }
    }

    /// Quantizes `rows` rows of `cols` values, value `c` of row `r` being
    /// `x[r * stride + offset + c]`, each row with its own scale.
    pub fn quantize(&mut self, x: &[f32], rows: usize, cols: usize, stride: usize, offset: usize) {
        self.resize(rows, cols);
        let kernel = kernels().quantize;
        for r in 0..rows {
            let src = &x[r * stride + offset..][..cols];
            self.scales[r] = kernel(src, &mut self.data[r * self.blocks..][..self.blocks]);
        }
    }

    /// Sets already quantized rows (`values[r * cols + c]`) with their scales, for tests and
    /// for the board's checks.
    pub fn from_quantized(values: &[i8], rows: usize, cols: usize, scales: &[f32]) -> Activations {
        let mut a = Activations::default();
        a.resize(rows, cols);
        a.scales.copy_from_slice(&scales[..rows]);
        for r in 0..rows {
            for c in 0..cols {
                a.data[r * a.blocks + c / LANES].0[c % LANES] = values[r * cols + c];
            }
        }
        a
    }

    fn resize(&mut self, rows: usize, cols: usize) {
        self.rows = rows;
        self.cols = cols;
        self.blocks = cols.div_ceil(LANES);
        self.data.clear();
        self.data.resize(rows * self.blocks, Lanes::default());
        self.scales.clear();
        self.scales.resize(rows, 0.0);
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    /// Row `r`, padded to whole [`Lanes`].
    pub fn row(&self, r: usize) -> &[Lanes] {
        &self.data[r * self.blocks..][..self.blocks]
    }

    /// Every row, back to back, each padded to whole [`Lanes`]: a [`PanelKernel`]'s `x`.
    pub fn lanes(&self) -> &[Lanes] {
        &self.data[..self.rows * self.blocks]
    }

    /// The scale of row `r`.
    pub fn scale(&self, r: usize) -> f32 {
        self.scales[r]
    }

    /// Bytes reserved.
    pub fn bytes(&self) -> usize {
        self.data.capacity() * std::mem::size_of::<Lanes>()
            + self.scales.capacity() * std::mem::size_of::<f32>()
    }
}

/// A fully connected layer with int8 weights, in panels of 16 outputs for the PIE.
///
/// Panel `p` holds outputs `16p` to `16p + 15` (the last panel padded with zero weights), input
/// by input: its row `k` is one [`Lanes`], lane `c` the weight from input `k` to output
/// `16p + c`. The inputs are padded with zeros to a multiple of 16, as the activations' rows are.
/// Each output has its `f32` scale, and an optional `f32` bias.
#[derive(Clone, Default)]
pub struct PackedI8 {
    out: usize,
    inputs: usize,
    /// Inputs padded to a multiple of 16: the rows of a panel.
    padded: usize,
    panels: Vec<Lanes>,
    scales: Vec<f32>,
    bias: Option<Vec<f32>>,
}

impl std::fmt::Debug for PackedI8 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PackedI8")
            .field("out", &self.out)
            .field("inputs", &self.inputs)
            .finish_non_exhaustive()
    }
}

impl PackedI8 {
    /// Quantizes a layer of `out` × `inputs` weights (`weight(o, k)`, from input `k` to output
    /// `o`), each output with its own scale.
    pub fn quantize(
        out: usize,
        inputs: usize,
        bias: Option<Vec<f32>>,
        weight: impl Fn(usize, usize) -> f32,
    ) -> PackedI8 {
        let mut layer = PackedI8 {
            bias,
            ..PackedI8::default()
        };
        layer.quantize_into(out, inputs, weight);
        layer
    }

    /// As [`PackedI8::quantize`], in this layer's buffers (a product's right operand made at
    /// each pass: allocates nothing once they are large enough). The bias is kept.
    pub fn quantize_into(
        &mut self,
        out: usize,
        inputs: usize,
        weight: impl Fn(usize, usize) -> f32,
    ) {
        self.resize(out, inputs);
        for o in 0..out {
            let (scale, inverse) = scales(absmax((0..inputs).map(|k| weight(o, k))));
            self.scales[o] = scale;
            let (p, c) = (o / LANES, o % LANES);
            let panel = &mut self.panels[p * self.padded..][..inputs];
            for (k, row) in panel.iter_mut().enumerate() {
                row.0[c] = quantize(weight(o, k), inverse);
            }
        }
    }

    /// A layer from its int8 weights (`weight(o, k)`) and scales, as a weights file holds them.
    pub fn from_quantized(
        out: usize,
        inputs: usize,
        weight: impl Fn(usize, usize) -> i8,
        scales: Vec<f32>,
        bias: Option<Vec<f32>>,
    ) -> PackedI8 {
        debug_assert_eq!(scales.len(), out);
        let mut layer = PackedI8 {
            bias,
            ..PackedI8::default()
        };
        layer.resize(out, inputs);
        layer.scales = scales;
        for o in 0..out {
            let (p, c) = (o / LANES, o % LANES);
            for k in 0..inputs {
                layer.panels[p * layer.padded + k].0[c] = weight(o, k);
            }
        }
        layer
    }

    /// Room for a layer of `out` × `inputs`.
    pub fn with_capacity(out: usize, inputs: usize) -> PackedI8 {
        let padded = inputs.div_ceil(LANES) * LANES;
        PackedI8 {
            panels: Vec::with_capacity(out.div_ceil(LANES) * padded),
            scales: Vec::with_capacity(out),
            ..PackedI8::default()
        }
    }

    fn resize(&mut self, out: usize, inputs: usize) {
        self.out = out;
        self.inputs = inputs;
        self.padded = inputs.div_ceil(LANES) * LANES;
        self.panels.clear();
        self.panels
            .resize(out.div_ceil(LANES) * self.padded, Lanes::default());
        self.scales.clear();
        self.scales.resize(out, 0.0);
    }

    pub fn out(&self) -> usize {
        self.out
    }

    pub fn inputs(&self) -> usize {
        self.inputs
    }

    /// Panels of 16 outputs.
    pub fn panels(&self) -> usize {
        self.out.div_ceil(LANES)
    }

    /// The int8 weight from input `k` to output `o`.
    pub fn weight(&self, o: usize, k: usize) -> i8 {
        self.panels[(o / LANES) * self.padded + k].0[o % LANES]
    }

    /// The outputs' scales.
    pub fn scales(&self) -> &[f32] {
        &self.scales
    }

    pub fn bias(&self) -> Option<&[f32]> {
        self.bias.as_deref()
    }

    /// Panel `p`: `inputs` padded to 16 rows of 16 weights, as the kernel reads it.
    pub fn panel(&self, p: usize) -> &[Lanes] {
        &self.panels[p * self.padded..][..self.padded]
    }

    /// Bytes taken (panels padded to whole outputs and inputs, the scales and the bias).
    pub fn bytes(&self) -> usize {
        self.panels.len() * std::mem::size_of::<Lanes>()
            + (self.scales.len() + self.bias.as_ref().map_or(0, Vec::len))
                * std::mem::size_of::<f32>()
    }

    /// The kernel: the 16 sums of panel `p` for every row of `x`, `sums[r].0[c]` for output
    /// `16p + c` (0 for the padding's outputs), exactly as the PIE computes them (see the module):
    /// the installed kernel's ([`kernels`]).
    pub fn panel_product(&self, x: &Activations, p: usize, sums: &mut [Sums]) {
        self.panel_product_with(kernels().panel, x, p, sums);
    }

    #[inline]
    fn panel_product_with(
        &self,
        kernel: PanelKernel,
        x: &Activations,
        p: usize,
        sums: &mut [Sums],
    ) {
        debug_assert_eq!(x.cols, self.inputs);
        kernel(x.lanes(), self.panel(p), &mut sums[..x.rows]);
    }

    /// Every sum of the product of `x` by this layer, `each(row, output, sum)`, panel by panel
    /// (`sums`: scratch of `x.rows()` rows).
    #[inline]
    pub fn for_each_sum(
        &self,
        x: &Activations,
        sums: &mut [Sums],
        mut each: impl FnMut(usize, usize, i32),
    ) {
        let kernel = kernels().panel;
        for p in 0..self.panels() {
            self.panel_product_with(kernel, x, p, sums);
            let first = p * LANES;
            let width = LANES.min(self.out - first);
            for (r, row) in sums[..x.rows].iter().enumerate() {
                for (c, &s) in row.0[..width].iter().enumerate() {
                    each(r, first + c, s);
                }
            }
        }
    }

    /// `y = x · wᵀ + b` dequantized, for `y` of `x.rows()` × `out` (`sums`: scratch of
    /// `x.rows()` rows).
    pub fn apply(&self, x: &Activations, y: &mut [f32], sums: &mut [Sums]) {
        let out = self.out;
        debug_assert_eq!(y.len(), x.rows * out);
        if x.rows == 0 {
            return;
        }
        let kernels = kernels();
        // Without a bias, 0 is added: `dequantize`'s `+ bias` (which turns −0 into +0).
        let zeros = [0.0; LANES];
        for p in 0..self.panels() {
            self.panel_product_with(kernels.panel, x, p, sums);
            let first = p * LANES;
            let width = LANES.min(out - first);
            let bias = self
                .bias
                .as_deref()
                .map_or(&zeros[..width], |b| &b[first..first + width]);
            (kernels.dequantize)(
                &sums[..x.rows],
                &self.scales[first..first + width],
                &x.scales[..x.rows],
                bias,
                &mut y[first..],
                out,
            );
        }
    }
}

/// The pure-Rust quantization of a row ([`QuantizeKernel`]): the reference of the board's.
pub fn quantize_row_reference(x: &[f32], row: &mut [Lanes]) -> f32 {
    let (scale, inverse) = scales(absmax(x.iter().copied()));
    for (block, values) in row.iter_mut().zip(x.chunks(LANES)) {
        for (q, &v) in block.0.iter_mut().zip(values) {
            *q = quantize(v, inverse);
        }
    }
    scale
}

/// The pure-Rust dequantization of a panel's sums ([`DequantizeKernel`]): the reference of the
/// board's.
pub fn dequantize_reference(
    sums: &[Sums],
    scales: &[f32],
    row_scales: &[f32],
    bias: &[f32],
    y: &mut [f32],
    stride: usize,
) {
    let width = scales.len();
    for (r, (row, &row_scale)) in sums.iter().zip(row_scales).enumerate() {
        let out = &mut y[r * stride..][..width];
        for (c, o) in out.iter_mut().enumerate() {
            *o = dequantize(row.0[c], scales[c], row_scale, bias[c]);
        }
    }
}

/// The pure-Rust panel product ([`PanelKernel`]): the reference of the board's PIE kernel, the
/// kernel of the PC.
pub fn panel_reference(x: &[Lanes], panel: &[Lanes], sums: &mut [Sums]) {
    let blocks = panel.len() / LANES;
    debug_assert_eq!(panel.len(), blocks * LANES);
    debug_assert_eq!(x.len(), sums.len() * blocks);
    let rows = sums.len();
    // Below this many inputs, no sum from 0 can reach the saturation: exact sums, in any order.
    // Beyond, the PIE's step-by-step saturation.
    if panel.len() <= (i32::MAX as usize) / (128 * 128) {
        // The board's cores keep one row's 16 sums in their registers (as the PIE does); the PC
        // four rows' (its vector registers are wider than many).
        #[cfg(target_arch = "riscv32")]
        for row in 0..rows {
            exact::<1>(x, blocks, panel, row, sums);
        }
        #[cfg(not(target_arch = "riscv32"))]
        {
            let mut row = 0;
            while row < rows {
                match rows - row {
                    1 => exact::<1>(x, blocks, panel, row, sums),
                    2 => exact::<2>(x, blocks, panel, row, sums),
                    3 => exact::<3>(x, blocks, panel, row, sums),
                    _ => exact::<4>(x, blocks, panel, row, sums),
                }
                row += 4.min(rows - row);
            }
        }
    } else {
        for (r, out) in sums.iter_mut().enumerate() {
            let row = &x[r * blocks..][..blocks];
            let mut acc = [0i32; LANES];
            for (k, w) in panel.iter().enumerate() {
                let xv = i32::from(row[k / LANES].0[k % LANES]);
                for (a, &wv) in acc.iter_mut().zip(&w.0) {
                    *a = a.saturating_add(xv * i32::from(wv));
                }
            }
            out.0 = acc;
        }
    }
}

/// `R` rows from `row` (of `blocks` [`Lanes`] each) by one panel, exact sums (below the
/// saturation's bound).
#[inline(always)]
fn exact<const R: usize>(
    x: &[Lanes],
    blocks: usize,
    panel: &[Lanes],
    row: usize,
    sums: &mut [Sums],
) {
    let rows: [&[Lanes]; R] = std::array::from_fn(|r| &x[(row + r) * blocks..][..blocks]);
    let mut acc = [[0i32; LANES]; R];
    for (b, ws) in panel.as_chunks::<LANES>().0.iter().enumerate() {
        let xs: [&[i8; LANES]; R] = std::array::from_fn(|r| &rows[r][b].0);
        for (j, w) in ws.iter().enumerate() {
            let w: [i16; LANES] = std::array::from_fn(|c| i16::from(w.0[c]));
            for r in 0..R {
                let xv = i16::from(xs[r][j]);
                for c in 0..LANES {
                    // |x · w| ≤ 2¹⁴: exact in 16 bits (the PC's SSE2 multiplies 16-bit lanes).
                    acc[r][c] = acc[r][c].wrapping_add(i32::from(xv.wrapping_mul(w[c])));
                }
            }
        }
    }
    for (r, a) in acc.iter().enumerate() {
        sums[row + r].0 = *a;
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    /// A plain integer reference: every product in input order, each sum saturated to `i32`.
    fn reference(x: &[i8], w: &[i8], rows: usize, inputs: usize, out: usize) -> Vec<i32> {
        let mut y = vec![0; rows * out];
        for r in 0..rows {
            for o in 0..out {
                let mut acc: i64 = 0;
                for k in 0..inputs {
                    acc += i64::from(x[r * inputs + k]) * i64::from(w[o * inputs + k]);
                    acc = acc.clamp(i64::from(i32::MIN), i64::from(i32::MAX));
                }
                y[r * out + o] = acc as i32;
            }
        }
        y
    }

    struct Random(u32);

    impl Random {
        fn next(&mut self) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0
        }

        fn i8(&mut self) -> i8 {
            self.next() as i8
        }

        fn f32(&mut self) -> f32 {
            self.next() as f32 / u32::MAX as f32 - 0.5
        }
    }

    fn sums(x: &Activations, w: &PackedI8) -> Vec<i32> {
        let mut y = vec![0; x.rows() * w.out()];
        let mut scratch = vec![Sums::default(); x.rows()];
        w.for_each_sum(x, &mut scratch, |r, o, s| y[r * w.out() + o] = s);
        y
    }

    #[test]
    fn the_kernel_matches_a_plain_integer_product() {
        // Every remainder of the rows (by 4), the outputs (by 16) and the inputs (by 16), and
        // the extremes of int8, −128 included.
        let mut random = Random(0x9e37_79b9);
        for rows in [1, 2, 3, 4, 5, 7, 64] {
            for out in [1, 15, 16, 17, 33, 47] {
                for inputs in [1, 5, 15, 16, 17, 31, 33, 352] {
                    let x: Vec<i8> = (0..rows * inputs)
                        .map(|i| match i % 7 {
                            0 => -128,
                            1 => 127,
                            _ => random.i8(),
                        })
                        .collect();
                    let w: Vec<i8> = (0..out * inputs)
                        .map(|i| if i % 5 == 0 { -128 } else { random.i8() })
                        .collect();
                    let a = Activations::from_quantized(&x, rows, inputs, &vec![1.0; rows]);
                    let p = PackedI8::from_quantized(
                        out,
                        inputs,
                        |o, k| w[o * inputs + k],
                        vec![1.0; out],
                        None,
                    );
                    assert_eq!(
                        sums(&a, &p),
                        reference(&x, &w, rows, inputs, out),
                        "{rows}×{inputs}→{out}"
                    );
                    // The padding's outputs sum to 0.
                    let mut scratch = vec![Sums([-1; LANES]); rows];
                    p.panel_product(&a, p.panels() - 1, &mut scratch);
                    for row in &scratch {
                        let used = out - (p.panels() - 1) * LANES;
                        assert!(row.0[used..].iter().all(|&s| s == 0));
                    }
                }
            }
        }
    }

    #[test]
    fn the_kernel_saturates_as_the_pie_does() {
        // Beyond 131 072 inputs the sums can leave the i32 range: the PIE saturates each step,
        // in input order. Down to i32::MIN, then back up: a wrapping sum would differ.
        let inputs = 140_001; // not a multiple of 16
        let up = 1_000;
        let x: Vec<i8> = (0..inputs).map(|_| -128).collect();
        let w: Vec<i8> = (0..2 * inputs)
            .map(|i| {
                let k = i % inputs;
                match (i / inputs, k < inputs - up) {
                    (0, true) => 127,   // −16 256 each: to i32::MIN
                    (0, false) => -127, // then +16 256 each
                    (_, true) => -128,  // +16 384 each: to i32::MAX
                    (_, false) => 1,    // then −128 each
                }
            })
            .collect();
        let a = Activations::from_quantized(&x, 1, inputs, &[1.0]);
        let p = PackedI8::from_quantized(2, inputs, |o, k| w[o * inputs + k], vec![1.0; 2], None);
        let got = sums(&a, &p);
        assert_eq!(got, reference(&x, &w, 1, inputs, 2));
        assert_eq!(got[0], i32::MIN + up as i32 * 16_256);
        assert_eq!(got[1], i32::MAX - up as i32 * 128);
    }

    #[test]
    fn quantization_rounds_half_to_even_and_clamps() {
        assert_eq!(quantize(0.5, 1.0), 0);
        assert_eq!(quantize(1.5, 1.0), 2);
        assert_eq!(quantize(2.5, 1.0), 2);
        assert_eq!(quantize(-2.5, 1.0), -2);
        assert_eq!(quantize(-3.5, 1.0), -4);
        assert_eq!(quantize(126.5, 1.0), 126);
        assert_eq!(quantize(127.49, 1.0), 127);
        assert_eq!(quantize(1e9, 1.0), 127);
        assert_eq!(quantize(-1e9, 1.0), -127);
        assert_eq!(quantize(-0.5, 1.0), 0);
        assert_eq!(quantize(-0.51, 1.0), -1);
        assert_eq!(quantize(-126.5, 1.0), -126);
        assert_eq!(quantize(f32::NAN, 1.0), -127);
        assert_eq!(quantize(f32::INFINITY, 1.0), 127);
        // Every rounding against the plain one, ties to even.
        for i in -2560..=2560 {
            let v = i as f32 / 20.0;
            let want = v.round_ties_even().clamp(-127.0, 127.0) as i8;
            assert_eq!(quantize(v, 1.0), want, "{v}");
        }
        assert_eq!(scales(0.0), (0.0, 0.0));
        // The largest magnitude of a row is ±127 exactly.
        for absmax in [1e-30f32, 0.3, 1.0, 3.7, 1234.5, 1e30] {
            let (_, inverse) = scales(absmax);
            assert_eq!(quantize(absmax, inverse), 127);
            assert_eq!(quantize(-absmax, inverse), -127);
        }
    }

    #[test]
    fn a_quantized_layer_is_close_to_the_float_one() {
        let mut random = Random(0x1234_5678);
        let (rows, inputs, out) = (64, 352, 256);
        let x: Vec<f32> = (0..rows * inputs).map(|_| random.f32()).collect();
        let w: Vec<f32> = (0..out * inputs).map(|_| random.f32()).collect();
        let b: Vec<f32> = (0..out).map(|_| random.f32()).collect();
        let mut plain = vec![0.0; rows * out];
        crate::linear(&x, &w, Some(&b), out, &mut plain);
        let layer = PackedI8::quantize(out, inputs, Some(b), |o, k| w[o * inputs + k]);
        let mut a = Activations::with_capacity(rows, inputs);
        a.quantize(&x, rows, inputs, inputs, 0);
        let mut y = vec![0.0; rows * out];
        layer.apply(&a, &mut y, &mut vec![Sums::default(); rows]);
        // Sums of 352 products of values in ±0.5: about ±3; int8 keeps them within 2 %.
        let worst = plain
            .iter()
            .zip(&y)
            .map(|(p, q)| (p - q).abs())
            .fold(0.0, f32::max);
        assert!(worst < 0.06, "{worst}");
        // Weights read back as they were quantized.
        let (scale, inverse) = scales(absmax((0..inputs).map(|k| w[5 * inputs + k])));
        assert_eq!(layer.scales()[5], scale);
        assert_eq!(layer.weight(5, 7), quantize(w[5 * inputs + 7], inverse));
    }

    #[test]
    fn int8_attention_is_close_to_the_float_one() {
        let mut random = Random(0xdead_beef);
        let (heads, tokens, dim) = (2, 64, 64);
        let mut make = |n: usize, k: f32| (0..n).map(|_| random.f32() * k).collect::<Vec<_>>();
        let (q, k, v) = (
            make(tokens * dim, 4.0),
            make(tokens * dim, 4.0),
            make(tokens * dim, 2.0),
        );
        let bias = make(heads * tokens * tokens, 2.0);
        let mut want = vec![0.0; tokens * dim];
        crate::attention(&q, &k, &v, &bias, heads, tokens, &mut [0.0; 64], &mut want);
        let mut got = vec![0.0; tokens * dim];
        let mut scratch = AttentionScratch::new(tokens, dim / heads);
        attention(&q, &k, &v, &bias, heads, tokens, &mut scratch, &mut got);
        let worst = want
            .iter()
            .zip(&got)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(worst < 0.03, "{worst}");
        // The same again: nothing carried over from the last pass.
        let mut again = vec![0.0; tokens * dim];
        attention(&q, &k, &v, &bias, heads, tokens, &mut scratch, &mut again);
        assert_eq!(got, again);
    }
}
