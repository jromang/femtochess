# Engine checks on the board

The rest of the [bring-up checklist](bring-up.md), once the application has started.

For the engine tests (#157), enable `stack-report`. Each minute the detailed `running:`
report includes the current and minimum free PSRAM since boot, the stack usage of `gaia`
and `engine`, and the task list including any `gaia-helper` threads.

- **At the start**, Maia (the human-like opponent, by default, in int8): `the application started
  in …, its engine built in …` is Maia's reading from the card (its 5.4 MB file, 3 to 5 s
  [estimated](memory.md#the-engines-memory-stacks-and-load-times)): the card's speed, for #48.
- **Strong**: New game, Strong, Start: `engine: Gaia, in …` (Maia gone first; Gaia's first
  construction, 2 to 4 s estimated). Play a few moves: `stack of gaia` (of 786,432 bytes: some
  400,000 never used expected), two `gaia-helper` among the tasks while it searches (its helper, of
  32 KB, and gaiachess's reporter, of 64 KB), no `engine` unless the tutor is on (its own Maia,
  beside Gaia, on `engine`). `A stack overflow in task gaia`: `femtochess_gaia::STACK`. A Depth
  cadence times Gaia's moves, its stack in PSRAM, against the PC's (#83).
- **Analyse** (Home's Analyse, or the analysis mode) for two minutes or more: the depth goes on;
  no `task_wdt` line (the second core's idle task is not watched), the screen and the touches stay
  smooth (the first core); `stack of gaia` during an analysis. Back on Home, the analysis stops at
  once.
- **A hint during a game against Maia** (New game, Human-like): Hint logs `analysis: Gaia built in
  …, beside Maia …` (0.1 to 0.2 s expected once its network is read; nothing when the tutor's judge
  built it already), then `game: the hint, …` after its 1.5 s. No `put away` nor `comes back` line:
  Maia stays beside Gaia (#155), and replies at once to a move played after the hint. The PSRAM's
  lowest free since the boot is then both engines' (some 6 MB left under esp-emu: [The engines:
  memory, stacks and load times](memory.md#the-engines-memory-stacks-and-load-times)).
- **A vintage machine live** (the Stratos, a 68000 machine): `stack of engine`, no `task_wdt`
  line while it thinks.

Then **the bit-manipulation instructions** (#195; [Zba, Zbb and Zbs in the Rust](sizes.md#zba-zbb-and-zbs-in-the-rust-195)). The Rust
runs them from its first lines (std's own code has them), as ESP-IDF's C does since v6.1.1: a
boot that logs `bring-up 1/19` has run them. Otherwise an `Illegal instruction`
fault on a `cpop`, `ctz`, `sh2add`… (the instruction at its `MEPC`: `riscv32-esp-elf-objdump -d
--start-address=…`): this chip lacks them; to report in #195, and the firmware built without them
by taking `-C target-feature=+zba,+zbb,+zbs` out of `.cargo/config.toml`. Then **Gaia's speed**
(#81): the tutor's judge's times to depth 10 and 14 (below) and a Depth cadence's moves (above),
against the PC's; qemu counts some 40,000 RISC-V instructions a node of Gaia's search, 3 % fewer
than without the extensions, and only the board says how many cycles they take.

Then **Maia in int8 on the PIE** (#155). Maia runs in int8 on the board by default, its kernels
installed at every boot without a check: in the log, `Maia's int8 kernels on the PIE installed`
before the bring-up, then `Maia's network in int8 (…)` as the application starts (or, without the
int8 file on the card, `Maia: no int8 file, so …maia3-5m.safetensors is quantized to int8 while it
is read` first). The `pie-check` build is the diagnostic: the board's [kernels](kernels.md) against the
references, bit for bit, and their timing. Build with the check, and keep Maia's int8 weights on
the card for its second half:

```sh
cargo build --release --features pie-check   # then flash it
```

`engines/maia3/maia3-5m-int8.safetensors` on the card: the installer's pack has it (Hugging Face
`jromanghf/femtochess-maia3`, commit 28690621), or `femtochess-maia3 quantize` makes it from the
f32 file (`crates/maia3/README.md`). The check holds the boot up some 2 s before step 1, and some
10 s after step 14 with the file; the kernels are installed after its first half, as without it.
In the log:

- **Before `bring-up 1/19`**: `PIE check: all equal (1123 cases, 347926 values, in …)`. Otherwise
  `PIE check: DIFFERENT, first in <case>: <where>: board …, Rust …`, the case naming the kernel:
  `… rows × … blocks of 16 inputs`, `a layer of …`, `saturation, …` (the panel product),
  `quantization of …`, `dequantization of …`; `saturation` alone different: the PIE's sums wrap
  instead of saturating (`esp.vsmulas.s8.qacc`'s `sat` bit, which GCC sets), which Maia never
  reaches (fewer than 131,072 inputs). Then two tables (report them in #155 and #52): each of
  Maia-3 5M's products, all its panels, the PIE's cycles (its first run, its weights just written,
  then its best of three) against Rust's, their multiply-accumulates a cycle and the speed-up, and
  the products of a pass from them; then the quantization's and the dequantization's cycles a
  value, the board's and Rust's. Under esp-emu (about one cycle an instruction): 14.3
  multiply-accumulates a cycle at 256 inputs, 56 ms of products a pass against 3.1 s in Rust;
  10.9 and 16.2 cycles a quantized value, 7.4 and 18.9 a dequantized sum. On the board, the
  PIE's first runs show what the PSRAM costs (the weights are read from it once a pass).
  - An `Illegal instruction` fault in `femtochess_pie_panel_s8` instead: the PIE or the hardware
    loops not enabled for the task (ESP-IDF's FreeRTOS port enables the PIE at a task's first PIE
    instruction, `rtos_save_pie_coproc`), or an instruction this chip revision lacks (the
    disassembly: `riscv32-esp-elf-objdump -d --disassemble=femtochess_pie_panel_s8
    target/riscv32imafc-esp-espidf/release/femtochess`).
- **After `bring-up 14/19`**, with the file: `PIE check: Maia read in …`, the memory then (`PIE
  check: Maia read, its workspace made: …`), and for each of two positions `PIE check: Maia on
  <FEN>: all 4355 logits equal; Rust … ms, board … ms (…×)` (or `DIFFERENT, first policy logit
  …`), with its table by part: the segments between the network's products (the token projection;
  each block's attention bias, query, key, value, attention, feed-forward 1 and GELU, feed-forward 2;
  the heads), each in all and in the products, the quantization and the dequantization, with the
  Rust kernels and the board's. Under esp-emu: 3.36 s and 0.29 s. Without the file: `no
  …maia3-5m-int8.safetensors on the card: no pass of Maia`.
- **Last**: `PIE check: passed: Maia in int8 runs the board's kernels (installed)`, or `PIE check:
  FAILED (the difference above): Maia in int8 runs the board's kernels all the same (installed);
  report it in #155`: a difference is a bug to report, not a switch.
- A `Load access fault` in `uninstall_priv_desc` while Maia is read: the internal RAM ran out
  ("Rust's heap in PSRAM first", in [The engines: memory, stacks and load times](memory.md#the-engines-memory-stacks-and-load-times)), with Rust's allocations in the PSRAM.

**The switch is made** (decided on 2026-12-17, before the board arrived, and proved under esp-emu
only): the kernels installed at every boot (`src/start.rs`), `maia3-5m-int8` Maia's default on the
board (`femtochess_app::Config::maia_int8`), `maia_and_gaia: true` in `capabilities()`, and the
int8 file in `tools/installer/sd-pack.json`, on by default. What only the board can tell: the
`pie-check` run above (the kernels bit for bit on the real chip, and their cycles, #52); Maia's
time a move in int8 (estimated 0.35 s a pass, with the PSRAM's reads); the card's speed (Maia's
5.4 MB file, Gaia's network); the PSRAM's lowest free with the real Wi-Fi and Bluetooth LE
(`running:` reports with `stack-report`, or under esp-emu, [The engines: memory, stacks and load times](memory.md#the-engines-memory-stacks-and-load-times)); and the
tutor's judge's time to depth 10 and 14 (estimated 3 to 12 s and 30 to 90 s).

Then **Gaia's network on the PIE** (#83, [Gaia's P4-B kernels](kernels.md#gaias-p4-b-kernels-83)). Its kernels are installed
at every boot after Maia's, without a check: `Gaia's P4-B kernels on the PIE installed (#83)`
before the bring-up. The `pie-check` build checks them too, with Gaia's network on the card for
its second half (`engines/gaia/gaianet-p4b-n3200.bin`); under esp-emu it holds the boot up some
1 s more before step 1 and some 10 s more after step 14 (most of it the searches with Rust's
kernels). In the log:

- **Before `bring-up 1/19`**, after Maia's lines: `PIE check: Gaia's kernels: all equal (1570
  cases, 95920 values, in …)`. Otherwise `PIE check: Gaia's kernels: DIFFERENT, first in <case>:
  lane …: PIE …, Rust …`, the case naming the kernel and its inputs (`add_sub, Reachable sums,
  Extremes rows`, `add_row to the ends, …`, `activate, … to move`, `forward, <network>, head …,
  activations …`, `output, …`); or `DIFFERENT paths: N calls ran Rust's kernels`: arrays not
  16-byte aligned, which the hook's contract rules out (gaiachess #502). Then `PIE check: Gaia's
  rows beyond P4-B's reach: 38 of 16384 sums leave the int16 range, the PIE saturates them, as the
  TRM says`: `NOT as the TRM says` would mean the chip's `esp.vadd.s16` or `esp.vsub.s16` does
  something else there, which Gaia never meets, worth a line in #83 all the same. Then the table
  of each kernel's cycles, the PIE's (the best of three) against Rust's (report it in #83). Under
  esp-emu: `add_sub` 137 against 2,570, `add_sub2` 187 against 3,082, `add_row` and `sub_row` 117
  against 1,801, `activate` 500 against 3,239, `forward` 3,216 against 22,916, the output 3,577
  against 41,632.
  - An `Illegal instruction` fault in a `femtochess_pie_gaia_…` function: an instruction this chip
    lacks (the disassembly, as for Maia's), or one esp-emu runs but the chip does not: to report
    in #83, and the hook's kernel left out (`src/ffi/pie.rs`, `GAIA_KERNELS`).
- **After `bring-up 14/19`** and Maia's passes, with the network: `PIE check: Gaia built in …`,
  then `PIE check: Gaia's evaluations: all 9928 equal (within two moves of 12 positions); cycles an
  evaluation …: Rust …, board … (…×)`, for each of four positions `PIE check: Gaia to depth 8 on
  <FEN>: <move>, <N> nodes, both` (or `DIFFERENT: Rust …, board …`), and `PIE check: Gaia's
  searches: 56829 nodes; cycles a node: Rust …, board … (…×); Rust … ms, board … ms at 400 MHz`.
  Under esp-emu: 66,900 and 5,801 cycles an evaluation, 32,911 and 6,825 a node; on the board,
  with the caches and the PSRAM, the real ones (the network's weights are in PSRAM: a head's 12 KB
  read an evaluation, a row's 256 bytes an update; #81). Without the network: `no …
  gaianet-p4b-n3200.bin on the card: no evaluations nor searches of Gaia`.
- **Last**: `PIE check: passed: Gaia's P4-B runs the board's kernels (installed)`, or `PIE check:
  FAILED (the difference above): Gaia's P4-B runs the board's kernels all the same (installed);
  report it in #83`.

What only the board can tell (#83): the kernels bit for bit on the real chip (the run above);
their cycles, an evaluation's and a node's, with the PSRAM's latencies; and Gaia's speed in play,
the tutor's judge's times to depth 10 and 14 and a Depth cadence's moves (with the kernels, under
esp-emu, the judge's depth 10 came 1.85 to 1.90 s after Gaia was built, 9.3 s before: [In
Espressif's emulator](emulator.md)). Whether the head's
weights would gain from internal RAM (12 KB a head, 96 KB for the eight) is the board's to measure
too: here they stay in PSRAM, with the rest of the network.

Then **the tutor, whole** (#90), Maia and Gaia together: Settings › Tutor, "Mistakes and
players", then a game against Maia: `analysis: Gaia built in …, beside Maia …` (the judge), then
`tutor: the judge's lines before 1., depth 10: …` (and 14) while you think, its times the board's;
a blunder (from a set-up position, the move numbers start at 1): `tutor: 1. Bb5: …% of players at
1500 play it (from Maia)` and `tutor: 1. Bb5 ??: … at depth 10, LosesPiece; it stops the game on
the tutor's screen`; a hint: `game: the hint, …`, and no `put away` nor `comes back` line. Then
New game, Strong, Start: `engine: Gaia, in …`, `tutor: its Maia built in …, beside Gaia`, the
shares `(from Maia)` out of the opening tree. Settings › Tutor shows no "not against Maia".

Then switch off from the screen, or press the power button twice: the board should switch off.
