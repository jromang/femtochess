# Conchess Plymate Amsterdam on CoreP4X, 2026-12-21

All three profiles run Ulf Rathsman's program on the existing Rockwell
R65C02 emulator. Each has 4 KiB of RAM and 32 KiB of ROM mapped at
$8000–$FFFF. The interrupt divider gives one interrupt every 8,192
CPU cycles, or 976.5625 Hz at 8 MHz.

## Identifying the A2/8

The A2/8 entry follows CB-Emu's `Programs.txt` and the
[MAME 0.254 driver](https://github.com/mamedev/mame/blob/mame0254/src/mame/chess/conchess.cpp).
The driver assigns a 16 MHz crystal and an 8 MHz CPU clock to
`concams8`, while noting uncertainty about the physical module's clock.
[MAME later replaced that entry](https://github.com/mamedev/mame/commit/befb9bf4a8cfdb2b693a32e32535b5eac522c5d8)
with an original 4 MHz dump. The 8 MHz setting here reproduces the
CB-Emu profile. Its catalogue rating of 1940 also comes from CB-Emu.

The A2/8 image (`amsterdam_8mhz.bin`, CRC32 `85005b73`) differs by
five bytes from the combined A2/4 image and by 24 bytes from A2/5.5.
The installer identifies it separately. The existing sets and saved
selections keep their IDs.

## First replies

The CoreP4X ran the diagnostic at 400 MHz. Each opening started a new
game at practice level P2 (L2 in the menu). Search speed is elapsed
machine time divided by wall time from the end of move entry to the
reply. The [board timings](p4-229-conchess.csv) also include startup and
move entry. These results cover two first replies at one level.

| Profile | Installed archive | CPU | 1.Na3 | 1.g4 |
|---|---|---:|---:|---:|
| A2/4 | `concams.zip` | 4 MHz | 3.4789× | 3.6388× |
| A2/5.5 | `concams5.zip` | 5.5 MHz | 2.5319× | 2.7583× |
| A2/8 | `concams8.zip` | 8 MHz | 1.7383× | 1.8569× |

All six replies matched the [RV32 reference](../conchess.csv). All 18
guest durations matched within one microsecond. The host tests exercise
the eight menu settings, check the selected levels on the emulated LEDs,
play both colours and take back moves on the A2/8.

A separate [RV32 run](../concams8-openings.csv) checked the legality
of the A2/8 reply to each of the 20 legal first moves. The longest
searches took 15.25 guest seconds after 1.a4, 1.d3 and 1.h3.
The physical measurements above cover only 1.Na3 and 1.g4.

## Reproduction

Use the [RV32 tools](../README.md) with the three private archives in
`rom/`. From the repository root, run the following commands.

```sh
export FEMTOCHESS_ROMS="$PWD/rom"
export FEMTOCHESS_BENCH_SETS="concams concams5 concams8"
export FEMTOCHESS_BENCH_OPENINGS="b1a3 g2g4"
cargo test --release -p femtochess-retro --test conchess
cargo test -p femtochess-app --lib amsterdam_menu_levels
BENCH_FEATURES=arm bash tools/vintage/rv32/build.sh target/conchess-rv32
python3 tools/vintage/rv32/run.py target/conchess-rv32 rom \
  $FEMTOCHESS_BENCH_SETS --references > target/conchess.csv
```

To check all opening replies under QEMU, run the same bench with
`FIRST_MOVE` set for each fresh game.

```sh
for move in b1a3 b1c3 g1f3 g1h3 a2a3 a2a4 b2b3 b2b4 c2c3 c2c4 \
            d2d3 d2d4 e2e3 e2e4 f2f3 f2f4 g2g3 g2g4 h2h3 h2h4; do
  FIRST_MOVE="$move" qemu-riscv32 -plugin target/conchess-rv32/phases.so \
    target/conchess-rv32/bench concams8 < rom/concams8.zip
done
```

With those environment variables still set, follow the [board build
and capture instructions](README.md) and decode the boot.

```sh
python3 tools/vintage/rv32/board.py --sets "$FEMTOCHESS_BENCH_SETS" \
  --out target/conchess-board target/conchess-boot.log
python3 -m unittest discover -s tools/vintage/rv32
```
