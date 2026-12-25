//! The int8 kernels' hook (#155): without a board's kernels the pure-Rust ones run; installed,
//! every product runs the board's (here, stand-ins), until they are taken out again.
//!
//! A test binary of its own: installing kernels changes every product of the process.

use std::sync::atomic::{AtomicUsize, Ordering};

use femtochess_nn::int8::{
    self, Activations, AttentionScratch, Kernels, LANES, Lanes, PackedI8, Sums,
    dequantize_reference, panel_reference, quantize_row_reference,
};

/// Panels the counting kernel computed.
static CALLS: AtomicUsize = AtomicUsize::new(0);
/// Rows the counting kernel quantized, panels it dequantized.
static QUANTIZED: AtomicUsize = AtomicUsize::new(0);
static DEQUANTIZED: AtomicUsize = AtomicUsize::new(0);

/// A board's kernels as the hook sees them: the reference's results, counted.
fn counting(x: &[Lanes], panel: &[Lanes], sums: &mut [Sums]) {
    CALLS.fetch_add(1, Ordering::Relaxed);
    panel_reference(x, panel, sums);
}

fn counting_quantize(x: &[f32], row: &mut [Lanes]) -> f32 {
    QUANTIZED.fetch_add(1, Ordering::Relaxed);
    quantize_row_reference(x, row)
}

fn counting_dequantize(
    sums: &[Sums],
    scales: &[f32],
    row_scales: &[f32],
    bias: &[f32],
    y: &mut [f32],
    stride: usize,
) {
    DEQUANTIZED.fetch_add(1, Ordering::Relaxed);
    dequantize_reference(sums, scales, row_scales, bias, y, stride);
}

const COUNTING: Kernels = Kernels {
    panel: counting,
    quantize: counting_quantize,
    dequantize: counting_dequantize,
};

/// A kernel whose sums are its own: 1 everywhere.
fn ones(_: &[Lanes], _: &[Lanes], sums: &mut [Sums]) {
    sums.fill(Sums([1; LANES]));
}

/// The product of 5 rows of 40 inputs by 37 outputs: every sum, row by row.
fn product(x: &Activations, layer: &PackedI8) -> Vec<i32> {
    let mut y = vec![0; x.rows() * layer.out()];
    let mut scratch = vec![Sums::default(); x.rows()];
    layer.for_each_sum(x, &mut scratch, |r, o, s| y[r * layer.out() + o] = s);
    y
}

#[test]
fn products_run_the_installed_kernels_or_the_reference() {
    let (rows, inputs, out) = (5, 40, 37);
    let values: Vec<i8> = (0..rows * inputs).map(|i| (i * 37 % 255) as i8).collect();
    let x = Activations::from_quantized(&values, rows, inputs, &vec![0.5; rows]);
    let layer = PackedI8::from_quantized(
        out,
        inputs,
        |o, k| ((o * 31 + k * 7) % 255) as i8,
        vec![0.25; out],
        Some(vec![1.0; out]),
    );
    // A plain integer product: what every kernel must give.
    let plain: Vec<i32> = (0..rows * out)
        .map(|i| {
            let (r, o) = (i / out, i % out);
            (0..inputs)
                .map(|k| i32::from(values[r * inputs + k]) * i32::from(layer.weight(o, k)))
                .sum()
        })
        .collect();

    // Nothing installed: the pure-Rust kernels.
    assert!(!int8::installed());
    assert_eq!(product(&x, &layer), plain);

    // The reference's layer output, and a quantization.
    let mut want = vec![0.0; rows * out];
    layer.apply(&x, &mut want, &mut vec![Sums::default(); rows]);
    let floats: Vec<f32> = (0..rows * inputs).map(|i| (i % 23) as f32 - 11.5).collect();
    let mut quantized = Activations::default();
    quantized.quantize(&floats, rows, inputs, inputs, 0);

    // Installed: every product runs them, one call a panel (a row for the quantization), with
    // the same results.
    int8::install(Some(COUNTING));
    assert!(int8::installed());
    assert_eq!(product(&x, &layer), plain);
    assert_eq!(CALLS.load(Ordering::Relaxed), layer.panels());
    let mut y = vec![0.0; rows * out];
    layer.apply(&x, &mut y, &mut vec![Sums::default(); rows]);
    assert_eq!(CALLS.load(Ordering::Relaxed), 2 * layer.panels());
    assert_eq!(DEQUANTIZED.load(Ordering::Relaxed), layer.panels());
    assert_eq!(y, want);
    let mut again = Activations::default();
    again.quantize(&floats, rows, inputs, inputs, 0);
    assert_eq!(QUANTIZED.load(Ordering::Relaxed), rows);
    assert_eq!(again.lanes(), quantized.lanes());
    assert!((0..rows).all(|r| again.scale(r).to_bits() == quantized.scale(r).to_bits()));
    // The attention's two products, per head: 4 panels of keys, 2 of values (32 values a head).
    let (heads, tokens, dim) = (2, 64, 64);
    let q: Vec<f32> = (0..tokens * dim).map(|i| (i % 13) as f32 - 6.0).collect();
    let bias = vec![0.0; heads * tokens * tokens];
    let mut attended = vec![0.0; tokens * dim];
    let mut scratch = AttentionScratch::new(tokens, dim / heads);
    let before = CALLS.load(Ordering::Relaxed);
    let quantized_before = QUANTIZED.load(Ordering::Relaxed);
    int8::attention(
        &q,
        &q,
        &q,
        &bias,
        heads,
        tokens,
        &mut scratch,
        &mut attended,
    );
    assert_eq!(CALLS.load(Ordering::Relaxed) - before, heads * (4 + 2));
    // Its queries and its probabilities quantized, a row a token.
    assert_eq!(
        QUANTIZED.load(Ordering::Relaxed) - quantized_before,
        heads * 2 * tokens
    );

    // A kernel's own sums are the products' (here, wrong ones: the hook does not check them).
    int8::install(Some(Kernels {
        panel: ones,
        ..Kernels::REFERENCE
    }));
    assert_eq!(product(&x, &layer), vec![1; rows * out]);
    layer.apply(&x, &mut y, &mut vec![Sums::default(); rows]);
    let expected: f32 = (1.0 * 0.25) * 0.5 + 1.0;
    assert!(y.iter().all(|v| v.to_bits() == expected.to_bits()));

    // Taken out: the pure-Rust kernels again.
    int8::install(None);
    assert!(!int8::installed());
    let calls = CALLS.load(Ordering::Relaxed);
    assert_eq!(product(&x, &layer), plain);
    assert_eq!(CALLS.load(Ordering::Relaxed), calls);
}
