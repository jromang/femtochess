//! The int8 products run the kernels they are given, and a board's come through the hook (#155).

use std::cell::Cell;

use femtochess_nn::int8::{
    self, Activations, AttentionScratch, Kernels, LANES, Lanes, PackedI8, Sums,
    dequantize_reference, panel_reference, quantize_row_reference,
};
use femtochess_nn::{Attention, Matrix};

/// The calls the counting kernels had on this thread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Calls {
    panels: usize,
    quantized: usize,
    dequantized: usize,
}

thread_local! {
    static CALLS: Cell<Calls> = const { Cell::new(Calls { panels: 0, quantized: 0, dequantized: 0 }) };
}

fn count(add: impl FnOnce(&mut Calls)) {
    let mut calls = CALLS.get();
    add(&mut calls);
    CALLS.set(calls);
}

/// A board's kernels, as the products see them: the reference's results, counted.
fn counting(x: &[Lanes], panel: &[Lanes], sums: &mut [Sums]) {
    count(|c| c.panels += 1);
    panel_reference(x, panel, sums);
}

fn counting_quantize(x: &[f32], row: &mut [Lanes]) -> f32 {
    count(|c| c.quantized += 1);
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
    count(|c| c.dequantized += 1);
    dequantize_reference(sums, scales, row_scales, bias, y, stride);
}

const COUNTING: &Kernels = &Kernels {
    panel: counting,
    quantize: counting_quantize,
    dequantize: counting_dequantize,
};

/// A kernel whose sums are its own: 1 everywhere.
fn ones(_: &[Lanes], _: &[Lanes], sums: &mut [Sums]) {
    sums.fill(Sums([1; LANES]));
}

const ONES: &Kernels = &Kernels {
    panel: ones,
    ..Kernels::REFERENCE
};

/// The calls made by `work`.
fn calls(work: impl FnOnce()) -> Calls {
    CALLS.set(Calls::default());
    work();
    CALLS.get()
}

/// Every sum of a product, row by row.
fn product(kernels: &Kernels, x: &Activations, layer: &PackedI8) -> Vec<i32> {
    let mut y = vec![0; x.rows() * layer.out()];
    let mut scratch = vec![Sums::default(); x.rows()];
    layer.for_each_sum(kernels, x, &mut scratch, |r, o, s| {
        y[r * layer.out() + o] = s;
    });
    y
}

fn applied(kernels: &Kernels, x: &Activations, layer: &PackedI8) -> Vec<f32> {
    let mut y = vec![0.0; x.rows() * layer.out()];
    layer.apply(kernels, x, &mut y, &mut vec![Sums::default(); x.rows()]);
    y
}

const ROWS: usize = 5;
const INPUTS: usize = 40;
const OUT: usize = 37;

/// 5 rows of 40 inputs, and a layer from them to 37 outputs.
fn operands() -> (Vec<i8>, Activations, PackedI8) {
    let values: Vec<i8> = (0..ROWS * INPUTS).map(|i| (i * 37 % 255) as i8).collect();
    let x = Activations::from_quantized(&values, ROWS, INPUTS, &[0.5; ROWS]);
    let layer = PackedI8::from_quantized(
        OUT,
        INPUTS,
        |o, k| ((o * 31 + k * 7) % 255) as i8,
        vec![0.25; OUT],
        Some(vec![1.0; OUT]),
    );
    (values, x, layer)
}

#[test]
fn a_layer_runs_the_kernels_it_is_given() {
    let (values, x, layer) = operands();
    // A plain integer product: what every kernel must give.
    let plain: Vec<i32> = (0..ROWS * OUT)
        .map(|i| {
            let (r, o) = (i / OUT, i % OUT);
            (0..INPUTS)
                .map(|k| i32::from(values[r * INPUTS + k]) * i32::from(layer.weight(o, k)))
                .sum()
        })
        .collect();
    let rust = &Kernels::REFERENCE;
    assert_eq!(product(rust, &x, &layer), plain);

    // One call a panel, with the same results.
    let made = calls(|| assert_eq!(product(COUNTING, &x, &layer), plain));
    assert_eq!((made.panels, made.dequantized), (layer.panels(), 0));
    let made = calls(|| assert_eq!(applied(COUNTING, &x, &layer), applied(rust, &x, &layer)));
    assert_eq!(made.panels, layer.panels());
    assert_eq!(made.dequantized, layer.panels());

    // A kernel's own sums are the products' (here, wrong ones: nothing checks them).
    assert_eq!(product(ONES, &x, &layer), [1; ROWS * OUT]);
    let expected: f32 = (1.0 * 0.25) * 0.5 + 1.0;
    let ones = applied(ONES, &x, &layer);
    assert!(ones.iter().all(|v| v.to_bits() == expected.to_bits()));
}

#[test]
fn a_quantization_is_one_call_a_row() {
    let floats: Vec<f32> = (0..ROWS * INPUTS).map(|i| (i % 23) as f32 - 11.5).collect();
    let x = Matrix::new(&floats, INPUTS);
    let mut rust = Activations::default();
    rust.quantize(&Kernels::REFERENCE, x);
    let mut counted = Activations::default();
    let made = calls(|| counted.quantize(COUNTING, x));
    assert_eq!(made.quantized, ROWS);
    assert_eq!(counted.lanes(), rust.lanes());
    assert!((0..ROWS).all(|r| counted.scale(r).to_bits() == rust.scale(r).to_bits()));
}

#[test]
fn an_attention_is_two_products_a_head() {
    let (heads, tokens, dim) = (2, 64, 64);
    let q: Vec<f32> = (0..tokens * dim).map(|i| (i % 13) as f32 - 6.0).collect();
    let q = Matrix::new(&q, dim);
    let input = Attention {
        q,
        k: q,
        v: q,
        bias: &vec![0.0; heads * tokens * tokens],
        heads,
    };
    let mut out = vec![0.0; tokens * dim];
    let mut scratch = AttentionScratch::new(tokens, dim / heads);
    let made = calls(|| int8::attention(COUNTING, &input, &mut scratch, &mut out));
    // 4 panels of keys, 2 of values (32 values a head).
    assert_eq!(made.panels, heads * (4 + 2));
    // Its queries and its probabilities, a row a token.
    assert_eq!(made.quantized, heads * 2 * tokens);
}

/// The only test here that installs kernels, which are the process's: the others are given theirs.
#[test]
fn the_kernels_are_the_ones_installed_or_the_reference() {
    let (_, x, layer) = operands();
    let panels = || calls(|| drop(product(&int8::kernels(), &x, &layer))).panels;
    assert!(!int8::installed());
    assert_eq!(panels(), 0);
    int8::install(Some(*COUNTING));
    assert!(int8::installed());
    assert_eq!(panels(), layer.panels());
    int8::install(None);
    assert!(!int8::installed());
    assert_eq!(panels(), 0);
}
