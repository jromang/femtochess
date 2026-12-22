# Fidelity Elite Avant Garde 2325 on CoreP4X, 2026-12-22

## Which ZIP enables each profile?

The [MAME driver](https://github.com/mamedev/mame/blob/e26608f19f9c8bf268453f40ec58982c82cb5cdc/src/mame/fidelity/eag68k.cpp#L116-L133)
describes the Motorola 68020 versions of model 6117. Both use a
hash table starting at `0x200000`. The last accessible byte is
`0x27ffff` on V6 (512 KiB) and `0x2fffff` on V7 (1 MiB).
The profiles use the existing 68020 timing model and 600 Hz interrupt.

Each row below identifies two 64 KiB images. The SHA-256 digests of
both chips match across the two archive names in each row. Use the
**installed ZIP** name on the SD card. Older CB-Emu collections
use different names, including `feagv7a.zip` for a different program.

| Installed ZIP | Older CB-Emu ZIP | CRC32 pair | 20 MHz profiles | Accelerated profiles |
|---|---|---|---|---|
| `feagv7b.zip` | `feagv6.zip` | `2fa692a9`, `bceb99f0` | [V6](../feagv6-openings.csv), [2325 (3)](../feagv7b-openings.csv) | [V6 25 MHz](../feagv6_oc-openings.csv) |
| `feagv7a.zip` | `feagv7.zip` | `f2f68b63`, `506b688f` | [2325 (2)](../feagv7a-openings.csv) | [V7 (2) 28 MHz](../feagv7a_oc-openings.csv) |
| `feagv7c.zip` | `feagv7a.zip` | `44baefbf`, `951a7857` | [2325 (4)](../feagv7c-openings.csv) | [V7 (4) 28 MHz](../feagv7c_oc-openings.csv) |

The accelerated settings and estimated ratings come from CB-Emu's
`Programs.txt`. It lists the V6 at 2125 Elo for 20 MHz and 2145 for
25 MHz, and both accelerated V7 programs at 2155 for 28 MHz.

## How does clock speed affect play?

The host and RV32 under QEMU agreed on all 140 replies to the 20 legal
first moves across the seven profiles. Both V7 programs with a 28 MHz
option changed their replies on exactly two openings.

| White | V7 (2) and (4) at 20 MHz | V7 (2) and (4) at 28 MHz |
|---|---|---|
| 1.d4 | d5 | Nf6 |
| 1.g3 | d5 | e5 |

The three profiles using `feagv7b.zip` agreed on all 20 first replies.
The two V6 clocks diverged one move later at level A1. After
1.Na3 e6 2.d4 the 20 MHz V6 played 2...d5 and the 25 MHz V6 played
2...Bxa3. Both 28 MHz profiles also played 2...Bxa3. In QEMU all
four took back the second move pair and continued 2.Nf3 Nf6.
Host tests also exercise both colours, all eleven levels and the
RAM boundaries.

## CoreP4X measurements

The CoreP4X ran at 400 MHz. Each cell represents one fresh game at
the default level. The ratio divides emulated search time by wall
time after move entry. The [board capture](p4-229-elite2325.csv)
also lists startup and input separately.

| Configuration | 1.Na3 | 1.g4 | 1.e4 | 1.d4 | 1.g3 |
|---|---:|---:|---:|---:|---:|
| V6, 20 MHz | 2.8890× | 9.2328× | 9.1128× | 9.0433× | 9.2565× |
| V6, 25 MHz | 2.5011× | 8.6720× | 8.6530× | 8.4250× | 8.6953× |
| 2325 (3), 20 MHz | 2.9018× | 9.5477× | 9.1316× | 9.0180× | 9.2292× |
| 2325 (2), 20 MHz | 2.8910× | 9.5658× | 8.6630× | 8.7352× | 8.7620× |
| V7 (2), 28 MHz | 2.2791× | 8.5933× | 8.4902× | 8.3384× | 8.4075× |
| 2325 (4), 20 MHz | 2.9269× | 9.5381× | 9.2840× | 9.0295× | 9.3437× |
| V7 (4), 28 MHz | 2.3061× | 8.5061× | 8.3337× | 8.3907× | 8.5409× |

All 35 replies matched the [QEMU references](../elite2325.csv).
All 105 emulated phase durations agreed to within one microsecond.
These measurements cover five openings per profile. Longer games
can exercise different parts of the program.

## Reproduction

Follow the [RV32 setup](../README.md) with the three installed ZIPs in
`rom/`. From the repository root run

```sh
export FEMTOCHESS_ROMS="$PWD/rom"
export EAG_MODELS=feagv6,feagv6_oc,feagv7a_oc,feagv7c_oc
export FEMTOCHESS_BENCH_SETS="feagv6 feagv6_oc feagv7a_oc feagv7c_oc feagv7b feagv7a feagv7c"
export FEMTOCHESS_BENCH_OPENINGS="b1a3 g2g4 e2e4 d2d4 g2g3"
cargo test -p femtochess-retro --features m68k-jit --test eag68k -- \
  the_machines_play_games every_level_is_taken
cargo test -p femtochess-retro --features m68k-jit --test machines elite_2325
cargo test -p femtochess-app --lib elite_2325_menu_levels
BENCH_FEATURES=arm bash tools/vintage/rv32/build.sh target/elite-rv32
python3 tools/vintage/rv32/run.py target/elite-rv32 rom \
  $FEMTOCHESS_BENCH_SETS --references --openings "$FEMTOCHESS_BENCH_OPENINGS" \
  > target/elite2325.csv
```

Follow the [board procedure](README.md) with the same sets and
openings. Decode the serial capture with

```sh
python3 tools/vintage/rv32/board.py --sets "$FEMTOCHESS_BENCH_SETS" \
  --openings "$FEMTOCHESS_BENCH_OPENINGS" --out "$OUT" "$OUT/campaign.log"
```
