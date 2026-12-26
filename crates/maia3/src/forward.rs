//! The network's forward pass, and the scratch memory it runs in.

use std::fmt;

use femtochess_nn::int8::{self as q8, Activations, AttentionScratch, PackedI8, Sums};
use femtochess_nn::{self as nn, Attention, Matrix};

use crate::encode::{PLANES, POLICY, SQUARES};
use crate::layers::{Block, Gab, Quantized, Token};
use crate::model::Model;

/// Elo is interpolated between two embeddings over this range.
const ELO_RANGE: f32 = 5000.0;

impl Model {
    /// Scratch memory for [`Model::forward`], allocated once.
    pub fn workspace(&self) -> Workspace {
        let c = &self.cfg;
        let rows = |w: usize| vec![0.0; SQUARES * w];
        let int8 = self.int8;
        let width = PLANES * c.history;
        let input = match self.token {
            Token::F32(_) => rows(c.input_dim()),
            Token::I8 { .. } => Vec::new(),
        };
        let quantized = if int8.any() {
            // The largest quantized input of a product: rows × values, padded to 16.
            let padded = |n: usize| n.div_ceil(q8::LANES) * q8::LANES;
            let largest = [
                SQUARES * padded(c.dim.max(c.mlp).max(width)),
                padded(2 * c.dim_emb),
                padded(SQUARES * c.gab_per_square.max(1)),
                c.heads * padded(c.gab_gen),
                padded(c.gab_inter),
                SQUARES * padded(c.head_dim),
            ]
            .into_iter()
            .max()
            .unwrap_or(0);
            Quantized {
                x: Activations::with_capacity(1, largest),
                sums: vec![Sums::default(); SQUARES],
                attention: if int8.attention {
                    AttentionScratch::new(SQUARES, c.dim / c.heads)
                } else {
                    AttentionScratch::default()
                },
                to: if int8.policy_products {
                    PackedI8::with_capacity(SQUARES, c.head_dim)
                } else {
                    PackedI8::default()
                },
                elo_in: vec![0.0; 2 * c.dim_emb],
                elo_out: vec![0.0; c.dim],
                ..Quantized::default()
            }
        } else {
            Quantized::default()
        };
        Workspace {
            self_emb: vec![0.0; c.dim_emb],
            oppo_emb: vec![0.0; c.dim_emb],
            input,
            x: rows(c.dim),
            q: rows(c.dim),
            k: rows(c.dim),
            v: rows(c.dim),
            attn: rows(c.dim),
            tmp: rows(c.dim),
            ff: rows(c.mlp),
            scores: vec![0.0; SQUARES],
            mean: vec![0.0; c.dim],
            per_square: rows(c.gab_per_square),
            gab_inter: vec![0.0; c.gab_inter],
            gab_gen: vec![0.0; c.heads * c.gab_gen],
            bias: vec![0.0; c.heads * SQUARES * SQUARES],
            from: rows(c.head_dim),
            to: rows(c.head_dim),
            pooled: vec![0.0; c.dim],
            value_hid: vec![0.0; c.head_dim],
            quantized,
            policy: vec![0.0; POLICY],
            value: [0.0; 3],
        }
    }

    fn elo_embedding(&self, elo: f32, out: &mut [f32]) {
        let low = elo.clamp(0.0, ELO_RANGE) / ELO_RANGE;
        for ((o, a), b) in out.iter_mut().zip(&self.elo_low).zip(&self.elo_high) {
            *o = low * a + (1.0 - low) * b;
        }
    }

    /// Runs the network on `tokens` (from [`crate::encode::encode`]) for a side to move rated
    /// `self_elo` against `oppo_elo`. The policy logits (4352) and the loss/draw/win logits are
    /// left in `ws.policy` and `ws.value`.
    pub fn forward(&self, tokens: &[f32], self_elo: f32, oppo_elo: f32, ws: &mut Workspace) {
        self.forward_until(tokens, self_elo, oppo_elo, ws, &|| false);
    }

    /// As [`Model::forward`], giving up when `stop` says so: it is asked between two of the
    /// network's products, so that a pass given up ends within one of them (the largest, each of
    /// a block's two feed-forward products: 64 × 256 × 512 = 8.4 M multiply-adds for Maia-3 5M,
    /// some 30 to 40 ms on one of the ESP32-P4's cores at the 0.5 to 0.7 multiply-adds a cycle
    /// its kernel is estimated to reach). Whether it went to its end; if not, `ws` holds nothing
    /// of use.
    pub fn forward_until(
        &self,
        tokens: &[f32],
        self_elo: f32,
        oppo_elo: f32,
        ws: &mut Workspace,
        stop: &dyn Fn() -> bool,
    ) -> bool {
        ws.quantized.kernels = q8::kernels();
        self.embed(tokens, self_elo, oppo_elo, ws);
        for block in &self.blocks {
            if !self.block(block, ws, stop) {
                return false;
            }
        }
        self.final_norm.apply(&mut ws.x);
        self.policy_head(ws);
        self.value_head(ws);
        true
    }

    /// The squares' tokens, from their planes and the two ratings, into `ws.x`.
    fn embed(&self, tokens: &[f32], self_elo: f32, oppo_elo: f32, ws: &mut Workspace) {
        let c = &self.cfg;
        let (width, e) = (PLANES * c.history, c.dim_emb);
        assert_eq!(tokens.len(), SQUARES * width, "the squares' planes");
        self.elo_embedding(self_elo, &mut ws.self_emb);
        self.elo_embedding(oppo_elo, &mut ws.oppo_emb);
        match &self.token {
            Token::F32(token) => {
                for (row, t) in ws
                    .input
                    .chunks_exact_mut(c.input_dim())
                    .zip(tokens.chunks_exact(width))
                {
                    row[..width].copy_from_slice(t);
                    row[width..width + e].copy_from_slice(&ws.self_emb);
                    row[width + e..].copy_from_slice(&ws.oppo_emb);
                }
                token.apply(&ws.input, &mut ws.x);
            }
            Token::I8 { planes, elo } => {
                let q = &mut ws.quantized;
                q.x.quantize(&q.kernels, Matrix::new(tokens, width));
                planes.apply(&q.kernels, &q.x, &mut ws.x, &mut q.sums);
                q.elo_in[..e].copy_from_slice(&ws.self_emb);
                q.elo_in[e..].copy_from_slice(&ws.oppo_emb);
                q.x.quantize(&q.kernels, Matrix::new(&q.elo_in, 2 * e));
                elo.apply(&q.kernels, &q.x, &mut q.elo_out, &mut q.sums);
                for row in ws.x.chunks_exact_mut(c.dim) {
                    nn::add_assign(row, &q.elo_out);
                }
            }
        }
    }

    /// A block, from `ws.x` to `ws.x`, `stop` asked before each of its seven steps. Whether it
    /// went to its end.
    fn block(&self, block: &Block, ws: &mut Workspace, stop: &dyn Fn() -> bool) -> bool {
        if stop() {
            return false;
        }
        self.attention_bias(&block.gab, ws);
        if stop() {
            return false;
        }
        block.q.apply(&ws.x, &mut ws.q, &mut ws.quantized);
        if stop() {
            return false;
        }
        block.k.apply_again(&ws.x, &mut ws.k, &mut ws.quantized);
        if stop() {
            return false;
        }
        block.v.apply_again(&ws.x, &mut ws.v, &mut ws.quantized);
        if stop() {
            return false;
        }
        self.attention(ws);
        let q = &mut ws.quantized;
        block.out_proj.apply(&ws.attn, &mut ws.tmp, q);
        nn::add_assign(&mut ws.x, &ws.tmp);
        block.norm1.apply(&mut ws.x);

        if stop() {
            return false;
        }
        block.lin1.apply(&ws.x, &mut ws.ff, &mut ws.quantized);
        nn::gelu(&mut ws.ff);
        if stop() {
            return false;
        }
        block.lin2.apply(&ws.ff, &mut ws.tmp, &mut ws.quantized);
        nn::add_assign(&mut ws.x, &ws.tmp);
        block.norm2.apply(&mut ws.x);
        true
    }

    /// The heads' attention, from the block's queries, keys, values and biases, into `ws.attn`.
    fn attention(&self, ws: &mut Workspace) {
        let dim = self.cfg.dim;
        let input = Attention {
            q: Matrix::new(&ws.q, dim),
            k: Matrix::new(&ws.k, dim),
            v: Matrix::new(&ws.v, dim),
            bias: &ws.bias,
            heads: self.cfg.heads,
        };
        if self.int8.attention {
            let q = &mut ws.quantized;
            q8::attention(&q.kernels, &input, &mut q.attention, &mut ws.attn);
        } else {
            nn::attention(&input, &mut ws.scores, &mut ws.attn);
        }
    }

    /// The geometric attention bias of a block, from the block's input `ws.x`, into `ws.bias`.
    fn attention_bias(&self, gab: &Gab, ws: &mut Workspace) {
        let q = &mut ws.quantized;
        match &gab.per_square {
            None => {
                nn::mean_rows(&ws.x, &mut ws.mean);
                gab.sm2.apply(&ws.mean, &mut ws.gab_inter, q);
            }
            Some(sm1) => {
                sm1.apply(&ws.x, &mut ws.per_square, q);
                gab.sm2.apply(&ws.per_square, &mut ws.gab_inter, q);
            }
        }
        nn::gelu(&mut ws.gab_inter);
        gab.ln1.apply(&mut ws.gab_inter);
        gab.sm3.apply(&ws.gab_inter, &mut ws.gab_gen, q);
        nn::gelu(&mut ws.gab_gen);
        gab.ln2.apply(&mut ws.gab_gen);
        // One row of generated values per head, to 64 × 64 biases per head.
        self.gab_shared.apply(&ws.gab_gen, &mut ws.bias, q);
    }

    /// The game's outcome, from the mean of the squares.
    fn value_head(&self, ws: &mut Workspace) {
        nn::mean_rows(&ws.x, &mut ws.pooled);
        self.last_norm.apply(&mut ws.pooled);
        let q = &mut ws.quantized;
        self.value_hid.apply(&ws.pooled, &mut ws.value_hid, q);
        nn::relu(&mut ws.value_hid);
        self.value.apply(&ws.value_hid, &mut ws.value, q);
    }

    /// Source–destination scores for every pair, then the promotions.
    fn policy_head(&self, ws: &mut Workspace) {
        let h = self.cfg.head_dim;
        self.sq_from.apply(&ws.x, &mut ws.from, &mut ws.quantized);
        self.sq_to.apply_again(&ws.x, &mut ws.to, &mut ws.quantized);
        let scale = 1.0 / (h as f32).sqrt();
        if self.int8.policy_products {
            let q = &mut ws.quantized;
            q.x.quantize(&q.kernels, Matrix::new(&ws.from, h));
            q.to.quantize_into(SQUARES, h, |j, k| ws.to[j * h + k]);
            let (to, from, policy) = (&q.to, &q.x, &mut ws.policy);
            to.for_each_sum(&q.kernels, from, &mut q.sums, |i, j, sum| {
                policy[i * SQUARES + j] =
                    q8::dequantize(sum, to.scales()[j], from.scale(i), 0.0) * scale;
            });
        } else {
            let (from, to) = (Matrix::new(&ws.from, h), Matrix::new(&ws.to, h));
            nn::row_products(from, to, scale, &mut ws.policy[..SQUARES * SQUARES]);
        }
        let mut promo_bias = [[0.0f32; 4]; 8];
        for (to_file, biases) in promo_bias.iter_mut().enumerate() {
            let to = &ws.to[(56 + to_file) * h..][..h];
            for (piece, b) in biases.iter_mut().enumerate() {
                *b = nn::dot(to, &self.promo[piece * h..][..h]) * (h as f32).sqrt();
            }
        }
        for from_file in 0..8 {
            for (to_file, biases) in promo_bias.iter().enumerate() {
                let base = ws.policy[(48 + from_file) * SQUARES + 56 + to_file];
                for (piece, b) in biases.iter().enumerate() {
                    ws.policy[4096 + (from_file * 8 + to_file) * 4 + piece] = base + b;
                }
            }
        }
    }
}

/// Scratch memory for one forward pass at a time.
#[derive(Clone)]
pub struct Workspace {
    self_emb: Vec<f32>,
    oppo_emb: Vec<f32>,
    input: Vec<f32>,
    x: Vec<f32>,
    q: Vec<f32>,
    k: Vec<f32>,
    v: Vec<f32>,
    attn: Vec<f32>,
    tmp: Vec<f32>,
    ff: Vec<f32>,
    scores: Vec<f32>,
    mean: Vec<f32>,
    per_square: Vec<f32>,
    gab_inter: Vec<f32>,
    gab_gen: Vec<f32>,
    bias: Vec<f32>,
    from: Vec<f32>,
    to: Vec<f32>,
    pooled: Vec<f32>,
    value_hid: Vec<f32>,
    quantized: Quantized,
    /// Policy logits after [`Model::forward`], indexed as [`crate::encode::move_index`].
    pub policy: Vec<f32>,
    /// Loss, draw and win logits for the side to move, after [`Model::forward`].
    pub value: [f32; 3],
}

impl Workspace {
    /// Bytes taken by the scratch buffers.
    pub fn bytes(&self) -> usize {
        let vecs = [
            &self.self_emb,
            &self.oppo_emb,
            &self.input,
            &self.x,
            &self.q,
            &self.k,
            &self.v,
            &self.attn,
            &self.tmp,
            &self.ff,
            &self.scores,
            &self.mean,
            &self.per_square,
            &self.gab_inter,
            &self.gab_gen,
            &self.bias,
            &self.from,
            &self.to,
            &self.pooled,
            &self.value_hid,
            &self.policy,
        ];
        (vecs.iter().map(|v| v.len()).sum::<usize>() + self.value.len())
            * std::mem::size_of::<f32>()
            + self.quantized.bytes()
    }
}

impl fmt::Debug for Workspace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Workspace")
            .field("value", &self.value)
            .finish_non_exhaustive()
    }
}
