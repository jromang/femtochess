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
//! The products are given the kernels they run ([`Kernels`]). A board hands its own to this module
//! at start-up ([`install`]), and a network asks for them once a pass ([`kernels`]). Without them
//! it gets the pure-Rust ones ([`Kernels::REFERENCE`]): on the PC, in the simulator, and on the
//! board until it installs its own. The board's kernels are reached through this hook only, so
//! that the `unsafe` of their foreign calls stays in the board's crate.
//!
//! A kernel checks the lengths it is given, once a call, as the board's must: they bound what
//! its foreign code reads and writes.

use std::sync::{PoisonError, RwLock};

mod attention;
mod product;

pub use attention::{AttentionScratch, attention};
pub use product::{Activations, PackedI8};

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

/// The int8 kernels a product runs: the pure-Rust ones ([`Kernels::REFERENCE`]), or a board's.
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

impl Default for Kernels {
    fn default() -> Kernels {
        Kernels::REFERENCE
    }
}

/// The kernels a board installed, if any.
static INSTALLED: RwLock<Option<Kernels>> = RwLock::new(None);

/// Installs a board's kernels, which [`kernels`] gives from then on (`None`: the pure-Rust ones
/// again). A board does it once at start-up, after checking its kernels against
/// [`Kernels::REFERENCE`]; the PC never does.
pub fn install(kernels: Option<Kernels>) {
    *INSTALLED.write().unwrap_or_else(PoisonError::into_inner) = kernels;
}

/// The kernels for a network's products: the board's if it installed some, else the pure-Rust
/// ones.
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

/// The pure-Rust quantization of a row ([`QuantizeKernel`]): the reference of the board's.
///
/// # Panics
///
/// If `row` has fewer lanes than `x` has values.
pub fn quantize_row_reference(x: &[f32], row: &mut [Lanes]) -> f32 {
    assert!(
        x.len() <= row.len() * LANES,
        "quantization: {} values for {} lanes",
        x.len(),
        row.len() * LANES
    );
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
///
/// # Panics
///
/// If there are more than 16 outputs, fewer biases than outputs or row scales than rows, or if
/// `y` is too short for the last row.
pub fn dequantize_reference(
    sums: &[Sums],
    scales: &[f32],
    row_scales: &[f32],
    bias: &[f32],
    y: &mut [f32],
    stride: usize,
) {
    let (rows, width) = (sums.len(), scales.len());
    assert!(
        width <= LANES && bias.len() >= width && row_scales.len() >= rows,
        "dequantization: {width} outputs, {} biases, {rows} rows, {} row scales",
        bias.len(),
        row_scales.len()
    );
    for (r, (row, &row_scale)) in sums.iter().zip(row_scales).enumerate() {
        let out = &mut y[r * stride..][..width];
        for (c, o) in out.iter_mut().enumerate() {
            *o = dequantize(row.0[c], scales[c], row_scale, bias[c]);
        }
    }
}

/// The pure-Rust panel product ([`PanelKernel`]): the reference of the board's PIE kernel, the
/// kernel of the PC.
///
/// # Panics
///
/// If `panel` is not whole blocks of 16 rows, or `x` not as many blocks for each row of `sums`.
pub fn panel_reference(x: &[Lanes], panel: &[Lanes], sums: &mut [Sums]) {
    let blocks = panel.len() / LANES;
    let rows = sums.len();
    assert!(
        panel.len() == blocks * LANES && x.len() == rows * blocks,
        "panel product: {} rows of inputs for {rows} rows of {blocks} blocks, a panel of {}",
        x.len(),
        panel.len()
    );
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

#[cfg(test)]
mod tests;
