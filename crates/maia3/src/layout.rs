//! Where a weights file holds the network's parts: the one table that reading it and writing it
//! both follow. The names are PyTorch's; an int8 tensor has its scales beside it, under its name
//! and `_scale`.

use crate::config::{Config, Int8};
use crate::encode::{PLANES, SQUARES};

/// An f32 tensor.
#[derive(Clone, Debug)]
pub(crate) struct FloatsAt {
    pub(crate) name: String,
    pub(crate) shape: Vec<usize>,
}

/// A layer's weights, `out × inputs`, and its biases if it has some.
#[derive(Debug)]
pub(crate) struct LayerAt {
    pub(crate) name: String,
    pub(crate) out: usize,
    pub(crate) inputs: usize,
    pub(crate) bias: Option<FloatsAt>,
    /// Whether the network computes it in int8.
    pub(crate) int8: bool,
}

/// A normalisation's weights, and its biases if it is not an RMSNorm.
#[derive(Debug)]
pub(crate) struct NormAt {
    pub(crate) weight: FloatsAt,
    pub(crate) bias: Option<FloatsAt>,
}

/// The token projection: one layer in f32, two in int8 ([`crate::layers::Token`]).
#[derive(Debug)]
pub(crate) struct TokenAt {
    pub(crate) whole: LayerAt,
    pub(crate) planes: LayerAt,
    pub(crate) elo: LayerAt,
}

/// A block's parts.
#[derive(Debug)]
pub(crate) struct BlockAt {
    /// The query, key and value layers, one above the other.
    pub(crate) qkv: LayerAt,
    pub(crate) out_proj: LayerAt,
    pub(crate) per_square: Option<LayerAt>,
    pub(crate) sm2: LayerAt,
    pub(crate) ln1: NormAt,
    pub(crate) sm3: LayerAt,
    pub(crate) ln2: NormAt,
    pub(crate) lin1: LayerAt,
    pub(crate) lin2: LayerAt,
    pub(crate) norm1: NormAt,
    pub(crate) norm2: NormAt,
}

/// The network's parts.
#[derive(Debug)]
pub(crate) struct Layout {
    pub(crate) elo_low: FloatsAt,
    pub(crate) elo_high: FloatsAt,
    pub(crate) token: TokenAt,
    pub(crate) gab_shared: LayerAt,
    pub(crate) blocks: Vec<BlockAt>,
    pub(crate) final_norm: NormAt,
    pub(crate) last_norm: NormAt,
    pub(crate) value_hid: LayerAt,
    pub(crate) value: LayerAt,
    pub(crate) sq_from: LayerAt,
    pub(crate) sq_to: LayerAt,
    pub(crate) promo: FloatsAt,
}

fn floats(name: &str, shape: &[usize]) -> FloatsAt {
    FloatsAt {
        name: name.to_string(),
        shape: shape.to_vec(),
    }
}

/// `prefix.weight`, without biases.
fn product(prefix: &str, out: usize, inputs: usize, int8: bool) -> LayerAt {
    LayerAt {
        name: format!("{prefix}.weight"),
        out,
        inputs,
        bias: None,
        int8,
    }
}

/// `prefix.weight` and `prefix.bias`.
fn layer(prefix: &str, out: usize, inputs: usize, int8: bool) -> LayerAt {
    LayerAt {
        bias: Some(floats(&format!("{prefix}.bias"), &[out])),
        ..product(prefix, out, inputs, int8)
    }
}

fn rms_norm(prefix: &str, dim: usize) -> NormAt {
    NormAt {
        weight: floats(&format!("{prefix}.weight"), &[dim]),
        bias: None,
    }
}

fn layer_norm(prefix: &str, dim: usize) -> NormAt {
    NormAt {
        bias: Some(floats(&format!("{prefix}.bias"), &[dim])),
        ..rms_norm(prefix, dim)
    }
}

impl LayerAt {
    /// The scales of its outputs, when its weights are in int8.
    pub(crate) fn scales(&self) -> FloatsAt {
        floats(&format!("{}_scale", self.name), &[self.out])
    }
}

impl Layout {
    pub(crate) fn of(c: &Config, int8: Int8) -> Layout {
        let (d, h, e) = (c.dim, c.head_dim, c.dim_emb);
        let planes = PLANES * c.history;
        let token = layer("token_projection", d, c.input_dim(), int8.token);
        Layout {
            elo_low: floats("elo_embedding_low.weight", &[1, e]),
            elo_high: floats("elo_embedding_high.weight", &[1, e]),
            token: TokenAt {
                planes: product("token_projection.planes", d, planes, int8.token),
                elo: LayerAt {
                    // The whole projection's biases.
                    bias: token.bias.clone(),
                    ..product("token_projection.elo", d, 2 * e, int8.token)
                },
                whole: token,
            },
            gab_shared: LayerAt {
                name: "gab_shared_weight".to_string(),
                out: SQUARES * SQUARES,
                inputs: c.gab_gen,
                bias: None,
                int8: int8.gab,
            },
            blocks: (0..c.blocks).map(|i| BlockAt::of(c, int8, i)).collect(),
            final_norm: layer_norm("transformer.norm", d),
            last_norm: layer_norm("last_ln", d),
            value_hid: layer("fc_value_hid", h, d, int8.value),
            value: layer("fc_value", 3, h, int8.value),
            sq_from: product("proj_sq_from", h, d, int8.policy),
            sq_to: product("proj_sq_to", h, d, int8.policy),
            promo: floats("promo_bias_proj.weight", &[4, h]),
        }
    }
}

impl BlockAt {
    fn of(c: &Config, int8: Int8, i: usize) -> BlockAt {
        let d = c.dim;
        let at = |part: &str| format!("transformer.layers.{i}.{part}");
        let generated = c.heads * c.gab_gen;
        // The generator reads the values of every square, or the mean of the squares.
        let (generator, per_square) = match c.gab_per_square {
            0 => (d, None),
            n => (
                SQUARES * n,
                Some(layer(&at("self_attn.sm1"), n, d, int8.gab)),
            ),
        };
        let norm = if c.rms_norm { rms_norm } else { layer_norm };
        BlockAt {
            qkv: LayerAt {
                name: at("self_attn.mha.in_proj_weight"),
                out: 3 * d,
                inputs: d,
                bias: None,
                int8: int8.blocks,
            },
            out_proj: product(&at("self_attn.mha.out_proj"), d, d, int8.blocks),
            per_square,
            sm2: layer(&at("self_attn.sm2"), c.gab_inter, generator, int8.gab),
            ln1: layer_norm(&at("self_attn.ln1"), c.gab_inter),
            sm3: layer(&at("self_attn.sm3"), generated, c.gab_inter, int8.gab),
            ln2: layer_norm(&at("self_attn.ln2"), generated),
            lin1: layer(&at("linear1"), c.mlp, d, int8.blocks),
            lin2: layer(&at("linear2"), d, c.mlp, int8.blocks),
            norm1: norm(&at("norm1"), d),
            norm2: norm(&at("norm2"), d),
        }
    }
}
