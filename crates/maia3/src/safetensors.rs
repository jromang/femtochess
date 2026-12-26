//! The weights' file (safetensors): its tensors, read one by one, and written for the PC's tools
//! (the `builder` feature).

// Outside data: a number keeps its value.
#![cfg_attr(
    not(test),
    warn(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss
    )
)]

use std::array;
use std::io::{Read, Seek};

use femtochess_bounded::Source;
use femtochess_nn::Packed;
use femtochess_nn::int8::PackedI8;
use serde_json::{Map, Value};

use crate::layers::{Layer, Norm, Token};
use crate::layout::{FloatsAt, LayerAt, NormAt, TokenAt};

#[cfg(feature = "builder")]
mod write;
#[cfg(feature = "builder")]
pub use write::Tensor;

/// Why weights could not be loaded.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum LoadError {
    #[error("Maia-3 weights: {0}")]
    Read(#[from] femtochess_bounded::Error),
    #[error("Maia-3 weights: their header: {0}")]
    Header(#[from] serde_json::Error),
    #[error("Maia-3 weights: {0}")]
    Format(String),
    /// A size of the architecture that no network has.
    #[error("Maia-3 weights: {what} of {value}")]
    Size { what: &'static str, value: usize },
    #[error("Maia-3 weights: {dim} values a square do not divide into {heads} heads")]
    Heads { dim: usize, heads: usize },
    /// A file cut short, or tensors that share their bytes, which could ask for any memory.
    #[error("Maia-3 weights: tensors longer than the file together")]
    Longer,
    #[error("Maia-3 weights: tensor `{0}` missing")]
    Missing(String),
    #[error("Maia-3 weights: `{name}` is {found:?}, expected {expected:?}")]
    Shape {
        name: String,
        expected: Vec<usize>,
        found: Vec<usize>,
    },
}

/// The longest safetensors header read: 201 tensors take 21 KB, and its JSON grows tenfold in memory.
const LONGEST_HEADER: usize = 256 * 1024;

/// Reads tensors one by one from a safetensors stream, so that loading never holds more than
/// the weights plus one tensor's bytes (the board has 32 MB of PSRAM).
pub(crate) struct Reader<R> {
    source: Source<R>,
    header: Map<String, Value>,
    data_start: u64,
    /// The bytes of data that no tensor read so far accounts for.
    left: u64,
    /// The last tensor read.
    bytes: Vec<u8>,
}

impl<R: Read + Seek> Reader<R> {
    /// Reads the header: the reader of its tensors, and the file's metadata.
    pub(crate) fn open(source: R) -> Result<(Reader<R>, Map<String, Value>), LoadError> {
        let mut source = Source::new(source)?;
        let length = source.u64()?;
        let header = source.bytes("their header", length, LONGEST_HEADER)?;
        let mut header: Map<String, Value> = serde_json::from_slice(&header)?;
        let metadata = match header.remove("__metadata__") {
            Some(Value::Object(metadata)) => metadata,
            _ => Map::new(),
        };
        let reader = Reader {
            header,
            data_start: source.at(),
            left: source.left(),
            source,
            bytes: Vec::new(),
        };
        Ok((reader, metadata))
    }

    pub(crate) fn floats(&mut self, at: &FloatsAt) -> Result<Vec<f32>, LoadError> {
        self.read(&at.name, &at.shape, "F32", 4)?;
        let (floats, _) = self.bytes.as_chunks::<4>();
        Ok(floats.iter().map(|b| f32::from_le_bytes(*b)).collect())
    }

    /// The f32 at `i` in the last tensor read.
    fn float(&self, i: usize) -> f32 {
        f32::from_le_bytes(self.bytes.as_chunks::<4>().0[i])
    }

    /// The type of a tensor (`F32`, `I8`).
    fn dtype(&self, name: &str) -> Result<&str, LoadError> {
        self.header
            .get(name)
            .and_then(|info| info["dtype"].as_str())
            .ok_or_else(|| LoadError::Missing(name.to_string()))
    }

    /// Whether a tensor is in int8. Only where the file's metadata says so (`int8`): the scratch
    /// memory of a pass is made from it.
    fn is_int8(&self, at: &LayerAt) -> Result<bool, LoadError> {
        match (self.dtype(&at.name)? == "I8", at.int8) {
            (true, false) => Err(LoadError::Format(format!(
                "`{}` is in int8, which the metadata does not say",
                at.name
            ))),
            (is_int8, _) => Ok(is_int8),
        }
    }

    /// Reads a tensor's bytes into `self.bytes`, after checking its type and shape.
    fn read(
        &mut self,
        name: &str,
        shape: &[usize],
        dtype: &str,
        size: usize,
    ) -> Result<(), LoadError> {
        let info = self
            .header
            .get(name)
            .ok_or_else(|| LoadError::Missing(name.to_string()))?;
        if info["dtype"] != dtype {
            return Err(LoadError::Format(format!("`{name}` is not {dtype}")));
        }
        let found: Vec<usize> = info["shape"]
            .as_array()
            .map(|dims| {
                dims.iter()
                    .map(|d| d.as_u64().and_then(|d| usize::try_from(d).ok()))
                    .map(|d| d.unwrap_or(usize::MAX))
                    .collect()
            })
            .unwrap_or_default();
        if found != shape {
            return Err(LoadError::Shape {
                name: name.into(),
                expected: shape.into(),
                found,
            });
        }
        let offsets = info["data_offsets"].as_array();
        let (Some(begin), Some(end)) = (
            offsets
                .and_then(|o| o.first())
                .and_then(serde_json::Value::as_u64),
            offsets
                .and_then(|o| o.get(1))
                .and_then(serde_json::Value::as_u64),
        ) else {
            return Err(LoadError::Format(format!("`{name}` has no offsets")));
        };
        // Each side of the shape is the architecture's, which was checked: 2^12 or so.
        let expected = shape
            .iter()
            .chain([&size])
            .try_fold(1u64, |product, &side| product.checked_mul(side as u64));
        let len = end.checked_sub(begin);
        let (Some(len), true) = (len, len == expected) else {
            return Err(LoadError::Format(format!("`{name}` has a wrong size")));
        };
        self.left = self.left.checked_sub(len).ok_or(LoadError::Longer)?;
        let at = self.data_start.checked_add(begin);
        self.source
            .seek(at.ok_or(femtochess_bounded::Error::CutShort)?)?;
        self.source
            .read_into(&mut self.bytes, "a tensor", len, usize::MAX)?;
        Ok(())
    }

    /// Its biases, for each of the `N` layers that share them.
    fn biases<const N: usize>(&mut self, at: &LayerAt) -> Result<[Option<Vec<f32>>; N], LoadError> {
        let bias = at.bias.as_ref().map(|b| self.floats(b)).transpose()?;
        let out = at.out / N;
        Ok(array::from_fn(|i| {
            bias.as_ref().map(|b| b[i * out..][..out].to_vec())
        }))
    }

    /// `N` layers whose int8 weights the file holds in one tensor, one above the other.
    fn stacked_int8<const N: usize>(&mut self, at: &LayerAt) -> Result<[PackedI8; N], LoadError> {
        let mut biases = self.biases::<N>(at)?;
        let scales = self.floats(&at.scales())?;
        self.read(&at.name, &[at.out, at.inputs], "I8", 1)?;
        let (out, inputs, bytes) = (at.out / N, at.inputs, &self.bytes);
        Ok(array::from_fn(|i| {
            PackedI8::from_quantized(
                out,
                inputs,
                |o, k| bytes[(i * out + o) * inputs + k].cast_signed(),
                scales[i * out..][..out].to_vec(),
                biases[i].take(),
            )
        }))
    }

    /// `N` layers whose weights the file holds in one tensor, one above the other: in int8 when
    /// the file's are, quantized when the network computes them in int8, else in f32 panels.
    pub(crate) fn stacked<const N: usize>(
        &mut self,
        at: &LayerAt,
    ) -> Result<[Layer; N], LoadError> {
        if self.is_int8(at)? {
            return Ok(self.stacked_int8(at)?.map(Layer::I8));
        }
        let mut biases = self.biases::<N>(at)?;
        let (out, inputs) = (at.out / N, at.inputs);
        self.read(&at.name, &[at.out, inputs], "F32", 4)?;
        Ok(array::from_fn(|i| {
            let bias = biases[i].take();
            if at.int8 {
                let first = i * out;
                Layer::I8(PackedI8::quantize(out, inputs, bias, |o, k| {
                    self.float((first + o) * inputs + k)
                }))
            } else {
                let bytes = out * inputs * 4;
                Layer::F32(Packed::from_le_bytes(
                    &self.bytes[i * bytes..][..bytes],
                    out,
                    bias,
                ))
            }
        }))
    }

    pub(crate) fn layer(&mut self, at: &LayerAt) -> Result<Layer, LoadError> {
        let [layer] = self.stacked(at)?;
        Ok(layer)
    }

    pub(crate) fn norm(&mut self, at: &NormAt) -> Result<Norm, LoadError> {
        Ok(Norm {
            weight: self.floats(&at.weight)?,
            bias: at.bias.as_ref().map(|b| self.floats(b)).transpose()?,
        })
    }

    /// The token projection: the file's two int8 layers, or its whole one, split when the network
    /// computes it in int8 (the planes' inputs come first).
    pub(crate) fn token(&mut self, at: &TokenAt) -> Result<Token, LoadError> {
        if self.header.contains_key(&at.planes.name) && self.is_int8(&at.planes)? {
            let [planes] = self.stacked_int8(&at.planes)?;
            let [elo] = self.stacked_int8(&at.elo)?;
            return Ok(Token::I8 { planes, elo });
        }
        let LayerAt { out, inputs, .. } = at.whole;
        let [bias] = self.biases::<1>(&at.whole)?;
        self.read(&at.whole.name, &[out, inputs], "F32", 4)?;
        Ok(if at.whole.int8 {
            let first = at.planes.inputs;
            Token::I8 {
                planes: PackedI8::quantize(out, first, None, |o, k| self.float(o * inputs + k)),
                elo: PackedI8::quantize(out, at.elo.inputs, bias, |o, k| {
                    self.float(o * inputs + first + k)
                }),
            }
        } else {
            Token::F32(Packed::from_le_bytes(&self.bytes, out, bias))
        })
    }
}
