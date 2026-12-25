# Fidelity Chess Challenger 1 on CoreP4X, 2026-12-21

CB-Emu's `Programs.txt` lists both versions of Ron Nelson's 1977
program at 810 Elo. This is a catalogue estimate. Both use a 2 MHz
Intel 8080A, 512 bytes of RAM, a keypad and a four-digit display.

## What changes

The two 2 KiB ROMs share the same chip name, `d2316ac_011`. They
differ in 16 bytes, all in the two tables for the seven-segment
display. The installer recognises each version by its contents.
The modified ROM keeps the original keypad, single level and board
orientation when playing White.

The [display test](../../../../crates/retro/tests/it/cc1.rs) enters 1.Na3
using the keys 2, 1, 1, 3 and Enter. Both programs reply 1...d5.
The original display reads `4G4E` (file 4, ranks G and E). The modified
display reads `d7d5`. The emulator reads each version in its own notation.

## Measurements

The CoreP4X ran the diagnostic at 400 MHz. Each opening started a new
game. The table gives the emulated time divided by wall time from
the end of move entry to the reply. The [board capture](p4-229-cc1.csv)
lists startup and input separately.

| Program | Archive | CRC32 | 1.Na3 | 1.g4 |
|---|---|---|---:|---:|
| Original | `cc1.zip` | `4af38ed6` | 12.6999× | 12.7065× |
| Modified | `cc1x.zip` | `0d473990` | 12.6988× | 12.7025× |

All four replies match the [RV32 reference](../cc1.csv). All twelve
emulated phase durations agree within one microsecond. Under QEMU both
the [original](../cc1-openings.csv) and [modified](../cc1x-openings.csv)
programs gave the same legal replies to all 20 starting moves. Both
played 1...e5 against 1.b4, 1.c4 and 1.e4, and 1...d5 otherwise.
After 1.Na3 d5 2.d4, both played 2...Nc6. Taking back the second
move pair and playing 2.Nf3 instead produced 2...d4 on both versions.

In a separate host comparison the programs chose the same moves in
197 replies across 20 short games. The label check covered all 64
squares in both halves of each display before pressing Enter.
The host tests also cover play with both colours, takebacks and
the player's castling. As on the original, promotions are limited
to queens.

## Reproduction

From the repository root, with both archives in `rom/`, use the
[RV32 tools](../README.md).

```sh
export FEMTOCHESS_ROMS="$PWD/rom"
export FEMTOCHESS_BENCH_SETS="cc1 cc1x"
export FEMTOCHESS_BENCH_OPENINGS="b1a3 g2g4"
cargo test --release -p femtochess-retro --test cc1
cargo test -p femtochess-app --lib cc1_menu_levels
BENCH_FEATURES=arm bash tools/vintage/rv32/build.sh target/cc1-rv32
python3 tools/vintage/rv32/run.py target/cc1-rv32 rom \
  $FEMTOCHESS_BENCH_SETS --references > target/cc1.csv
```

The bench's `ARM_GAME` switch runs a three-reply test with a takeback
through the shared engine interface. Start each additional opening in
a fresh process.

```sh
for set in $FEMTOCHESS_BENCH_SETS; do
  ARM_GAME=1 qemu-riscv32 target/cc1-rv32/bench "$set" < "rom/$set.zip"
done
for set in $FEMTOCHESS_BENCH_SETS; do
  for move in b1a3 b1c3 g1f3 g1h3 a2a3 a2a4 b2b3 b2b4 c2c3 c2c4 \
              d2d3 d2d4 e2e3 e2e4 f2f3 f2f4 g2g3 g2g4 h2h3 h2h4; do
    FIRST_MOVE="$move" qemu-riscv32 -plugin target/cc1-rv32/phases.so \
      target/cc1-rv32/bench "$set" < "rom/$set.zip"
  done
done
```

With those environment variables still set, follow the [board build
and capture instructions](README.md) and decode the boot.

```sh
python3 tools/vintage/rv32/board.py --sets "$FEMTOCHESS_BENCH_SETS" \
  --out target/cc1-board target/cc1-boot.log
python3 -m unittest discover -s tools/vintage/rv32
```
