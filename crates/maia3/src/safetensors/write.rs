//! Writing a network: an int8 weights file, made on the PC and read by the board.

use std::collections::BTreeMap;
use std::io::{self, Write};

use femtochess_nn::Packed;
use femtochess_nn::int8::PackedI8;

use crate::config::INT8_KEY;
use crate::layers::{Layer, Norm, Token};
use crate::layout::{FloatsAt, LayerAt, Layout, NormAt};
use crate::model::Model;

/// A tensor of a weights file: its shape and its values.
#[derive(Clone, Debug, PartialEq)]
pub enum Tensor {
    F32(Vec<usize>, Vec<f32>),
    I8(Vec<usize>, Vec<i8>),
}

impl Tensor {
    fn dtype(&self) -> &'static str {
        match self {
            Tensor::F32(..) => "F32",
            Tensor::I8(..) => "I8",
        }
    }

    fn shape(&self) -> &[usize] {
        match self {
            Tensor::F32(shape, _) | Tensor::I8(shape, _) => shape,
        }
    }

    fn bytes(&self) -> Vec<u8> {
        match self {
            Tensor::F32(_, v) => v.iter().flat_map(|x| x.to_le_bytes()).collect(),
            Tensor::I8(_, v) => v.iter().map(|x| x.cast_unsigned()).collect(),
        }
    }
}

/// The tensors collected so far, with their names.
#[derive(Default)]
struct Tensors(Vec<(String, Tensor)>);

impl Tensors {
    fn floats(&mut self, at: &FloatsAt, values: &[f32]) {
        let tensor = Tensor::F32(at.shape.clone(), values.to_vec());
        self.0.push((at.name.clone(), tensor));
    }

    fn bias(&mut self, at: &LayerAt, bias: Option<&[f32]>) {
        if let (Some(at), Some(bias)) = (&at.bias, bias) {
            self.floats(at, bias);
        }
    }

    /// Layers in f32, one above the other in one tensor.
    fn packed(&mut self, at: &LayerAt, layers: &[&Packed]) {
        let weights = layers.iter().flat_map(|l| {
            (0..l.out()).flat_map(move |o| (0..l.inputs()).map(move |k| l.weight(o, k)))
        });
        let tensor = Tensor::F32(vec![at.out, at.inputs], weights.collect());
        self.0.push((at.name.clone(), tensor));
    }

    /// Layers in int8, one above the other in one tensor, and their scales.
    fn packed_i8(&mut self, at: &LayerAt, layers: &[&PackedI8]) {
        let weights = layers.iter().flat_map(|l| {
            (0..l.out()).flat_map(move |o| (0..l.inputs()).map(move |k| l.weight(o, k)))
        });
        let tensor = Tensor::I8(vec![at.out, at.inputs], weights.collect());
        self.0.push((at.name.clone(), tensor));
        let scales: Vec<f32> = layers.iter().flat_map(|l| l.scales()).copied().collect();
        self.floats(&at.scales(), &scales);
    }

    fn layer(&mut self, at: &LayerAt, layer: &Layer) {
        match layer {
            Layer::F32(layer) => {
                self.packed(at, &[layer]);
                self.bias(at, layer.bias());
            }
            Layer::I8(layer) => {
                self.packed_i8(at, &[layer]);
                self.bias(at, layer.bias());
            }
        }
    }

    /// The query, key and value layers, which were read from one tensor: of one type.
    fn qkv(&mut self, at: &LayerAt, layers: [&Layer; 3]) {
        let (mut floats, mut int8) = (Vec::new(), Vec::new());
        for layer in layers {
            match layer {
                Layer::F32(layer) => floats.push(layer),
                Layer::I8(layer) => int8.push(layer),
            }
        }
        if int8.is_empty() {
            self.packed(at, &floats);
        } else {
            self.packed_i8(at, &int8);
        }
    }

    fn norm(&mut self, at: &NormAt, norm: &Norm) {
        self.floats(&at.weight, &norm.weight);
        if let (Some(at), Some(bias)) = (&at.bias, &norm.bias) {
            self.floats(at, bias);
        }
    }
}

impl Model {
    /// The tensors of the network as a weights file holds them, under PyTorch's names: an int8
    /// layer's weights as `I8`, with their scales as `F32` under the same name and `_scale`
    /// (`….weight_scale`), the rest `F32`. The token projection in int8 is two layers,
    /// `token_projection.planes` and `token_projection.elo`; the ponder head, which FemtoChess
    /// does not read, is left out.
    pub fn tensors(&self) -> Vec<(String, Tensor)> {
        let at = Layout::of(&self.cfg, self.int8);
        let mut out = Tensors::default();
        out.floats(&at.elo_low, &self.elo_low);
        out.floats(&at.elo_high, &self.elo_high);
        match &self.token {
            Token::F32(token) => {
                out.packed(&at.token.whole, &[token]);
                out.bias(&at.token.whole, token.bias());
            }
            Token::I8 { planes, elo } => {
                out.packed_i8(&at.token.planes, &[planes]);
                out.packed_i8(&at.token.elo, &[elo]);
                out.bias(&at.token.elo, elo.bias());
            }
        }
        out.layer(&at.gab_shared, &self.gab_shared);
        for (at, block) in at.blocks.iter().zip(&self.blocks) {
            out.qkv(&at.qkv, [&block.q, &block.k, &block.v]);
            out.layer(&at.out_proj, &block.out_proj);
            if let (Some(at), Some(sm1)) = (&at.per_square, &block.gab.per_square) {
                out.layer(at, sm1);
            }
            out.layer(&at.sm2, &block.gab.sm2);
            out.norm(&at.ln1, &block.gab.ln1);
            out.layer(&at.sm3, &block.gab.sm3);
            out.norm(&at.ln2, &block.gab.ln2);
            out.layer(&at.lin1, &block.lin1);
            out.layer(&at.lin2, &block.lin2);
            out.norm(&at.norm1, &block.norm1);
            out.norm(&at.norm2, &block.norm2);
        }
        out.norm(&at.final_norm, &self.final_norm);
        out.norm(&at.last_norm, &self.last_norm);
        out.layer(&at.value_hid, &self.value_hid);
        out.layer(&at.value, &self.value);
        out.layer(&at.sq_from, &self.sq_from);
        out.layer(&at.sq_to, &self.sq_to);
        out.floats(&at.promo, &self.promo);
        out.0
    }

    /// Writes the network as a safetensors file (the int8 network: an int8 weights file, some
    /// 5 MB for Maia-3 5M), its architecture and its int8 parts in the metadata.
    pub fn write_safetensors<W: Write>(&self, dest: &mut W) -> io::Result<()> {
        let mut tensors = self.tensors();
        tensors.sort_by(|a, b| a.0.cmp(&b.0));
        // Sorted, so that the same network always makes the same file.
        let mut sorted: BTreeMap<String, String> = self
            .metadata
            .iter()
            .filter(|(k, _)| k.as_str() != INT8_KEY)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        if self.int8.any() {
            sorted.insert(INT8_KEY.into(), self.int8.to_names());
            sorted.insert(
                "quantization".into(),
                "int8 weights per output channel, symmetric (scale = absmax / 127)".into(),
            );
        }
        let meta: serde_json::Map<String, serde_json::Value> =
            sorted.into_iter().map(|(k, v)| (k, v.into())).collect();
        let mut header = serde_json::Map::new();
        header.insert("__metadata__".into(), meta.into());
        let mut offset = 0usize;
        let data: Vec<Vec<u8>> = tensors.iter().map(|(_, t)| t.bytes()).collect();
        for ((name, tensor), bytes) in tensors.iter().zip(&data) {
            header.insert(
                name.clone(),
                serde_json::json!({
                    "dtype": tensor.dtype(),
                    "shape": tensor.shape(),
                    "data_offsets": [offset, offset + bytes.len()],
                }),
            );
            offset += bytes.len();
        }
        let mut header = serde_json::to_vec(&header).map_err(io::Error::other)?;
        // The data 8-byte aligned, as safetensors recommends.
        header.resize(header.len().next_multiple_of(8), b' ');
        dest.write_all(&(header.len() as u64).to_le_bytes())?;
        dest.write_all(&header)?;
        for bytes in &data {
            dest.write_all(bytes)?;
        }
        Ok(())
    }
}
