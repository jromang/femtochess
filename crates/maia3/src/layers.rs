//! The network's layers, in f32 or in int8, and the scratch their int8 products take.

use femtochess_nn::int8::{Activations, AttentionScratch, Kernels, PackedI8, Sums};
use femtochess_nn::{self as nn, Matrix, Packed};

use crate::weights::Tensor;

/// Epsilon of PyTorch's `LayerNorm`.
pub(crate) const LN_EPS: f32 = 1e-5;
/// Epsilon of PyTorch's `RMSNorm(eps=None)` in float32.
const RMS_EPS: f32 = f32::EPSILON;

/// A fully connected layer: f32 weights in panels (the 4×6 kernel's), or int8 for the PIE.
#[derive(Debug)]
pub(crate) enum Layer {
    F32(Packed),
    I8(PackedI8),
}

impl Layer {
    /// `y = x · wᵀ + b`; an int8 layer quantizes `x` (each row with its scale) into `q` first.
    pub(crate) fn apply(&self, x: &[f32], y: &mut [f32], q: &mut Quantized) {
        match self {
            Layer::F32(layer) => layer.apply(x, y),
            Layer::I8(layer) => {
                q.x.quantize(&q.kernels, Matrix::new(x, layer.inputs()));
                layer.apply(&q.kernels, &q.x, y, &mut q.sums);
            }
        }
    }

    /// As [`Layer::apply`] on the input the last call quantized: `x` again.
    pub(crate) fn apply_again(&self, x: &[f32], y: &mut [f32], q: &mut Quantized) {
        match self {
            Layer::F32(layer) => layer.apply(x, y),
            Layer::I8(layer) => layer.apply(&q.kernels, &q.x, y, &mut q.sums),
        }
    }

    pub(crate) fn bytes_with_panel(&self, panel: usize) -> usize {
        match self {
            Layer::F32(layer) => layer.bytes_with_panel(panel),
            Layer::I8(layer) => layer.bytes(),
        }
    }

    pub(crate) fn bytes(&self) -> usize {
        match self {
            Layer::F32(layer) => layer.bytes(),
            Layer::I8(layer) => layer.bytes(),
        }
    }

    /// Its weights as a weights file holds them, under `prefix` (`prefix.weight`, its scales
    /// `prefix.weight_scale` if int8, `prefix.bias`).
    pub(crate) fn tensors(&self, prefix: &str, out: &mut Vec<(String, Tensor)>) {
        let bias = match self {
            Layer::F32(layer) => {
                let (o, k) = (layer.out(), layer.inputs());
                let w = (0..o * k).map(|i| layer.weight(i / k, i % k)).collect();
                out.push((format!("{prefix}.weight"), Tensor::F32(vec![o, k], w)));
                layer.bias()
            }
            Layer::I8(layer) => {
                int8_tensors(layer, &format!("{prefix}.weight"), out);
                layer.bias()
            }
        };
        if let Some(b) = bias {
            out.push((
                format!("{prefix}.bias"),
                Tensor::F32(vec![b.len()], b.to_vec()),
            ));
        }
    }
}

/// An int8 layer's weights and scales, as `name` (`I8`) and `name_scale` (`F32`).
pub(crate) fn int8_tensors(layer: &PackedI8, name: &str, out: &mut Vec<(String, Tensor)>) {
    let (o, k) = (layer.out(), layer.inputs());
    let w = (0..o * k).map(|i| layer.weight(i / k, i % k)).collect();
    out.push((name.to_string(), Tensor::I8(vec![o, k], w)));
    out.push((
        format!("{name}_scale"),
        Tensor::F32(vec![o], layer.scales().to_vec()),
    ));
}

/// The token projection.
#[derive(Debug)]
pub(crate) enum Token {
    /// One product over the squares' planes and the two Elo embeddings, as PyTorch's.
    F32(Packed),
    /// In int8, two products: the squares' planes (`planes`, rows of 0 and 1), and the two Elo
    /// embeddings with the bias (`elo`, the same row for every square: computed once, 1.6 M
    /// multiply-adds in all instead of 5.8 M). A row with both would share one scale: the planes'
    /// 1 would leave the embeddings (about 0.2) some 25 steps of int8, one for some 100 Elo
    /// (measured on the golden positions: three times the divergence from PyTorch).
    I8 { planes: PackedI8, elo: PackedI8 },
}

/// A block's normalisation: RMSNorm (weight) or LayerNorm (weight, bias).
#[derive(Debug)]
pub(crate) struct Norm {
    pub(crate) weight: Vec<f32>,
    pub(crate) bias: Option<Vec<f32>>,
}

impl Norm {
    pub(crate) fn apply(&self, x: &mut [f32]) {
        match &self.bias {
            None => nn::rms_norm(x, &self.weight, RMS_EPS),
            Some(bias) => nn::layer_norm(x, &self.weight, bias, LN_EPS),
        }
    }
}

/// The attention-bias generator of one block.
#[derive(Debug)]
pub(crate) struct Gab {
    pub(crate) per_square: Option<Layer>,
    pub(crate) sm2: Layer,
    pub(crate) ln1_w: Vec<f32>,
    pub(crate) ln1_b: Vec<f32>,
    pub(crate) sm3: Layer,
    pub(crate) ln2_w: Vec<f32>,
    pub(crate) ln2_b: Vec<f32>,
}

#[derive(Debug)]
pub(crate) struct Block {
    pub(crate) q: Layer,
    pub(crate) k: Layer,
    pub(crate) v: Layer,
    pub(crate) out_proj: Layer,
    pub(crate) gab: Gab,
    pub(crate) lin1: Layer,
    pub(crate) lin2: Layer,
    pub(crate) norm1: Norm,
    pub(crate) norm2: Norm,
}

/// The int8 network's scratch: a product's quantized input and its sums, the attention's, the
/// policy head's destination squares as a product's right operand, the token projection's Elo
/// row. Empty for the f32 network.
#[derive(Clone, Debug, Default)]
pub(crate) struct Quantized {
    /// The kernels of the pass: the ones installed as it starts.
    pub(crate) kernels: Kernels,
    pub(crate) x: Activations,
    pub(crate) sums: Vec<Sums>,
    pub(crate) attention: AttentionScratch,
    pub(crate) to: PackedI8,
    pub(crate) elo_in: Vec<f32>,
    pub(crate) elo_out: Vec<f32>,
}

impl Quantized {
    pub(crate) fn bytes(&self) -> usize {
        self.x.bytes()
            + self.sums.capacity() * std::mem::size_of::<Sums>()
            + self.attention.bytes()
            + self.to.bytes()
            + (self.elo_in.capacity() + self.elo_out.capacity()) * 4
    }
}
