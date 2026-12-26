//! The kernels of `nn`, on operands of Maia-3 5M's shapes (64 squares, 256 values each, 8 heads)
//! drawn from a seed.

use std::hint::black_box;

use femtochess_nn::int8::{self, Activations, AttentionScratch, Kernels, PackedI8, Sums};
use femtochess_nn::{Attention, Matrix, Packed};
use femtochess_random::Xorshift32;

use crate::{Case, Needs};

const TOKENS: usize = 64;
const DIM: usize = 256;
const HEADS: usize = 8;

fn draw(seed: u32, count: usize) -> Vec<f32> {
    let mut random = Xorshift32::after(seed);
    let mut next = || random.draw() as f32 / u32::MAX as f32 - 0.5;
    (0..count).map(|_| next()).collect()
}

pub(crate) fn cases() -> Vec<Case> {
    let case = |name: &str, prepare: fn() -> crate::Round| {
        Case::new(name, Needs::Nothing, move || Ok(prepare()))
    };
    vec![
        case("nn/product f32", || {
            let layer = Packed::new(&draw(1, DIM * DIM), DIM, Some(draw(2, DIM)));
            let (x, mut y) = (draw(3, TOKENS * DIM), vec![0.0; TOKENS * DIM]);
            Box::new(move || {
                layer.apply(black_box(&x), &mut y);
                black_box(&y);
                Ok(())
            })
        }),
        case("nn/product int8", || {
            let w = draw(1, DIM * DIM);
            let layer = PackedI8::quantize(DIM, DIM, Some(draw(2, DIM)), |o, k| w[o * DIM + k]);
            let (x, mut y) = (draw(3, TOKENS * DIM), vec![0.0; TOKENS * DIM]);
            let mut quantized = Activations::with_capacity(TOKENS, DIM);
            let mut sums = vec![Sums::default(); TOKENS];
            Box::new(move || {
                let kernels = &Kernels::REFERENCE;
                quantized.quantize(kernels, Matrix::new(black_box(&x), DIM));
                layer.apply(kernels, &quantized, &mut y, &mut sums);
                black_box(&y);
                Ok(())
            })
        }),
        case("nn/attention f32", || {
            let operands = Operands::new();
            let (mut scores, mut out) = (vec![0.0; TOKENS], vec![0.0; TOKENS * DIM]);
            Box::new(move || {
                femtochess_nn::attention(black_box(&operands.view()), &mut scores, &mut out);
                black_box(&out);
                Ok(())
            })
        }),
        case("nn/attention int8", || {
            let operands = Operands::new();
            let mut scratch = AttentionScratch::new(TOKENS, DIM / HEADS);
            let mut out = vec![0.0; TOKENS * DIM];
            Box::new(move || {
                let input = operands.view();
                int8::attention(
                    &Kernels::REFERENCE,
                    black_box(&input),
                    &mut scratch,
                    &mut out,
                );
                black_box(&out);
                Ok(())
            })
        }),
        case("nn/activations", || {
            let (x, weight, bias) = (draw(1, TOKENS * DIM), draw(2, DIM), draw(3, DIM));
            Box::new(move || {
                let mut y = black_box(&x).clone();
                femtochess_nn::rms_norm(&mut y, &weight, 1e-6);
                femtochess_nn::layer_norm(&mut y, &weight, &bias, 1e-6);
                femtochess_nn::gelu(&mut y);
                for row in y.as_chunks_mut::<DIM>().0 {
                    femtochess_nn::softmax(row);
                }
                black_box(&y);
                Ok(())
            })
        }),
    ]
}

/// What an attention computes from.
struct Operands {
    q: Vec<f32>,
    k: Vec<f32>,
    v: Vec<f32>,
    bias: Vec<f32>,
}

impl Operands {
    fn new() -> Operands {
        Operands {
            q: draw(1, TOKENS * DIM),
            k: draw(2, TOKENS * DIM),
            v: draw(3, TOKENS * DIM),
            bias: draw(4, HEADS * TOKENS * TOKENS),
        }
    }

    fn view(&self) -> Attention<'_> {
        Attention {
            q: Matrix::new(&self.q, DIM),
            k: Matrix::new(&self.k, DIM),
            v: Matrix::new(&self.v, DIM),
            bias: &self.bias,
            heads: HEADS,
        }
    }
}
