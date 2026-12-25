//! The weights' file (safetensors): its tensors, read one by one.

use std::io::{Read, Seek};

use femtochess_bounded::Source;
use femtochess_nn::Packed;
use femtochess_nn::int8::PackedI8;
use serde_json::{Map, Value};

use crate::layers::{Layer, Norm, Token};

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

/// A tensor of a weights file.
#[derive(Clone, Debug, PartialEq)]
pub enum Tensor {
    F32(Vec<usize>, Vec<f32>),
    I8(Vec<usize>, Vec<i8>),
}

impl Tensor {
    pub(crate) fn dtype(&self) -> &'static str {
        match self {
            Tensor::F32(..) => "F32",
            Tensor::I8(..) => "I8",
        }
    }

    pub(crate) fn shape(&self) -> &[usize] {
        match self {
            Tensor::F32(shape, _) | Tensor::I8(shape, _) => shape,
        }
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        match self {
            Tensor::F32(_, v) => v.iter().flat_map(|x| x.to_le_bytes()).collect(),
            Tensor::I8(_, v) => v.iter().map(|&x| x as u8).collect(),
        }
    }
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
    pub(crate) bytes: Vec<u8>,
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

    pub(crate) fn get(&mut self, name: &str, shape: &[usize]) -> Result<Vec<f32>, LoadError> {
        self.read(name, shape)?;
        Ok(self.floats())
    }

    pub(crate) fn floats(&self) -> Vec<f32> {
        self.bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect()
    }

    /// The f32 at `i` in the last tensor read.
    pub(crate) fn float(&self, i: usize) -> f32 {
        f32::from_le_bytes(self.bytes.as_chunks::<4>().0[i])
    }

    /// The type of a tensor (`F32`, `I8`).
    pub(crate) fn dtype(&self, name: &str) -> Result<&str, LoadError> {
        self.header
            .get(name)
            .and_then(|info| info["dtype"].as_str())
            .ok_or_else(|| LoadError::Missing(name.to_string()))
    }

    /// Whether a tensor is in int8. Only where the file's metadata says so (`int8`): the scratch
    /// memory of a pass is made from it.
    pub(crate) fn is_int8(&self, name: &str, int8: bool) -> Result<bool, LoadError> {
        match (self.dtype(name)? == "I8", int8) {
            (true, false) => Err(LoadError::Format(format!(
                "`{name}` is in int8, which the metadata does not say"
            ))),
            (is_int8, _) => Ok(is_int8),
        }
    }

    /// Reads a float32 tensor's bytes into `self.bytes`, after checking its type and shape.
    pub(crate) fn read(&mut self, name: &str, shape: &[usize]) -> Result<(), LoadError> {
        self.read_typed(name, shape, "F32", 4)
    }

    /// Reads a tensor's bytes into `self.bytes`, after checking its type and shape.
    pub(crate) fn read_typed(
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

    /// An int8 layer from a file: its weights `name` (int8, `out × inputs`) and their scales
    /// `name_scale`, the bias given.
    pub(crate) fn int8(
        &mut self,
        name: &str,
        out: usize,
        inputs: usize,
        bias: Option<Vec<f32>>,
    ) -> Result<PackedI8, LoadError> {
        let scales = self.get(&format!("{name}_scale"), &[out])?;
        self.read_typed(name, &[out, inputs], "I8", 1)?;
        let bytes = &self.bytes;
        Ok(PackedI8::from_quantized(
            out,
            inputs,
            |o, k| bytes[o * inputs + k] as i8,
            scales,
            bias,
        ))
    }

    /// A layer `prefix.weight` of `out × inputs`, with `prefix.bias` if `bias`: int8 when the
    /// file's is, quantized when `int8` asks for it, else f32 in panels.
    pub(crate) fn layer(
        &mut self,
        prefix: &str,
        out: usize,
        inputs: usize,
        bias: bool,
        int8: bool,
    ) -> Result<Layer, LoadError> {
        let b = if bias {
            Some(self.get(&format!("{prefix}.bias"), &[out])?)
        } else {
            None
        };
        let name = format!("{prefix}.weight");
        if self.is_int8(&name, int8)? {
            return Ok(Layer::I8(self.int8(&name, out, inputs, b)?));
        }
        self.read(&name, &[out, inputs])?;
        Ok(if int8 {
            Layer::I8(PackedI8::quantize(out, inputs, b, |o, k| {
                self.float(o * inputs + k)
            }))
        } else {
            Layer::F32(Packed::from_le_bytes(&self.bytes, out, b))
        })
    }

    pub(crate) fn norm(&mut self, prefix: &str, dim: usize, rms: bool) -> Result<Norm, LoadError> {
        Ok(Norm {
            weight: self.get(&format!("{prefix}.weight"), &[dim])?,
            bias: if rms {
                None
            } else {
                Some(self.get(&format!("{prefix}.bias"), &[dim])?)
            },
        })
    }

    /// The query, key and value layers, from the attention's `in_proj_weight` (`3d × d`).
    pub(crate) fn qkv(
        &mut self,
        prefix: &str,
        d: usize,
        int8: bool,
    ) -> Result<[Layer; 3], LoadError> {
        let name = format!("{prefix}.in_proj_weight");
        if self.is_int8(&name, int8)? {
            let scales = self.get(&format!("{name}_scale"), &[3 * d])?;
            self.read_typed(&name, &[3 * d, d], "I8", 1)?;
            let bytes = &self.bytes;
            return Ok([0, 1, 2].map(|i| {
                Layer::I8(PackedI8::from_quantized(
                    d,
                    d,
                    |o, k| bytes[(i * d + o) * d + k] as i8,
                    scales[i * d..][..d].to_vec(),
                    None,
                ))
            }));
        }
        self.read(&name, &[3 * d, d])?;
        Ok([0, 1, 2].map(|i| {
            if int8 {
                Layer::I8(PackedI8::quantize(d, d, None, |o, k| {
                    self.float((i * d + o) * d + k)
                }))
            } else {
                Layer::F32(Packed::from_le_bytes(
                    &self.bytes[i * d * d * 4..][..d * d * 4],
                    d,
                    None,
                ))
            }
        }))
    }

    /// The token projection (`out × inputs`, the planes' `width` inputs first).
    pub(crate) fn token(
        &mut self,
        out: usize,
        inputs: usize,
        width: usize,
        int8: bool,
    ) -> Result<Token, LoadError> {
        let bias = self.get("token_projection.bias", &[out])?;
        let split = "token_projection.planes.weight";
        if self.header.contains_key(split) && self.is_int8(split, int8)? {
            let planes = self.int8(split, out, width, None)?;
            let elo = self.int8(
                "token_projection.elo.weight",
                out,
                inputs - width,
                Some(bias),
            )?;
            return Ok(Token::I8 { planes, elo });
        }
        self.read("token_projection.weight", &[out, inputs])?;
        Ok(if int8 {
            let planes = PackedI8::quantize(out, width, None, |o, k| self.float(o * inputs + k));
            let elo = PackedI8::quantize(out, inputs - width, Some(bias), |o, k| {
                self.float(o * inputs + width + k)
            });
            Token::I8 { planes, elo }
        } else {
            Token::F32(Packed::from_le_bytes(&self.bytes, out, Some(bias)))
        })
    }
}
