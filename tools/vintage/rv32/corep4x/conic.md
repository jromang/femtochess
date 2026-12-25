# Conic Computer Chess 7012 on CoreP4X, 2026-12-21

CB-Emu's `Programs.txt` credits Stephen Chen with both versions of this
1980 program and lists each at 1070 Elo. The rating is a catalogue
estimate. Both programs run on the existing MOS 6504 emulation at
1 MHz with 1 KiB of RAM and two 6821 PIAs.

The archives each contain a 4 KiB chip called `c11485.u2`. The two
images differ at 404 byte positions. The installer uses the contents
to identify each version. The original keeps its saved selection ID.

## Measurements

The CoreP4X ran the diagnostic at 400 MHz. Each opening started a new
game at level 1. The table gives the emulated time divided by wall time
from the end of move entry to the reply. The [board capture](p4-229-conic.csv)
lists startup and input separately.

| Program | Archive | CRC32 | 1.Na3 | 1.g4 |
|---|---|---|---:|---:|
| Original | `cncchess2.zip` | `b179d536` | 11.6459× | 11.6354× |
| Modified | `cncchess2x.zip` | `4c84af5c` | 11.6740× | 11.6586× |

All four replies match the [RV32 reference](../conic.csv). All twelve
emulated phase durations agree within one microsecond. Under QEMU both
the [original](../cncchess2-openings.csv) and [modified](../cncchess2x-openings.csv)
programs gave the same legal replies to all 20 starting moves. Both played
1...e5 against 1.c4 and 1.e4, and 1...d5 against the other 18 moves.
A separate host comparison at level 1 found no differences in 196 replies
across 20 short games. These results do not establish that the ROMs play
identically in every position.

## Castling

After 1.c4 e5 2.Nh3 Nc6 3.e3 Qf6 4.Nc3 Be7 5.Qg4 Nh6 6.Qe6 Qxe6
7.Rb1 both programs castle kingside. The four LEDs on e8 through h8
light up. Lifting the king turns off e8, leaving both f8 and g8 lit
as legal king destinations. The emulator used to wait for a single
destination. It now recognises the three remaining LEDs and excludes
the rook squares on either side of the board.

The [host tests](../../../../crates/retro/tests/it/conic.rs) continue both
games past kingside and queenside castling. They also cover both colours,
takebacks, promotion and the six menu levels (1, 3, 5, 7, 9 and 11).

## Reproduction

From the repository root, with both archives in `rom/`, use the
[RV32 tools](../README.md).

```sh
export FEMTOCHESS_ROMS="$PWD/rom"
export FEMTOCHESS_BENCH_SETS="cncchess2 cncchess2x"
export FEMTOCHESS_BENCH_OPENINGS="b1a3 g2g4"
cargo test --release -p femtochess-retro --test conic
cargo test -p femtochess-app --lib conic_menu_levels
BENCH_FEATURES=arm bash tools/vintage/rv32/build.sh target/conic-rv32
python3 tools/vintage/rv32/run.py target/conic-rv32 rom \
  $FEMTOCHESS_BENCH_SETS --references > target/conic.csv
```

The bench's `ARM_GAME` switch runs a three-reply test with a takeback
through the shared engine interface. Start each additional opening in
a fresh process.

```sh
for set in $FEMTOCHESS_BENCH_SETS; do
  ARM_GAME=1 qemu-riscv32 target/conic-rv32/bench "$set" < "rom/$set.zip"
done
for set in $FEMTOCHESS_BENCH_SETS; do
  for move in b1a3 b1c3 g1f3 g1h3 a2a3 a2a4 b2b3 b2b4 c2c3 c2c4 \
              d2d3 d2d4 e2e3 e2e4 f2f3 f2f4 g2g3 g2g4 h2h3 h2h4; do
    FIRST_MOVE="$move" qemu-riscv32 -plugin target/conic-rv32/phases.so \
      target/conic-rv32/bench "$set" < "rom/$set.zip"
  done
done
```

With those environment variables still set, follow the [board build
and capture instructions](README.md) and decode the boot.

```sh
python3 tools/vintage/rv32/board.py --sets "$FEMTOCHESS_BENCH_SETS" \
  --out target/conic-board target/conic-boot.log
python3 -m unittest discover -s tools/vintage/rv32
```
