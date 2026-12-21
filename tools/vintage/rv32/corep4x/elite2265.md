# Fidelity Elite Avant Garde 2265 on CoreP4X, 2026-12-21

## Choosing a configuration

The [MAME driver](https://github.com/mamedev/mame/blob/master/src/mame/fidelity/eag68k.cpp#L47-L66)
describes the 1989 Elite Avant Garde 2265 family. The V2, V3 and V4
use a 16 MHz Motorola 68000. Dan and Kathe Spracklen's programs use
the available hash RAM to store information about positions they
have searched.

The two 64 KiB images in each CB-Emu V2 or V3 set match the images
in the following archives byte for byte. Install each archive once.
The existing 1 MiB configurations remain available alongside the
smaller ones. Elo estimates come from CB-Emu's `Programs.txt`.

| Profile | Hash RAM | Archive | CRC32 pair | 1 MiB menu entry | Elo |
|---|---:|---|---|---|---:|
| [V2](../feagv2-openings.csv) | 128 KiB | `feagv4b.zip` | `70f66709`, `bd9258ac` | [2265 (3)](../feagv4b-openings.csv) | 2045 |
| [V3](../feagv3-openings.csv) | 512 KiB | `feagv4a.zip` | `f9c7bada`, `04f97b22` | [2265 (2)](../feagv4a-openings.csv) | 2050 |

The emulated CPU sees hash RAM starting at `0x200000` and ending at
`0x21ffff` on V2, `0x27ffff` on V3 and `0x2fffff` on V4.
The emulator still allocates the maximum buffer. The machine ID
determines which bytes the CPU can access.

## Does the RAM change play?

On the host, we tried all 20 legal first moves with each of the
four configurations. Changing the amount of RAM while keeping
the same program changed three V2 replies and two V3 replies.

| White | V2 | Same program, 1 MiB | V3 | Same program, 1 MiB |
|---|---|---|---|---|
| 1.e4 | e5 | e6 | c5 | e5 |
| 1.d4 | d5 | Nf6 | Nf6 | Nf6 |
| 1.g3 | d5 | e5 | d5 | e5 |

QEMU reproduced all 80 replies. Both programs also
played 1.Na3 d5 2.d4 e6, took back the second move pair and
continued with 2.Nf3 e6. The host tests exercise both colours,
the memory boundaries and all eleven menu levels.

## CoreP4X measurements

The CoreP4X ran at 400 MHz. Each cell represents one fresh game
at the default level. The ratio divides emulated search time by
wall time after move entry. The [board capture](p4-229-elite2265.csv)
also lists startup and input separately.

| Configuration | 1.Na3 | 1.g4 | 1.e4 | 1.d4 | 1.g3 |
|---|---:|---:|---:|---:|---:|
| V2, 128 KiB | 6.0879× | 2.0561× | 2.0360× | 2.1332× | 2.0576× |
| 2265 (3), 1 MiB | 6.5409× | 2.2271× | 2.2480× | 2.2264× | 2.2363× |
| V3, 512 KiB | 6.3224× | 2.1296× | 2.1204× | 2.1376× | 2.1238× |
| 2265 (2), 1 MiB | 6.5078× | 2.2292× | 2.1741× | 2.2192× | 2.2347× |

All 20 replies matched the [QEMU references](../elite2265.csv).
All 60 emulated phase durations agreed to within one microsecond.
Longer games can exercise other parts of the program.

## Reproduction

Follow the [RV32 setup](../README.md) with the two archives in
`rom/`. From the repository root run

```sh
export FEMTOCHESS_ROMS="$PWD/rom"
export EAG_MODELS=feagv2,feagv3
export FEMTOCHESS_BENCH_SETS="feagv2 feagv3 feagv4b feagv4a"
export FEMTOCHESS_BENCH_OPENINGS="b1a3 g2g4 e2e4 d2d4 g2g3"
cargo test -p femtochess-retro --features m68k-jit --test eag68k
cargo test -p femtochess-app --lib elite_2265_menu_levels
BENCH_FEATURES=arm bash tools/vintage/rv32/build.sh target/elite-rv32
python3 tools/vintage/rv32/run.py target/elite-rv32 rom \
  $FEMTOCHESS_BENCH_SETS --references --openings "$FEMTOCHESS_BENCH_OPENINGS" \
  > target/elite2265.csv
```

Follow the [board procedure](README.md) with the same sets and
openings. Decode the serial capture with

```sh
python3 tools/vintage/rv32/board.py --sets "$FEMTOCHESS_BENCH_SETS" \
  --openings "$FEMTOCHESS_BENCH_OPENINGS" --out "$OUT" "$OUT/campaign.log"
```
