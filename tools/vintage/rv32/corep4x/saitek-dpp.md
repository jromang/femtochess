# Saitek Corona II and Turbo King II on CoreP4X, 2026-12-21

CB-Emu's `Programs.txt` lists modified D++ versions of the two 1990
Kasparov machines. The catalogue retains its estimates of 1930 Elo for
Corona II and 1890 for Turbo King II. These ratings have not been
measured here. The original programs keep their IDs and saved selections.

## ROMs and board settings

Each D++ program changes four bytes in the first 32 KiB chip. The
second chip is identical to the one in its original set. The installer
identifies the two chips by content and assembles each complete pair in
bank order. The CRC32 columns below identify the individual chips.

Both machines use the existing W65C02 emulation at 5 MHz. Corona II
has magnet sensors, an LED on every square and a 183 Hz interrupt.
Turbo King II uses pressure sensors with a 200 ms delay, rank and file
LEDs, and a 107 Hz interrupt. Each D++ program uses the same board
settings as its original.

## Checking which program is running

The original and D++ sets give the same first replies on both measured
openings. The Turbo King II programs diverge on their second move at A1.
After 1.Na3 e5 2.d4 the original plays 2...Bb4+ and D++ plays 2...Nc6.
The host regression test checks this line. The RV32 bench also tried
2.Nf3 after taking back 2.d4 and the reply. Both programs played 2...e4.

## Measurements

The CoreP4X ran the diagnostic at 400 MHz. Each opening started a new
game at the default A1 setting. The ratio measures emulated time divided
by wall time from the end of move entry to the reply. The [complete
capture](p4-229-saitek-dpp.csv) lists startup and input separately.
These measurements cover two first replies per program.

| Machine | Archive | First chip | Second chip | 1.Na3 | 1.g4 |
|---|---|---|---|---:|---:|
| Corona II | `corona.zip` | `52568bb4` | `32848f73` | 2.8736× | 2.8665× |
| Corona II D++ | `coronax.zip` | `8b2fd0e7` | `32848f73` | 2.8662× | 2.8624× |
| Turbo King II | `tking.zip` | `b8c6d853` | `7d3f8f7b` | 2.8959× | 2.8759× |
| Turbo King II D++ | `tkingx.zip` | `1057470e` | `7d3f8f7b` | 2.8786× | 2.8759× |

All eight replies match the [RV32 reference](../saitek-dpp.csv).
The 24 guest durations agree within one microsecond. Under QEMU, both
[Corona II D++](../coronax-openings.csv) and [Turbo King II D++](../tkingx-openings.csv)
returned a legal reply to all 20 possible first moves. The host tests
play both colours, take back moves and check level selection on the
emulated LEDs. The menu exposes ten settings on Corona and nine on
Turbo King.

## Reproduction

From the repository root, with the four archives in `rom/`, use the
[RV32 tools](../README.md).

```sh
export FEMTOCHESS_ROMS="$PWD/rom"
export FEMTOCHESS_BENCH_SETS="corona coronax tking tkingx"
export FEMTOCHESS_BENCH_OPENINGS="b1a3 g2g4"
cargo test --release -p femtochess-retro --test stratos
cargo test -p femtochess-app --lib saitek_dpp_menu_levels
BENCH_FEATURES=arm bash tools/vintage/rv32/build.sh target/saitek-rv32
python3 tools/vintage/rv32/run.py target/saitek-rv32 rom \
  $FEMTOCHESS_BENCH_SETS --references > target/saitek-dpp.csv
```

The bench's `ARM_GAME` switch runs a three-reply test with a takeback
through the shared engine interface. Start each additional opening in
a fresh process.

```sh
for set in $FEMTOCHESS_BENCH_SETS; do
  ARM_GAME=1 qemu-riscv32 target/saitek-rv32/bench "$set" < "rom/$set.zip"
done
for set in coronax tkingx; do
  for move in b1a3 b1c3 g1f3 g1h3 a2a3 a2a4 b2b3 b2b4 c2c3 c2c4 \
              d2d3 d2d4 e2e3 e2e4 f2f3 f2f4 g2g3 g2g4 h2h3 h2h4; do
    FIRST_MOVE="$move" qemu-riscv32 -plugin target/saitek-rv32/phases.so \
      target/saitek-rv32/bench "$set" < "rom/$set.zip"
  done
done
```

With those environment variables still set, follow the [board build
and capture instructions](README.md) and decode the boot.

```sh
python3 tools/vintage/rv32/board.py --sets "$FEMTOCHESS_BENCH_SETS" \
  --out target/saitek-board target/saitek-boot.log
python3 -m unittest discover -s tools/vintage/rv32
```
