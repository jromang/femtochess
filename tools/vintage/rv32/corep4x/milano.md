# Mephisto Milano and Nigel Short on CoreP4X, 2026-12-21

CB-Emu's `Programs.txt` lists accelerated versions of Ed Schröder's
Milano v1.02 and v1.01 (1991) and Nigel Short (Milano 2.00, 1993).
The version names, nominal speeds and Elo estimates follow that list.
Each 64 KiB image differs from its standard version at three bytes.
The two Milano archives both contain a file called `milano10.bin`,
so the installer identifies each image by its contents.

## Timing

We model the nominal 10 and 20 MHz settings as twice and four times
the standard 4.9152 MHz clock. This is an inference from the ROMs.
The three changed values are 6, 64 and 3 in each standard version,
12, 128 and 7 at 10 MHz, and 24, 255 and 15 at 20 MHz. With a pulse
every 8,192 cycles, the R65C02 sees 1,200 or 2,400 NMIs per second.
A square press still lasts 150 ms.

The last 64 addresses below $2000 control the display, keys and board.
The interpreter reads RAM through $1FBF directly and fetches instructions
from ROM at $2000 and above. It falls back to the paged interpreter for
code in RAM or an instruction that could wrap through $FFFF.

## Keeping time in the two loops

After 1.g4, the 20 MHz program spends much of its time polling two
zero-page bytes. After 1.Na3 it also searches a table using Y as an
index. Both loops only read RAM. The interpreter checks for them at
the relevant opcodes and batches complete iterations up to the next
deadline. It preserves flags, instruction counts and extra cycles for
page crossings. If a read would reach I/O or the next iteration might
cross the deadline, normal execution resumes. The 65C02 tests compare
registers, RAM and instruction counts against the paged interpreter at
each of 99 deadlines, including an NMI.

## First replies

The CoreP4X runs at 400 MHz. Each opening starts a fresh game at
`NORMAL 0:10`. The table gives emulated time divided by wall time
between move entry and the reply. The [full capture](p4-229-milano.csv)
also gives startup and move entry separately. These two openings cover
different amounts of calculation and waiting.

| Program | Archive | Image CRC32 | Profile | 1.Na3 | 1.g4 |
|---|---|---|---:|---:|---:|
| Milano v1.02 | `milano10.zip` | `1727f673` | 10 MHz | 2.6366× | 11.3098× |
| Milano v1.01 | `milanoa10.zip` | `d01a3fb4` | 10 MHz | 2.6432× | 11.5211× |
| Nigel Short | `nshort10.zip` | `06274d61` | 10 MHz | 2.6400× | 11.2940× |
| Nigel Short | `nshort20.zip` | `f1bf7875` | 20 MHz | 1.3188× | 5.9269× |

The [first capture](p4-229-milano-before.csv) used direct memory access
alone. It reached 1.0309× and 0.9650× on Nigel Short 20 MHz. The large
speedup after 1.g4 mainly reflects polling and should not be extrapolated
to positions that require sustained calculation.

All eight replies match the [RV32 reference](../milano.csv). All 24 guest
durations agree within one microsecond. The 20 MHz program also returned
a legal move after [each possible first move](../nshort20-openings.csv)
under QEMU. The host tests exercise all ten level settings
on each profile, check the LCD, play both colours and take back moves on
the 20 MHz model.

## Reproduction

Use the [RV32 tools](../README.md) with the four archives in `rom/`.

```sh
export FEMTOCHESS_ROMS="$PWD/rom"
export FEMTOCHESS_BENCH_SETS="milano10 milanoa10 nshort10 nshort20"
export FEMTOCHESS_BENCH_OPENINGS="b1a3 g2g4"
cargo test --release -p femtochess-retro --lib --test polgar
cargo test -p femtochess-app --lib milano_menu_levels
BENCH_FEATURES=arm bash tools/vintage/rv32/build.sh target/milano-rv32
python3 tools/vintage/rv32/run.py target/milano-rv32 rom \
  $FEMTOCHESS_BENCH_SETS --references > target/milano.csv
```

For the 20 first replies, run each game in a fresh process.

```sh
for move in b1a3 b1c3 g1f3 g1h3 a2a3 a2a4 b2b3 b2b4 c2c3 c2c4 \
            d2d3 d2d4 e2e3 e2e4 f2f3 f2f4 g2g3 g2g4 h2h3 h2h4; do
  FIRST_MOVE="$move" qemu-riscv32 -plugin target/milano-rv32/phases.so \
    target/milano-rv32/bench nshort20 < rom/nshort20.zip
done
```

With those environment variables still set, follow the [board build
and capture instructions](README.md) and decode the boot.

```sh
python3 tools/vintage/rv32/board.py --sets "$FEMTOCHESS_BENCH_SETS" \
  --out target/milano-board target/milano-boot.log
python3 -m unittest discover -s tools/vintage/rv32
```
