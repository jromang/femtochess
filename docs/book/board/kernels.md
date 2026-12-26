# Kernels for the PIE

## Maia's int8 kernels (#155)

`crates/nn`'s `int8` takes a board's kernels at start-up (`int8::install`, a `Kernels` of three
function pointers); every product then runs them, and without them its pure-Rust references run,
as on the PC. The firmware installs ours at the start of the application's thread, at every boot,
before the application builds its engine (`src/start.rs`; the log says `Maia's int8 kernels on the
PIE installed`), without a check (decided on 2026-12-17): the `pie-check` feature is the board's
diagnostic (the bring-up checklist, at its end). Ours are in assembly, built by ESP-IDF's GCC 15.2
with the PIE and the hardware loops (`-march=…_xesploop_xespv`, as for every component on this
chip), in `components/femtochess_pie`, and reached from `src/ffi/pie.rs` (the only `unsafe`, its
invariants checked there: lengths, alignments by the types):

- **The panel product** (`int8_panel.S`, `PanelKernel`): the 16 sums of a panel of 16 outputs
  for every row, in the PIE's accumulator: `esp.zero.qacc`, then for each block of 16 inputs
  (`esp.vld.128.ip` into `q2` or `q3`, in turn) 16 `esp.vsmulas.s8.qacc.ld.incp`, each adding
  one input times the panel's row to the 16 lanes, saturated as the reference saturates, while
  loading the row two ahead (`q0` and `q1`, in turn); `esp.st.qacc.{l.l, l.h, h.l, h.h}.128.ip`
  store the row's sums. Two blocks per turn of a hardware loop (`esp.lp.setup`). 17 instructions
  for 16 × 16 multiply-accumulates, and 15 more a row: at 256 inputs, 286 instructions for 4096
  multiply-accumulates, 1.12 per 16.
- **A row's quantization** (`int8_scale.S`, `QuantizeKernel`): its largest magnitude (four
  running maxima), its scales (two divisions), then four values at a time: `fmul.s`, `fmax.s`,
  `fmin.s`, `fadd.s` of 1.5 · 2²³, `fmv.x.w`, `sb`. Some 11 instructions a value (16 in Rust).
- **A panel's dequantization** (`int8_scale.S`, `DequantizeKernel`): `fcvt.s.w`, two `fmul.s`,
  `fadd.s`, the 16 outputs' scales in registers, four sums at a time. Some 7.4 instructions a sum
  (19 in Rust).

The attention's other scalar work (its keys and values quantized per head, its scores
dequantized with the bias), GELU, the softmax and the norms stay Rust's. Under esp-emu, whose
cycles are not the board's (about one an instruction), a pass of Maia-3 5M in int8 takes 3.36 s
with the Rust kernels and 0.29 s with these: the products 56 ms (3.08 s in Rust), the quantization
31 ms (45), the dequantization 23 ms (59), the rest 183 ms (GELU some 59, the attention's other
work some 110).

## Gaia's P4-B kernels (#83)

Gaia's network on the board is P4-B (gaiachess's `src/nnue_p4/`, `nnue-p4`), whose kernels are
plain Rust (`nnue_p4::scalar`) for the P4: rustc does not know the PIE. gaiachess takes a host's
own under `embedded` (its #502, merged as `555306b2`): **a hook** (`nnue_p4::hook`, reached through
`femtochess_gaia::kernels`), where the host installs function pointers for the kernels it has
(`hook::install`, a `Kernels` of five `Option`s); every kernel left out, and all before the
install, is gaiachess's reference. The firmware installs ours at the start of the application's
thread, at every boot, right after Maia's (`src/start.rs`; the log says `Gaia's P4-B kernels on the
PIE installed (#83)`): every Gaia the application builds evaluates with them. Under `embedded`
gaiachess lays out the arrays the kernels take 16-byte aligned (`repr(C, align(16))`: the weights
in the order of their file, the accumulators of every ply, the Finny table's), as the PIE's 128-bit
loads and stores need; `src/ffi/pie.rs` checks each pointer and runs the reference for one that is not
(none is: `pie-check` counts them).

**Which kernels**: those the profile of P4-B on RV32 showed (#195's harness under qemu, the
firmware's profile with Zba/Zbb/Zbs, per function through a TCG plugin that counts each address's
instructions, attributed to the innermost inlined function by `llvm-symbolizer`; n800's network).
A node of the bench costs 39,380 instructions: the head (`forward`: L1's and L2's products, `dot4`
alone 43 % of the node) 27,905 (70.9 %), the accumulators' moves (`add_sub`, `add_sub2`) 3,914
(9.9 %), the pairwise product (`activate`) 1,585 (4.0 %), the refreshes from the Finny table
(`add_row`, `sub_row`) 593 (1.5 %), and the rest of the search 4,800 (12 %). An evaluation
(gaiachess's `bench::run_eval`: a move's updates, then the output) costs 77,730, 55,570 of them in
`forward`. So the hook carries the four rows and **the output**, the pairwise product then the head
in one call (`hook::Output`: no activations to hand over between the two).

The kernels, in assembly in `components/femtochess_pie` (each file's header holds its contract and
why it equals the reference), reached from `src/ffi/pie.rs`:

- **The rows** (`gaia_rows.S`: `add_sub`, `add_sub2`, `add_row`, `sub_row`), 16 lanes a step of a
  hardware loop of 16 (`esp.lp.setup`): `esp.vldext.s8.ip` loads 16 int8 of a row sign-extended to
  int16 in two registers; `esp.vsub.s16`, `esp.vadd.s16` and their `.ld.incp` and `.st.incp`
  forms subtract and add, loading the next sums and storing the last ones on the way. 7, 10, 6
  and 6 instructions a step: 0.45, 0.64 and 0.39 an element.
- **The pairwise product** (`gaia_head.S`, `femtochess_pie_gaia_activate`), 16 outputs a step of
  16 instructions: `esp.vmax.s16` and `esp.vmin.s16` clamp both halves to 0…255 (the right one at
  0 too, which changes nothing: a product below 0 gives 0 either way), `esp.vmul.u16` multiplies
  and shifts by 9 (SAR; its rounding is CFG's `vxrm`, which the kernel sets to FLOOR and restores),
  `esp.vunzip.8` packs the low bytes.
- **The head** (`gaia_head.S`, `femtochess_pie_gaia_forward`), on gaiachess's own layout (T7's:
  a group's 4 inputs to its outputs, 16 bytes for 4 outputs): one pass over the groups for each 16
  bytes of a group, `esp.vldbc.32.ip` repeating the group's 4 inputs in a register's 4 words and
  `esp.vmulas.s8.qacc.ld.xp` adding each lane's product into QACC while loading the next group's
  weights (2 instructions for 16 products), then the 16 lanes stored, a 4 × 4 transposition
  (`esp.vunzip.32`) and `esp.vadd.s32` sum each output's 4 lanes and add the biases. L1: 8 passes
  of 64 groups, dense (the zero groups the reference skips cost 2 instructions each here, less
  than finding them); L2: 16 of 16. The squared and linear activations, the gate and L3 in the
  core's integer instructions with Zbb's `min`, `max`, `minu` (from v6.1.1 ESP-IDF assembles our
  components with them), a1 · L3's weights in QACC. About 3,100 instructions an output and 500 for
  the pairwise product.

**Bit for bit, where P4-B goes.** The PIE's `esp.vadd.s16`, `esp.vsub.s16`, its QACC and
`esp.vadd.s32` saturate (GAS sets their sat bit), where gaiachess's reference wraps; the two agree
on every sum within range, and P4-B's always are: an accumulator holds the feature transformer's
bias and at most 32 rows of ±128, 64 on the way between two boards (a refresh from the Finny
table), so within the int16 range for biases within ±24,575 (n3200's: −74 to 281); a head's sums
are at most 256 products of 127 by ±128 besides its bias. Each instruction's sat bit at 0 (GAS's
`trunc` operand) would wrap like the reference, but esp-emu 1.6.0 does not run those forms (an
`Illegal instruction`; it runs every saturating one): the kernels keep GAS's default, which ESP-DL
uses too. The `pie-check` build shows what the PIE does beyond ([Engine checks on the board](bring-up-engines.md)).

Under esp-emu (about one cycle an instruction, not the board's time; the `pie-check` run's tables):

| Kernel, a call | PIE | Rust | Speed-up |
|---|---|---|---|
| `add_sub` | 137 | 2,570 | 18.8× |
| `add_sub2` | 187 | 3,082 | 16.5× |
| `add_row`, `sub_row` | 117 | 1,801 | 15.4× |
| `activate` (its wrapper's copy of the 256 bytes out included) | 500 | 3,239 | 6.5× |
| `forward`, the kernel alone (60 % of the groups of activations not zero) | 3,216 | 22,916 | 7.1× |
| the output, as the hook calls it (`activate`, then `forward` on dense activations) | 3,577 | 41,632 | 11.6× |

An evaluation within two moves of 12 positions (its moves' updates and the walk's own moves
included, as `bench::run_eval`): 66,900 cycles with Rust's kernels, 5,801 with the PIE's (11.5×).
A node of a search to depth 8 on four positions (56,829 nodes, the same with both): 32,911 cycles,
6,825 (4.8×): the network is now some 2,000 cycles of a node, the rest of the search 4,800.
