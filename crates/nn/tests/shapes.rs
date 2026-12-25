//! Shapes that do not fit together are refused, whatever the build: the firmware is a release one.

use std::panic::{AssertUnwindSafe, catch_unwind};

use femtochess_nn::int8::{
    self, Activations, AttentionScratch, Kernels, Lanes, PackedI8, Sums, dequantize_reference,
    panel_reference, quantize_row_reference,
};
use femtochess_nn::{
    Attention, Matrix, Packed, add_assign, attention, dot, layer_norm, linear, mean_rows, rms_norm,
    row_products,
};

const RUST: &Kernels = &Kernels::REFERENCE;

/// The value is not wanted: making it must have failed.
fn made<T>(_: T) {}

/// A call that must be refused, and what is wrong with it.
type Case<'a> = (&'a str, Box<dyn FnOnce() + 'a>);

fn all_refused(cases: Vec<Case>) {
    for (wrong, call) in cases {
        assert!(
            catch_unwind(AssertUnwindSafe(call)).is_err(),
            "taken: {wrong}"
        );
    }
}

#[test]
fn a_matrix_is_whole_rows() {
    let data = [0.0; 6];
    all_refused(vec![
        ("a row cut short", Box::new(|| made(Matrix::new(&data, 4)))),
        ("rows of nothing", Box::new(|| made(Matrix::new(&data, 0)))),
        (
            "columns past the row",
            Box::new(|| made(Matrix::new(&data, 3).columns(2, 2))),
        ),
        (
            "columns past the numbers",
            Box::new(|| made(Matrix::new(&data, 3).columns(usize::MAX, 2))),
        ),
        (
            "no column",
            Box::new(|| made(Matrix::new(&data, 3).columns(1, 0))),
        ),
    ]);
}

#[test]
fn layers_in_f32() {
    let layer = || Packed::new(&[0.0; 6], 2, Some(vec![0.0; 2]));
    all_refused(vec![
        (
            "weights cut short",
            Box::new(|| made(Packed::new(&[0.0; 5], 2, None))),
        ),
        (
            "no output",
            Box::new(|| made(Packed::new(&[0.0; 5], 0, None))),
        ),
        ("no weight", Box::new(|| made(Packed::new(&[], 2, None)))),
        (
            "a bias missing",
            Box::new(|| made(Packed::new(&[0.0; 6], 2, Some(vec![0.0])))),
        ),
        (
            "a float cut short",
            Box::new(|| made(Packed::from_le_bytes(&[0; 9], 2, None))),
        ),
        (
            "an input cut short",
            Box::new(|| layer().apply(&[0.0; 4], &mut [0.0; 2])),
        ),
        (
            "an output too short",
            Box::new(|| layer().apply(&[0.0; 6], &mut [0.0; 3])),
        ),
        (
            "an output too long",
            Box::new(|| layer().apply(&[0.0; 6], &mut [0.0; 6])),
        ),
        (
            "a plain product of other rows",
            Box::new(|| {
                let (x, w) = ([0.0; 4], [0.0; 6]);
                linear(Matrix::new(&x, 2), Matrix::new(&w, 3), None, &mut [0.0; 4]);
            }),
        ),
        (
            "a plain product's biases",
            Box::new(|| {
                let x = Matrix::new(&[0.0; 4], 2);
                linear(x, x, Some(&[0.0]), &mut [0.0; 4]);
            }),
        ),
    ]);
}

#[test]
fn vectors_and_norms() {
    all_refused(vec![
        (
            "a product of two lengths",
            Box::new(|| {
                dot(&[0.0; 2], &[0.0; 3]);
            }),
        ),
        (
            "products of rows, one too few",
            Box::new(|| {
                let x = Matrix::new(&[0.0; 4], 2);
                row_products(x, x, 1.0, &mut [0.0; 3]);
            }),
        ),
        (
            "a sum of two lengths",
            Box::new(|| add_assign(&mut [0.0; 3], &[0.0; 2])),
        ),
        (
            "a row cut short",
            Box::new(|| rms_norm(&mut [0.0; 3], &[0.0; 2], 0.0)),
        ),
        (
            "a row cut short",
            Box::new(|| layer_norm(&mut [0.0; 3], &[0.0; 2], &[0.0; 2], 0.0)),
        ),
        (
            "a bias missing",
            Box::new(|| layer_norm(&mut [0.0; 4], &[0.0; 2], &[0.0; 1], 0.0)),
        ),
        (
            "a row cut short",
            Box::new(|| mean_rows(&[0.0; 3], &mut [0.0; 2])),
        ),
        (
            "the mean of no row",
            Box::new(|| mean_rows(&[], &mut [0.0; 2])),
        ),
    ]);
}

#[test]
fn an_attention() {
    // 2 tokens of 2 heads of 2 values.
    let (tokens, dim, heads) = (2, 4, 2);
    let (data, biases) = ([0.0; 8], [0.0; 8]);
    let good = Attention {
        q: Matrix::new(&data, dim),
        k: Matrix::new(&data, dim),
        v: Matrix::new(&data, dim),
        bias: &biases,
        heads,
    };
    attention(&good, &mut [0.0; 2], &mut [0.0; 8]);
    let mut scratch = AttentionScratch::new(tokens, dim / heads);
    int8::attention(RUST, &good, &mut scratch, &mut [0.0; 8]);

    let short = Matrix::new(&data[..4], dim);
    let narrow = Matrix::new(&data[..4], 2);
    let wrong = [
        ("keys of one token", Attention { k: short, ..good }),
        ("values of two numbers", Attention { v: narrow, ..good }),
        ("three heads", Attention { heads: 3, ..good }),
        ("no head", Attention { heads: 0, ..good }),
        (
            "a bias missing",
            Attention {
                bias: &biases[1..],
                ..good
            },
        ),
    ];
    for (what, input) in wrong {
        all_refused(vec![
            (
                what,
                Box::new(|| attention(&input, &mut [0.0; 2], &mut [0.0; 8])),
            ),
            (
                what,
                Box::new(|| int8::attention(RUST, &input, &mut scratch, &mut [0.0; 8])),
            ),
        ]);
    }
    all_refused(vec![
        (
            "an output too short",
            Box::new(|| attention(&good, &mut [0.0; 2], &mut [0.0; 7])),
        ),
        (
            "scratch too short",
            Box::new(|| attention(&good, &mut [0.0; 1], &mut [0.0; 8])),
        ),
        (
            "an output too short in int8",
            Box::new(|| {
                let mut scratch = AttentionScratch::new(tokens, dim / heads);
                int8::attention(RUST, &good, &mut scratch, &mut [0.0; 7]);
            }),
        ),
        (
            "no scratch in int8",
            Box::new(|| {
                int8::attention(RUST, &good, &mut AttentionScratch::default(), &mut [0.0; 8]);
            }),
        ),
    ]);
}

#[test]
fn layers_in_int8() {
    let layer = || PackedI8::quantize(2, 3, Some(vec![0.0; 2]), |_, _| 1.0);
    let rows = |rows: usize, cols: usize| {
        Activations::from_quantized(&vec![0; rows * cols], rows, cols, &vec![1.0; rows])
    };
    let sums = |rows: usize| vec![Sums::default(); rows];
    layer().apply(RUST, &rows(2, 3), &mut [0.0; 4], &mut sums(2));
    all_refused(vec![
        (
            "a bias missing",
            Box::new(|| made(PackedI8::quantize(2, 3, Some(vec![0.0]), |_, _| 1.0))),
        ),
        (
            "a scale missing",
            Box::new(|| made(PackedI8::from_quantized(2, 3, |_, _| 1, vec![1.0], None))),
        ),
        (
            "other outputs than its biases",
            Box::new(|| layer().quantize_into(3, 3, |_, _| 1.0)),
        ),
        (
            "a value missing",
            Box::new(|| made(Activations::from_quantized(&[0; 5], 2, 3, &[1.0; 2]))),
        ),
        (
            "a row's scale missing",
            Box::new(|| made(Activations::from_quantized(&[0; 6], 2, 3, &[1.0]))),
        ),
        (
            "rows of other inputs",
            Box::new(|| layer().apply(RUST, &rows(2, 4), &mut [0.0; 4], &mut sums(2))),
        ),
        (
            "an output too short",
            Box::new(|| layer().apply(RUST, &rows(2, 3), &mut [0.0; 3], &mut sums(2))),
        ),
        (
            "scratch too short",
            Box::new(|| layer().apply(RUST, &rows(2, 3), &mut [0.0; 4], &mut sums(1))),
        ),
        (
            "sums of other inputs",
            Box::new(|| layer().for_each_sum(RUST, &rows(2, 4), &mut sums(2), |_, _, _| {})),
        ),
    ]);
}

#[test]
fn the_reference_kernels() {
    let lanes = |n: usize| vec![Lanes::default(); n];
    let sums = vec![Sums::default(); 2];
    all_refused(vec![
        (
            "a panel cut short",
            Box::new(|| panel_reference(&lanes(2), &lanes(17), &mut sums.clone())),
        ),
        (
            "rows of other blocks",
            Box::new(|| panel_reference(&lanes(3), &lanes(16), &mut sums.clone())),
        ),
        (
            "a row too short",
            Box::new(|| {
                quantize_row_reference(&[0.0; 17], &mut lanes(1));
            }),
        ),
        (
            "more outputs than lanes",
            Box::new(|| {
                dequantize_reference(&sums, &[1.0; 17], &[1.0; 2], &[0.0; 17], &mut [0.0; 34], 17);
            }),
        ),
        (
            "a bias missing",
            Box::new(|| {
                dequantize_reference(&sums, &[1.0; 3], &[1.0; 2], &[0.0; 2], &mut [0.0; 6], 3);
            }),
        ),
        (
            "a row's scale missing",
            Box::new(|| {
                dequantize_reference(&sums, &[1.0; 3], &[1.0], &[0.0; 3], &mut [0.0; 6], 3);
            }),
        ),
        (
            "an output too short",
            Box::new(|| {
                dequantize_reference(&sums, &[1.0; 3], &[1.0; 2], &[0.0; 3], &mut [0.0; 5], 3);
            }),
        ),
    ]);
}
