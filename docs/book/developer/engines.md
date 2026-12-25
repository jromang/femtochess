# Engines

## Strong opponent

The New game screen's *Strong* opponent is Gaia, Jean-François Romang and David Rabel's engine
([gaiachess](https://github.com/jromang/gaiachess), GPL-3.0-or-later), at full strength, in the
same process as the rest (`crates/gaia`), built as for the board (its `embedded` option: tables
sized for the ESP32-P4, its protocol lines handed to FemtoChess) and with the board's network,
GaiaNet P4-B (its `nnue-p4` option: 16 mirrored king buckets of 768 inputs, a first layer 256 wide
in 8-bit weights, 3.2 MB; its plain-Rust kernels, the P4's, on the PC too). Its openings vary with
the Polyglot book chosen for the engines. It needs its network on the card, in the simulator as on
the board: `engines/gaia/gaianet-p4b-n3200.bin` (3.2 MB, trained for 3,200 superbatches); without it, or with a file that is not a
P4-B network, the button stays greyed. `--engine gaia` starts with it. The CoreP4X uses the P4's vector instructions for NNUE evaluation (#83).

Gaia uses an 8 MiB transposition table in the simulator. The CoreP4X release reserves
[PSRAM for compressed resources](../board/memory.md#compressed-resources) and uses
4 MiB for Gaia's table alongside the 2 MiB vintage JIT arena. Gaia also needs about
4.5 MiB of histories and search data, a 3.1 MiB network and its stack. Maia uses about
21 MiB in f32 or 6 MiB in int8, the board's format (#155, `crates/maia3/README.md`). A
board says whether they fit together (`Capabilities::maia_and_gaia`): the PC and the CoreP4X do,
the CoreP4X since its Maia is in int8; Maia then stays beside the analysing Gaia (a hint, the
analysis modes, Home's Analyse, the tutor's judge), and a Maia of the tutor's own beside a Gaia
opponent. Gaia is built and searches on a thread of its own (`gaia`), whose stack the board sizes
and places in PSRAM: Gaia builds its search's data on the stack (375 KB) and searches deep (up to
320 KB measured). On a board where they would not fit, **one big engine at a time**: the
analysing Gaia takes Maia's place during a game against Maia, Maia dropped before Gaia is built
and read again from the card once Gaia is done (the hint given, the engine no longer watching) or
when it must play, Gaia dropped first. A change of opponent drops the old engine before it builds
the new one, and one Gaia is never built beside another (`Gaia::new` refuses a second: its network
and its stop flag are the process's). A Gaia opponent is its own analyst; the
vintage machines and the provisional engine are small and stay. On the PC Maia reads in 4 to 8 ms
and Gaia builds in 1 to 6 ms; on the board the card's SPI link makes it seconds
([The engines: memory, stacks and load
times](../board/memory.md#the-engines-memory-stacks-and-load-times)).

## Maia-3 weights

The human-like engine needs Maia-3 weights, converted to safetensors. The web installer
(`tools/installer/`) puts them on the card (`engines/maia3/`) with the voices and the opening
names, from [jromanghf/femtochess-maia3](https://huggingface.co/jromanghf/femtochess-maia3). To
convert them yourself (Python tooling managed by [uv](https://docs.astral.sh/uv/)):

```sh
cd tools/maia3
uv run python convert.py --model maia3-5m --out ~/.cache/femtochess/maia3-5m.safetensors
```

The simulator looks for them on its card, then in `~/.cache/femtochess` (or
`$FEMTOCHESS_MAIA3_DIR`, where the golden tests look); without them it plays a provisional engine.
`cargo run -p femtochess-sim -- --engine maia3-5m --elo 1100` chooses the engine and its level.

Maia also runs in int8 (#155), for the ESP32-P4's PIE: a quarter of the memory (5.1 MiB of weights
instead of 19.9), matching the human moves as well as in f32. `femtochess-maia3 quantize` makes its
weights file (5.4 MB) from the f32 one; `--engine maia3-5m-int8` plays it (that file, else the f32
one quantized at load). The f32 network stays the default for unbundled builds and custom cards. Its arithmetic, accuracy, memory and
speed: [crates/maia3/README.md](https://github.com/jromang/femtochess/blob/main/crates/maia3/README.md).
