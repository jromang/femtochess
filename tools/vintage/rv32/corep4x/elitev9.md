# Fidelity Elite Avant Garde V9 on CoreP4X, 2026-12-22

## Choosing a profile

The Elite Avant Garde 6117-9 runs Dan and Kathe Spracklen's program on
a Motorola 68030. The [MAME driver](https://github.com/mamedev/mame/blob/e26608f19f9c8bf268453f40ec58982c82cb5cdc/src/mame/fidelity/eag68k.cpp#L853-L863)
uses 32 MHz and mentions a 40 MHz crystal. The
[Schachcomputer.info history](https://schach-computer.info/wiki/index.php?title=Fidelity_Elite_V9)
identifies 32 MHz as the standard clock. The menu offers the faster
40 MHz setting for each program as an accelerated profile.

MAME [maps the four V9 sets to their V7 counterparts](https://github.com/mamedev/mame/blob/e26608f19f9c8bf268453f40ec58982c82cb5cdc/src/mame/fidelity/eag68k.cpp#L1021-L1025).
We compared the SHA-256 digests of both 64 KiB images in each MessNew
archive with the installed images. The installer recognized all eight
chips and produced the four ZIPs below. Install each pair once.

| MessNew ZIP | ZIP on the SD card | 32 MHz | 40 MHz |
|---|---|---|---|
| `feagv9.zip` | `feagv7.zip` | [feagv9](../feagv9-openings.csv) | [feagv9_oc](../feagv9_oc-openings.csv) |
| `feagv9a.zip` | `feagv7a.zip` | [feagv9a](../feagv9a-openings.csv) | [feagv9a_oc](../feagv9a_oc-openings.csv) |
| `feagv9b.zip` | `feagv7b.zip` | [feagv9b](../feagv9b-openings.csv) | [feagv9b_oc](../feagv9b_oc-openings.csv) |
| `feagv9c.zip` | `feagv7c.zip` | [feagv9c](../feagv9c-openings.csv) | [feagv9c_oc](../feagv9c_oc-openings.csv) |

CB-Emu's `Programs.txt` estimates 2160 Elo at 32 MHz and 2180 at
40 MHz. We use those estimates for all four revisions at each clock.
The ratings do not measure differences between the four programs.

## Emulated hardware

The V9 uses the 68030 core with the [V7 memory map](https://github.com/mamedev/mame/blob/e26608f19f9c8bf268453f40ec58982c82cb5cdc/src/mame/fidelity/eag68k.cpp#L599-L611).
The 1 MiB hash table occupies `0x200000` through `0x2fffff`. The
32 KiB of fast RAM starts at `0x800000`. The interrupt rate remains
600 Hz. The core estimates instruction time using the same conversion
as the [68020 Elite](elite2325.md). Performance ratios are relative
to that emulated clock. We have no timing trace from an original V9.

## Verification

The host and QEMU agreed on 160 replies at level A1, covering all
20 legal first moves for each profile. The four revisions chose the
same replies at a given clock. Changing the clock affected exactly
four replies on every revision.

| White | 32 MHz | 40 MHz |
|---|---|---|
| 1.a4 | e5 | d5 |
| 1.d4 | Nf6 | d5 |
| 1.e4 | e5 | e6 |
| 1.g3 | e5 | d5 |

The host exercised all eleven levels and both colours on each
profile. In QEMU, all eight played 1.Na3 e6 2.d4 Bxa3, took back the
last move pair and continued 2.Nf3 Nf6. Enabling the JIT for the
V9's fast RAM preserved all 160 opening replies, their emulated
phase times and the eight takeback sequences.

## Compiling the search routines

The V9 copies search code to the first 16 KiB of its fast RAM.
The 68030 JIT previously linked RAM regions only on the larger
Mephisto boards. The V9 now uses the same translated RAM window
and ROM pages as the 68020 V7. The additional check matches a
68030 with a 32 KiB bank at `0x800000` and 128 KiB of ROM.

For example, after 1.Nh3 the first 40 MHz revision used
[11,653,402,710 RV32 instructions](../elitev9-before.csv) in
the search. With the new window it took
[985,449,696 instructions](../elitev9.csv). The reply remained
1...d5 after 8.20 emulated seconds. We also checked 1.Na3 and 1.g4
on the Elite V7, Elite V11 and Mephisto Genius. Their replies and
emulated phase durations stayed identical in QEMU.

## CoreP4X measurements

The CoreP4X ran at 400 MHz. We divided emulated search time by
wall time spent in the search. Each game started fresh at level A1.
We measured [eight opening moves before the change](p4-229-elitev9-before.csv)
and [all twenty after it](p4-229-elitev9.csv). Both captures list
startup and move entry separately. Longer games can have different costs.

Each column gives the minimum across the indicated openings. The
middle pair of columns compares the same moves in both builds.

| Revision | MHz | Before (8) | After (8) | After (20) | Slowest move after |
|---|---:|---:|---:|---:|---|
| 1 | 32 | 0.2582× | 2.0943× | 1.9001× | 1.h3 |
| 1 | 40 | 0.2062× | 1.7442× | 1.5124× | 1.h3 |
| 2 | 32 | 0.2571× | 2.1055× | 1.8964× | 1.h3 |
| 2 | 40 | 0.2056× | 1.7509× | 1.5124× | 1.h3 |
| 3 | 32 | 0.2572× | 2.1076× | 1.9100× | 1.h3 |
| 3 | 40 | 0.2056× | 1.7546× | 1.5206× | 1.h3 |
| 4 | 32 | 0.2570× | 2.1066× | 1.8992× | 1.h3 |
| 4 | 40 | 0.2063× | 1.7557× | 1.5000× | 1.h3 |

The 32 searches after 1.Na3, 1.a4, 1.Nh3 and 1.c3 ran 7.41 to
8.58 times faster, with a median speedup of 8.33. For example, the
first 40 MHz revision took 4.67 seconds after 1.Nh3, down from
39.76 seconds. The 32 shorter searches after 1.g4, 1.e4, 1.d4 and
1.g3 slowed down by 27% in median guest/wall ratio. Their lowest
ratio was still 6.42×. Across all twenty moves, 1.h3 had the lowest
ratio on every profile.

All 224 replies matched the RV32 references. The 672 emulated phase
durations agreed to within one microsecond. The table uses complete
runs only. A USB disconnection interrupted an earlier optimized run
after 147 replies. Those replies and guest durations matched the
repeat run. The median absolute change in search wall time was 1.34%.

## Reproduction

Follow the [RV32 setup](../README.md) with the four installed ZIPs in
`rom/`. From the repository root run

```sh
export FEMTOCHESS_ROMS="$PWD/rom"
export FEMTOCHESS_BENCH_SETS="feagv9 feagv9_oc feagv9a feagv9a_oc feagv9b feagv9b_oc feagv9c feagv9c_oc"
export FEMTOCHESS_BENCH_OPENINGS="b1a3 g2g4 e2e4 d2d4 g2g3 a2a4 g1h3 c2c3 h2h3 h2h4 a2a3 b2b3 d2d3 e2e3 f2f3 b2b4 c2c4 f2f4 b1c3 g1f3"
export EAG_MODELS="feagv9,feagv9_oc,feagv9a,feagv9a_oc,feagv9b,feagv9b_oc,feagv9c,feagv9c_oc"
cargo test -p femtochess-retro --features m68k-jit --lib --test eag68k --test machines -- \
  elite_v9 the_machines_play_games every_level_is_taken shared_archives_preserve_machine_identity
cargo test -p femtochess-app --lib elite_v9_menu_levels
BENCH_FEATURES=arm bash tools/vintage/rv32/build.sh target/v9-rv32
python3 tools/vintage/rv32/run.py target/v9-rv32 rom \
  $FEMTOCHESS_BENCH_SETS --references --openings "$FEMTOCHESS_BENCH_OPENINGS" \
  > target/elitev9.csv
for set in $FEMTOCHESS_BENCH_SETS
do
  archive=${set%_oc}
  ARM_GAME=1 qemu-riscv32 target/v9-rv32/bench "$set" < "rom/feagv7${archive#feagv9}.zip"
done
```

For the baseline, use the same source with only
`crates/retro-cpu/src/jit68k/region.rs` from [d45e57a](https://github.com/jromang/femtochess/blob/d45e57a/crates/retro/src/jit68k/region.rs)
and set `FEMTOCHESS_BENCH_OPENINGS` to `b1a3 g2g4 e2e4 d2d4 g2g3 a2a4 g1h3 c2c3`.

Follow the [board procedure](README.md) with the same sets and
openings. Decode the serial capture with

```sh
python3 tools/vintage/rv32/board.py --sets "$FEMTOCHESS_BENCH_SETS" \
  --openings "$FEMTOCHESS_BENCH_OPENINGS" --out "$OUT" "$OUT/campaign.log"
```
