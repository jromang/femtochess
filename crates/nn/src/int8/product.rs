//! Int8 products: the activations, the layers, and their product by the kernels.

use super::{LANES, Lanes, PanelKernel, Sums, absmax, kernels, quantize, scales};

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
    pub(super) scales: Vec<f32>,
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
    pub(super) panels: Vec<Lanes>,
    pub(super) scales: Vec<f32>,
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
