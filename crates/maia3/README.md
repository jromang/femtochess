# Maia-3 in FemtoChess: f32 and int8

`femtochess-maia3` is the Chessformer network of [CSSLab/maia3](https://github.com/CSSLab/maia3) in
plain Rust: the inputs (`encode`), the network (`model`), the engine (`engine`). It runs in two
precisions:

- **f32**, the simulator's default and the reference: the golden tests (`tests/golden.rs`) hold it
  within 10⁻⁴ of PyTorch's logits on 1,300 positions, with the same top move everywhere.
- **int8** (#155), the CoreP4X's: its weights take 5.1 MiB instead of 19.9, and its products are
  those the P4's PIE computes 16 at a time. Its arithmetic is specified in `crates/nn`'s `int8`
  module; the board's PIE kernels are written from it, and checked against it bit for bit.

## The int8 network

| Part | Precision |
|---|---|
| The blocks' six products (query, key, value, the attention's output, the two feed-forward layers) | int8 |
| The token projection: the squares' planes, and the two Elo embeddings with the bias (one row for every square, computed once) | int8, as two products |
| The attention-bias generator's layers and the shared bias matrix | int8 |
| The attention's two products: scores (queries and keys per token and head) and values (probabilities per query, values per channel) | int8 |
| The policy head's projections, and its origin–destination products | int8 |
| The value head's two layers | int8 |
| The Elo embeddings' interpolation, RMSNorm and LayerNorm, GELU, softmax, the residual sums, the attention bias added to the scores, the promotions' biases | f32 |

- **Weights:** int8 in −127…127, one f32 scale per output (absmax / 127), symmetric.
- **Activations:** int8, one scale per row (a token; per token and head in the attention), from the
  row itself at each product: no calibration. The scalar core makes the int8 values anyway (the PIE
  has no floating point), so the row's largest magnitude costs one pass more (5 of the 17 RV32
  instructions a value takes).
- **Sums:** 32-bit, saturated step by step as `esp.vsmulas.s8.qacc` does (never reached below 131,072
  inputs); **dequantization** `(sum · weight scale) · row scale + bias` in f32.
- **Why these:** the activations have no outlier channels (their largest magnitude is 4 to 8 times
  their RMS, at most 20 at the GELU's output), so int8 with a scale per token is enough everywhere; and
  every product in int8 costs Maia nothing measurable against humans (below), while each part kept in
  f32 would cost the board 4× the memory of its weights and the PIE's speed. Only the token projection
  is cut in two: a row holding both the planes' 1 and the Elo embeddings (about 0.2) would leave the
  Elo some 25 int8 steps (three times the divergence of that part from PyTorch, measured, and 5.8 M
  multiply-adds instead of 1.6 M).

## Weights

```sh
# f32, from the checkpoint (tools/maia3)
uv run python convert.py --model maia3-5m --out ~/.cache/femtochess/maia3-5m.safetensors
# int8, from the f32 file: 5,363,496 bytes for Maia-3 5M, 23,144,984 for 23M
cargo run --release -p femtochess-tools --bin femtochess-maia3 -- quantize \
    ~/.cache/femtochess/maia3-5m.safetensors maia3-5m-int8.safetensors
```

The int8 file is a safetensors file as `convert.py`'s, with the architecture in its metadata and
`int8` naming its int8 parts: each int8 layer's weights `I8` (`out × in`, PyTorch's names) with their
scales `F32` beside them (`…weight_scale`); the token projection in two (`token_projection.planes`,
`token_projection.elo`); the ponder head, unused, left out. `Model::read_from` reads either file;
`Model::read_quantized` quantizes an f32 file tensor by tensor while reading it (the peak: the int8
weights and one f32 tensor, 6.2 MB), into the same network as the int8 file's, bit for bit.

In the simulator, `--engine maia3-5m-int8` plays Maia in int8: its file when it is on the card
(`engines/maia3/maia3-5m-int8.safetensors`) or beside the f32 weights, else the f32 file quantized at
load. The board does so by default (`femtochess_app::Config::maia_int8`): Maia-3 5M is
`maia3-5m-int8` there, its file from the card (the installer puts it there by default), else
`maia3-5m.safetensors` quantized while it is read, which the log says (`Maia: no int8 file, so … is
quantized to int8 while it is read`).

## Accuracy

Measured with `femtochess-maia3 golden` and `femtochess-maia3 humans` (`crates/tools/src/bin/femtochess-maia3.rs`).

**Against PyTorch (f32)**, on the golden positions (`tools/maia3/golden/`, self-play of the reference
network). KL: the Kullback–Leibler divergence of our policy from PyTorch's, in nats; TV: their total
variation; P(top): the probability of PyTorch's most likely move, by PyTorch then by us; WDL: the
largest difference of a loss, draw or win probability.

| Maia-3 | positions | top-1 | KL mean | KL max | TV mean | TV max | P(top) | WDL mean | WDL max |
|---|---|---|---|---|---|---|---|---|---|
| 5M f32 (the floor) | 1,000 | 100 % | 5.4e-12 | 4.6e-11 | 0.0000 | 0.0000 | 0.5388 → 0.5388 | 0.0000 | 0.0000 |
| 5M int8 | 1,000 | 97.9 % | 9.5e-4 | 8.1e-3 | 0.0148 | 0.0575 | 0.5388 → 0.5394 | 0.0031 | 0.0286 |
| 23M f32 (the floor) | 300 | 100 % | 1.3e-11 | 1.2e-10 | 0.0000 | 0.0000 | 0.5138 → 0.5138 | 0.0000 | 0.0000 |
| 23M int8 | 300 | 97.3 % | 1.2e-3 | 1.2e-2 | 0.0172 | 0.0725 | 0.5138 → 0.5121 | 0.0051 | 0.0246 |

Maia-3 5M in int8, by the side to move's Elo (the f32 network's divergence stays below 5·10⁻¹¹ at
every Elo):

| Elo | positions | top-1 | KL mean | KL max | TV mean | TV max | WDL max |
|---|---|---|---|---|---|---|---|
| 600 | 16 | 100 % | 7.3e-4 | 1.4e-3 | 0.0147 | 0.0228 | 0.0060 |
| 900 | 131 | 96.9 % | 7.4e-4 | 2.2e-3 | 0.0143 | 0.0305 | 0.0166 |
| 1200 | 170 | 97.1 % | 7.8e-4 | 3.3e-3 | 0.0139 | 0.0361 | 0.0207 |
| 1500 | 154 | 98.1 % | 8.9e-4 | 3.6e-3 | 0.0149 | 0.0392 | 0.0286 |
| 1800 | 171 | 98.8 % | 9.0e-4 | 3.6e-3 | 0.0145 | 0.0362 | 0.0221 |
| 2100 | 89 | 97.8 % | 1.1e-3 | 6.5e-3 | 0.0149 | 0.0491 | 0.0254 |
| 2400 | 107 | 99.1 % | 1.1e-3 | 5.8e-3 | 0.0152 | 0.0449 | 0.0068 |
| 2600 | 162 | 97.5 % | 1.2e-3 | 8.1e-3 | 0.0163 | 0.0575 | 0.0157 |

What each part costs (5M, KL mean against PyTorch): the blocks' products alone 5.2e-4; with the token
projection 5.2e-4, the attention-bias generator 5.5e-4, the attention's products 6.7e-4, the policy
projections 6.7e-4, the policy's products 5.8e-4, the value head 5.2e-4 (its WDL difference 0.0027);
every part but the blocks' products 4.3e-4; all 9.5e-4.

**Human move matching**, the measure Maia is made for: 20,007 positions of rapid and classical
Lichess games (September 2025, `~/datasets/lichess/pgn-2025-09/`, files 57 to 61), one per game from
ply 10, the game's last eight positions in, the players' ratings for Elo; 2,223 per band of the
mover's rating. Top-1: the human's move is the network's most likely; log p: the mean log-probability
of the human's move.

| Mover's rating | f32 top-1 | int8 top-1 | int8 won / lost | f32 log p | int8 log p | same top move | KL from f32 |
|---|---|---|---|---|---|---|---|
| < 1000 | 49.17 % | 49.26 % | 15 / 13 | −1.6653 | −1.6664 | 97.4 % | 8.4e-4 |
| 1000–1199 | 50.52 % | 50.56 % | 13 / 12 | −1.5562 | −1.5581 | 97.9 % | 8.3e-4 |
| 1200–1399 | 51.82 % | 51.82 % | 10 / 10 | −1.5015 | −1.5035 | 98.6 % | 8.4e-4 |
| 1400–1599 | 52.86 % | 52.95 % | 14 / 12 | −1.4610 | −1.4618 | 97.9 % | 8.9e-4 |
| 1600–1799 | 53.62 % | 53.71 % | 18 / 16 | −1.4220 | −1.4230 | 97.3 % | 9.2e-4 |
| 1800–1999 | 56.41 % | 56.46 % | 14 / 13 | −1.3258 | −1.3278 | 97.7 % | 9.8e-4 |
| 2000–2199 | 56.46 % | 56.55 % | 12 / 10 | −1.3008 | −1.3020 | 98.1 % | 1.1e-3 |
| 2200–2399 | 57.62 % | 57.71 % | 10 / 8 | −1.2518 | −1.2524 | 98.3 % | 1.2e-3 |
| ≥ 2400 | 58.84 % | 58.39 % | 12 / 22 | −1.2384 | −1.2382 | 97.2 % | 1.5e-3 |
| all (20,007) | 54.15 % | 54.16 % | 118 / 116 | −1.4136 | −1.4148 | 97.8 % | 1.0e-3 |

Won / lost: the positions where only the int8 network, or only the f32 one, has the human's move on
top. The int8 network matches the humans as the f32 one does: 0.01 points more of top-1 in all,
0.0012 nats less of log-likelihood. Its ≥ 2400 band loses 10 positions more than it wins (a sign
test gives 0.12 for 12 against 22) with the same log-likelihood. With the blocks' products alone in
int8: 54.23 % and −1.4140.

## Memory and speed

| Maia-3 5M | f32 | int8 |
|---|---|---|
| Weights in memory | 19.70 MiB (panels of 8; 19.86 MiB in the board's panels of 6) | 5.10 MiB: 5,137,152 bytes of int8 weights, 97,292 of scales, 107,532 of f32 (biases, norms, embeddings) |
| File | 20,936,112 bytes | 5,363,496 bytes |
| Workspace | 879.5 KiB | 860.4 KiB |
| Peak while reading | +21.1 MB (streamed) | +5.9 MB (its file), +6.2 MB (quantized at load) |
| PC: read, from the page cache | 4.5 to 6.5 ms | 5 to 7.5 ms (its file), 7 to 9.5 ms (quantized) |
| PC: a forward pass, one thread | 27.5 ms | 30 ms (the PC's SSE2 baseline has no 8-bit products) |

A forward pass of Maia-3 5M in int8 is 313.5 M multiply-accumulates (19.6 M PIE instructions of 16),
1.38 M values quantized and 1.63 M dequantized. RV32 instruction counts of this crate's and
`femtochess-nn`'s code (built for `riscv32imafc`, counted under `qemu-riscv32`): the scalar int8
product 4.4 instructions a multiply-accumulate, a value quantized 17, a sum dequantized 21, a GELU 130
(`libm`'s `erff`), RMSNorm 13 a value, one block's attention 14.2 M (int8, scalar) against 17.1 M (f32).
Estimated per pass on one 400 MHz core at one instruction a cycle:

| | f32 (the 4×6 kernel) | int8, scalar Rust | int8, PIE kernel |
|---|---|---|---|
| Products | ~525 M (1.75 a multiply-add) + attention 137 M | ~1,390 M | ~20 M |
| Quantization, dequantization | — | ~58 M | ~58 M |
| GELU, softmax, norms, the rest | ~70 M | ~62 M | ~62 M |
| In all | ~0.7 G: ~1.8 s | ~1.5 G: ~3.8 s | ~0.14 G: ~0.35 s, + PSRAM (5.1 to 7.1 MiB a pass at 160–190 MB/s, up to 45 ms) |

Without the PIE, int8 Maia is two times slower than f32 Maia on the board (but a quarter of its
memory). With it, the products stop counting: the scalar work around them (GELU, the quantization and
dequantization loops, the softmax) is most of the rest, and can be cut (a GELU good to 10⁻³ is enough
before an int8 product; the dequantization fused with what follows it).

These are instructions, not cycles: PSRAM misses and the FPU's latencies add to them (the f32
products alone were estimated at 1.1 to 1.4 s from the kernel's 0.5 to 0.7 multiply-adds a cycle).

## On the board

1. **The kernels** (`boards/corep4x/components/femtochess_pie`, reached from
   `boards/corep4x/src/ffi/pie.rs`, the only crate allowed `unsafe`), in assembly built by ESP-IDF's GCC
   (`-march=…_xesploop_xespv`), installed through `crates/nn`'s hook (`int8::install`, a `Kernels`):
   the panel product on the PIE (`esp.zero.qacc`, `esp.vsmulas.s8.qacc.ld.incp` 16 per block of 16
   inputs in a hardware loop, `esp.st.qacc.*`: 1.12 instructions per 16 multiply-accumulates at
   256 inputs), a row's quantization and a panel's dequantization on the FPU. The pure-Rust kernels
   stay the reference, and the PC's.
2. **Bit for bit**, the firmware's `pie-check` feature (`boards/corep4x/src/pie_check.rs`): each
   kernel against its reference on random and extreme values (−128 and 127, every remainder of rows,
   of 16 outputs and of 16 inputs, saturation; ties, zeros, infinities and NaNs for the scalar
   ones), every value equal; then whole forward passes, the board's kernels against Rust's, every
   logit equal. All equal under Espressif's emulator, esp-emu 1.6.0 (which runs the PIE): 1123
   cases, and the 4355 logits of two positions.
3. **Timing** (#52): each product's cycles, a pass in all and by part, in the same check. Under
   esp-emu (about one cycle an instruction, not the board's timing): a pass in 0.29 s against 3.36 s
   with the Rust kernels; products 56 ms, quantization 31 ms, dequantization 23 ms, the rest (GELU,
   softmax, norms, the attention's other work) 183 ms.
4. **The switch, made before the board arrived** (decided on 2026-12-17; `docs/book/board/memory.md`,
   "The engines: memory, stacks and load times"): the kernels installed at every boot, without a
   check (the `pie-check` feature stays the board's diagnostic);
   `engines/maia3/maia3-5m-int8.safetensors` in the SD pack, on by default (the f32 file off by
   default); Maia's default name on the board `maia3-5m-int8`; and `maia_and_gaia: true` in
   `boards/corep4x/src/start.rs` (5.1 MiB of weights, 0.86 MiB of workspace beside Gaia's 16.4 MiB):
   the tutor is whole on the board, and a hint against Maia no longer reads Maia again. Under
   esp-emu, Maia in int8 and Gaia together leave the PSRAM's lowest free at 6.2 MB. Left for
   the board: the `pie-check` run there, and the times (#52).
