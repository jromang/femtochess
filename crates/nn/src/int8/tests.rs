use super::*;
use crate::{Attention, Matrix};

const RUST: &Kernels = &Kernels::REFERENCE;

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
    w.for_each_sum(RUST, x, &mut scratch, |r, o, s| y[r * w.out() + o] = s);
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
                p.panel_product(RUST, &a, p.panels() - 1, &mut scratch);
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
    let matrix = Matrix::new(&x, inputs);
    crate::linear(matrix, Matrix::new(&w, inputs), Some(&b), &mut plain);
    let layer = PackedI8::quantize(out, inputs, Some(b), |o, k| w[o * inputs + k]);
    let mut a = Activations::with_capacity(rows, inputs);
    a.quantize(RUST, matrix);
    let mut y = vec![0.0; rows * out];
    layer.apply(RUST, &a, &mut y, &mut vec![Sums::default(); rows]);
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
    let input = Attention {
        q: Matrix::new(&q, dim),
        k: Matrix::new(&k, dim),
        v: Matrix::new(&v, dim),
        bias: &bias,
        heads,
    };
    let mut want = vec![0.0; tokens * dim];
    crate::attention(&input, &mut [0.0; 64], &mut want);
    let mut got = vec![0.0; tokens * dim];
    let mut scratch = AttentionScratch::new(tokens, dim / heads);
    attention(RUST, &input, &mut scratch, &mut got);
    let worst = want
        .iter()
        .zip(&got)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max);
    assert!(worst < 0.03, "{worst}");
    // The same again: nothing carried over from the last pass.
    let mut again = vec![0.0; tokens * dim];
    attention(RUST, &input, &mut scratch, &mut again);
    assert_eq!(got, again);
}
