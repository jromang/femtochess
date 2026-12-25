//! The Chessformer network: weights and forward pass.
//!
//! In f32, the reference checked against PyTorch by the golden tests and the default; or with
//! int8 weights and products ([`Int8`], #155), the arithmetic of the ESP32-P4's PIE
//! ([`femtochess_nn::int8`]), its normalisations, activations, softmax and residuals in f32.

use femtochess_nn::Packed;
use femtochess_nn::int8::PackedI8;
use std::collections::HashMap;
use std::fmt;
use std::io::{Read, Seek, Write};

use crate::config::INT8_KEY;
pub use crate::config::{Config, Int8};
use crate::encode::{PLANES, SQUARES};
pub use crate::forward::Workspace;
use crate::layers::{Block, Gab, Layer, Norm, Token, int8_tensors};
use crate::weights::Reader;
pub use crate::weights::{LoadError, Tensor};

/// Maia-3 weights.
pub struct Model {
    pub(crate) cfg: Config,
    pub(crate) int8: Int8,
    /// The architecture's metadata, as read (written again in an int8 file).
    pub(crate) metadata: HashMap<String, String>,
    pub(crate) elo_low: Vec<f32>,
    pub(crate) elo_high: Vec<f32>,
    pub(crate) token: Token,
    /// The attention-bias matrix shared by all blocks, as a layer from the generated values
    /// to the 64 × 64 square pairs.
    pub(crate) gab_shared: Layer,
    pub(crate) blocks: Vec<Block>,
    pub(crate) final_w: Vec<f32>,
    pub(crate) final_b: Vec<f32>,
    pub(crate) last_w: Vec<f32>,
    pub(crate) last_b: Vec<f32>,
    pub(crate) value_hid: Layer,
    pub(crate) value: Layer,
    pub(crate) sq_from: Layer,
    pub(crate) sq_to: Layer,
    pub(crate) promo: Vec<f32>,
}

impl fmt::Debug for Model {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Model")
            .field("cfg", &self.cfg)
            .field("int8", &self.int8)
            .finish_non_exhaustive()
    }
}

impl Model {
    /// Loads weights written by `tools/maia3/convert.py` (f32), or an int8 file written by
    /// [`Model::write_safetensors`].
    pub fn from_safetensors(bytes: &[u8]) -> Result<Model, LoadError> {
        Model::read_from(&mut std::io::Cursor::new(bytes))
    }

    /// Loads weights from a file or any seekable stream, one tensor at a time: the peak memory
    /// is the weights plus the largest tensor, not twice the file. An f32 file gives the f32
    /// network; an int8 file the int8 one.
    pub fn read_from<R: Read + Seek>(source: &mut R) -> Result<Model, LoadError> {
        Model::load(source, None)
    }

    /// Loads an f32 file with the parts `int8` asks for quantized while reading, tensor by
    /// tensor (the same network as the int8 file [`Model::write_safetensors`] makes of it).
    pub fn read_quantized<R: Read + Seek>(source: &mut R, int8: Int8) -> Result<Model, LoadError> {
        Model::load(source, Some(int8))
    }

    fn load<R: Read + Seek>(source: &mut R, quantize: Option<Int8>) -> Result<Model, LoadError> {
        let (mut r, metadata) = Reader::open(source)?;
        let meta: HashMap<String, String> = metadata
            .into_iter()
            .filter_map(|(k, v)| v.as_str().map(|v| (k, v.to_string())))
            .collect();
        let cfg = Config::from_metadata(&meta)?;
        let int8 = match (meta.get(INT8_KEY), quantize) {
            (Some(names), _) => Int8::from_names(names)
                .ok_or_else(|| LoadError::Format(format!("unknown int8 parts `{names}`")))?,
            (None, Some(int8)) => int8,
            (None, None) => Int8::NONE,
        };
        let q = int8;
        let (d, h, e) = (cfg.dim, cfg.head_dim, cfg.dim_emb);

        let mut blocks = Vec::with_capacity(cfg.blocks);
        for i in 0..cfg.blocks {
            let p = format!("transformer.layers.{i}");
            let a = format!("{p}.self_attn");
            let (sm2_in, per_square) = match cfg.gab_per_square {
                0 => (d, None),
                ps => (
                    SQUARES * ps,
                    Some(r.layer(&format!("{a}.sm1"), ps, d, true, q.gab)?),
                ),
            };
            let generated = cfg.heads * cfg.gab_gen;
            let [q_layer, k, v] = r.qkv(&format!("{a}.mha"), d, q.blocks)?;
            blocks.push(Block {
                q: q_layer,
                k,
                v,
                out_proj: r.layer(&format!("{a}.mha.out_proj"), d, d, false, q.blocks)?,
                gab: Gab {
                    per_square,
                    sm2: r.layer(&format!("{a}.sm2"), cfg.gab_inter, sm2_in, true, q.gab)?,
                    ln1_w: r.get(&format!("{a}.ln1.weight"), &[cfg.gab_inter])?,
                    ln1_b: r.get(&format!("{a}.ln1.bias"), &[cfg.gab_inter])?,
                    sm3: r.layer(&format!("{a}.sm3"), generated, cfg.gab_inter, true, q.gab)?,
                    ln2_w: r.get(&format!("{a}.ln2.weight"), &[generated])?,
                    ln2_b: r.get(&format!("{a}.ln2.bias"), &[generated])?,
                },
                lin1: r.layer(&format!("{p}.linear1"), cfg.mlp, d, true, q.blocks)?,
                lin2: r.layer(&format!("{p}.linear2"), d, cfg.mlp, true, q.blocks)?,
                norm1: r.norm(&format!("{p}.norm1"), d, cfg.rms_norm)?,
                norm2: r.norm(&format!("{p}.norm2"), d, cfg.rms_norm)?,
            });
        }

        Ok(Model {
            elo_low: r.get("elo_embedding_low.weight", &[1, e])?,
            elo_high: r.get("elo_embedding_high.weight", &[1, e])?,
            token: r.token(d, cfg.input_dim(), PLANES * cfg.history, q.token)?,
            gab_shared: {
                let name = "gab_shared_weight";
                let rows = SQUARES * SQUARES;
                if r.is_int8(name, q.gab)? {
                    Layer::I8(r.int8(name, rows, cfg.gab_gen, None)?)
                } else {
                    r.read(name, &[rows, cfg.gab_gen])?;
                    if q.gab {
                        let g = cfg.gab_gen;
                        Layer::I8(PackedI8::quantize(rows, g, None, |o, k| r.float(o * g + k)))
                    } else {
                        Layer::F32(Packed::from_le_bytes(&r.bytes, rows, None))
                    }
                }
            },
            blocks,
            final_w: r.get("transformer.norm.weight", &[d])?,
            final_b: r.get("transformer.norm.bias", &[d])?,
            last_w: r.get("last_ln.weight", &[d])?,
            last_b: r.get("last_ln.bias", &[d])?,
            value_hid: r.layer("fc_value_hid", h, d, true, q.value)?,
            value: r.layer("fc_value", 3, h, true, q.value)?,
            sq_from: r.layer("proj_sq_from", h, d, false, q.policy)?,
            sq_to: r.layer("proj_sq_to", h, d, false, q.policy)?,
            promo: r.get("promo_bias_proj.weight", &[4, h])?,
            int8,
            metadata: meta,
            cfg,
        })
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    /// The parts computed in int8 ([`Int8::NONE`] for the f32 network).
    pub fn int8(&self) -> Int8 {
        self.int8
    }

    /// The tensors of the network as a weights file holds them, under PyTorch's names: an int8
    /// layer's weights as `I8`, with their scales as `F32` under the same name and `_scale`
    /// (`….weight_scale`), the rest `F32`. The token projection in int8 is two layers,
    /// `token_projection.planes` and `token_projection.elo`; the ponder head, which FemtoChess
    /// does not read, is left out.
    pub fn tensors(&self) -> Vec<(String, Tensor)> {
        let mut out = Vec::new();
        let f32s = |v: &[f32], shape: Vec<usize>| Tensor::F32(shape, v.to_vec());
        let (d, e) = (self.cfg.dim, self.cfg.dim_emb);
        out.push((
            "elo_embedding_low.weight".into(),
            f32s(&self.elo_low, vec![1, e]),
        ));
        out.push((
            "elo_embedding_high.weight".into(),
            f32s(&self.elo_high, vec![1, e]),
        ));
        match &self.token {
            Token::F32(layer) => Layer::F32(layer.clone()).tensors("token_projection", &mut out),
            Token::I8 { planes, elo } => {
                int8_tensors(planes, "token_projection.planes.weight", &mut out);
                int8_tensors(elo, "token_projection.elo.weight", &mut out);
                if let Some(b) = elo.bias() {
                    out.push(("token_projection.bias".into(), f32s(b, vec![b.len()])));
                }
            }
        }
        match &self.gab_shared {
            Layer::F32(layer) => {
                let (o, k) = (layer.out(), layer.inputs());
                let w = (0..o * k).map(|i| layer.weight(i / k, i % k)).collect();
                out.push(("gab_shared_weight".into(), Tensor::F32(vec![o, k], w)));
            }
            Layer::I8(layer) => int8_tensors(layer, "gab_shared_weight", &mut out),
        }
        for (i, b) in self.blocks.iter().enumerate() {
            let p = format!("transformer.layers.{i}");
            let a = format!("{p}.self_attn");
            match (&b.q, &b.k, &b.v) {
                (Layer::I8(q), Layer::I8(k), Layer::I8(v)) => {
                    let whole = PackedI8::from_quantized(
                        3 * d,
                        d,
                        |o, c| [q, k, v][o / d].weight(o % d, c),
                        [q, k, v].iter().flat_map(|l| l.scales().to_vec()).collect(),
                        None,
                    );
                    int8_tensors(&whole, &format!("{a}.mha.in_proj_weight"), &mut out);
                }
                (Layer::F32(q), Layer::F32(k), Layer::F32(v)) => {
                    let w = [q, k, v]
                        .iter()
                        .flat_map(|l| (0..d * d).map(|i| l.weight(i / d, i % d)))
                        .collect();
                    out.push((
                        format!("{a}.mha.in_proj_weight"),
                        Tensor::F32(vec![3 * d, d], w),
                    ));
                }
                _ => unreachable!("the query, key and value layers share their type"),
            }
            b.out_proj.tensors(&format!("{a}.mha.out_proj"), &mut out);
            if let Some(sm1) = &b.gab.per_square {
                sm1.tensors(&format!("{a}.sm1"), &mut out);
            }
            b.gab.sm2.tensors(&format!("{a}.sm2"), &mut out);
            b.gab.sm3.tensors(&format!("{a}.sm3"), &mut out);
            for (name, v) in [
                ("ln1.weight", &b.gab.ln1_w),
                ("ln1.bias", &b.gab.ln1_b),
                ("ln2.weight", &b.gab.ln2_w),
                ("ln2.bias", &b.gab.ln2_b),
            ] {
                out.push((format!("{a}.{name}"), f32s(v, vec![v.len()])));
            }
            b.lin1.tensors(&format!("{p}.linear1"), &mut out);
            b.lin2.tensors(&format!("{p}.linear2"), &mut out);
            for (name, norm) in [("norm1", &b.norm1), ("norm2", &b.norm2)] {
                out.push((
                    format!("{p}.{name}.weight"),
                    f32s(&norm.weight, vec![norm.weight.len()]),
                ));
                if let Some(bias) = &norm.bias {
                    out.push((format!("{p}.{name}.bias"), f32s(bias, vec![bias.len()])));
                }
            }
        }
        for (name, v) in [
            ("transformer.norm.weight", &self.final_w),
            ("transformer.norm.bias", &self.final_b),
            ("last_ln.weight", &self.last_w),
            ("last_ln.bias", &self.last_b),
        ] {
            out.push((name.into(), f32s(v, vec![v.len()])));
        }
        self.value_hid.tensors("fc_value_hid", &mut out);
        self.value.tensors("fc_value", &mut out);
        self.sq_from.tensors("proj_sq_from", &mut out);
        self.sq_to.tensors("proj_sq_to", &mut out);
        let h = self.cfg.head_dim;
        out.push((
            "promo_bias_proj.weight".into(),
            f32s(&self.promo, vec![4, h]),
        ));
        out
    }

    /// Writes the network as a safetensors file (the int8 network: an int8 weights file, some
    /// 5 MB for Maia-3 5M), its architecture and its int8 parts in the metadata.
    pub fn write_safetensors<W: Write>(&self, dest: &mut W) -> std::io::Result<()> {
        let mut tensors = self.tensors();
        tensors.sort_by(|a, b| a.0.cmp(&b.0));
        // Sorted, so that the same network always makes the same file.
        let mut sorted: std::collections::BTreeMap<String, String> = self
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
        let mut header = serde_json::to_vec(&header).map_err(std::io::Error::other)?;
        // The data 8-byte aligned, as safetensors recommends.
        header.resize(header.len().next_multiple_of(8), b' ');
        dest.write_all(&(header.len() as u64).to_le_bytes())?;
        dest.write_all(&header)?;
        for bytes in &data {
            dest.write_all(bytes)?;
        }
        Ok(())
    }

    /// Bytes taken by the weights (packed layers padded to whole panels).
    pub fn weight_bytes(&self) -> usize {
        self.weight_bytes_by(Layer::bytes, Packed::bytes)
    }

    /// Bytes the weights would take in panels of `panel` outputs: the board's are 6 wide
    /// ([`femtochess_nn::PANEL`] on its target). Int8 layers have their own panels (16).
    pub fn weight_bytes_with_panel(&self, panel: usize) -> usize {
        self.weight_bytes_by(|l| l.bytes_with_panel(panel), |l| l.bytes_with_panel(panel))
    }

    fn weight_bytes_by(
        &self,
        layer: impl Fn(&Layer) -> usize,
        packed: impl Fn(&Packed) -> usize,
    ) -> usize {
        let floats = |v: &[&Vec<f32>]| v.iter().map(|v| v.len()).sum::<usize>() * 4;
        let norm = |n: &Norm| (n.weight.len() + n.bias.as_ref().map_or(0, Vec::len)) * 4;
        let blocks: usize = self
            .blocks
            .iter()
            .map(|b| {
                let g = &b.gab;
                [
                    &b.q,
                    &b.k,
                    &b.v,
                    &b.out_proj,
                    &b.lin1,
                    &b.lin2,
                    &g.sm2,
                    &g.sm3,
                ]
                .iter()
                .map(|l| layer(l))
                .sum::<usize>()
                    + g.per_square.as_ref().map_or(0, &layer)
                    + floats(&[&g.ln1_w, &g.ln1_b, &g.ln2_w, &g.ln2_b])
                    + norm(&b.norm1)
                    + norm(&b.norm2)
            })
            .sum();
        let token = match &self.token {
            Token::F32(l) => packed(l),
            Token::I8 { planes, elo } => planes.bytes() + elo.bytes(),
        };
        let layers: usize = [
            &self.gab_shared,
            &self.value_hid,
            &self.value,
            &self.sq_from,
            &self.sq_to,
        ]
        .iter()
        .map(|l| layer(l))
        .sum();
        blocks
            + token
            + layers
            + floats(&[
                &self.elo_low,
                &self.elo_high,
                &self.final_w,
                &self.final_b,
                &self.last_w,
                &self.last_b,
                &self.promo,
            ])
    }
}
