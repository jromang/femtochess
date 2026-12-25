# Saitek Kasparov SPARC on CoreP4X, 2026-12-21

The [SPARC modules](../../sparclite.md) use a 20 MHz Fujitsu MB86930
and 1 MiB of DRAM. Both revisions ran with the Galileo host (OSA 1.4).
Revision 518 keeps its original ID and archive, `osa_sparc.zip`.
Revision 512A uses `osa_sparc512a.zip`. Each archive contains the same
Galileo image and four revision-specific EPROMs in U5, U4, U3, U2 order.

## First replies

The ESP32-P4 v3.2 ran at 400 MHz with 128 KiB L2. Each opening
started a fresh game at level E1. Search speed is elapsed guest time
divided by wall time, excluding startup and move entry. The table
compares [one baseline run](p4-229-sparc-before.csv) with the median
of three boots of the optimized firmware. The minimum column gives
the slowest of the three. All twelve searches exceeded 1.20×.

| Revision | Opening | Before | Median | Minimum | Change in median |
|---|---|---:|---:|---:|---:|
| 512A | 1.Na3 e5 | 1.1528× | 1.2294× | 1.2294× | +6.6% |
| 512A | 1.g4 d5 | 2.1321× | 2.2974× | 2.2966× | +7.8% |
| 518 | 1.Na3 e5 | 1.1565× | 1.2302× | 1.2282× | +6.4% |
| 518 | 1.g4 d5 | 2.1446× | 2.2939× | 2.2936× | +7.0% |

The [first](p4-229-sparc.csv), [second](p4-229-sparc-2.csv) and
[third](p4-229-sparc-3.csv) runs also include startup and move entry.
Every run reproduced all four [RV32 replies](../sparc.csv) and matched
the twelve guest durations within one microsecond. The results cover
two positions at one level.

Separate host tests cover nine menu levels, the Galileo, Leonardo and
Renaissance hosts, snapshot replay, castling, en passant and all four
promotion choices.

## Galileo timer handling

After 1.Na3 the HD6303Y executes roughly nine million instructions
outside the short polling loops. Previously each instruction updated
both timers. The new loop tracks elapsed E cycles until the next
compare, overflow or serial event. A register access, interrupt or
sleep transition commits the outstanding time. The board still sees
the starting cycle of each instruction and each slice still ends
at the original board deadline.

A write to a timer register can change the next deadline. The emulator
accounts for the writing instruction separately, including the one
instruction for which a counter write inhibits timer 2. If a batch
reaches a match, it skips the ticks leading up to the match and runs
the original tick loop from the match onward. This preserves output
transitions and the serial clock.

The [HD6301 tests](../../../../crates/retro/src/cpu/hd6301/tests.rs) compare
the new loop with single steps for each deadline from 1 to 256 cycles.
They check instruction start times, memory, timer flags, port activity,
the serial clock and interrupt handling. The board measurements use
the existing SPARClite translator.

## RV32 comparison

The [instruction counts](../../../../docs/measurements/vintage-rv32/hd6301-slices.csv) include both processors
for the OSA sets. With timer updates grouped, the two SPARC revisions
used 9.55% fewer RV32 instructions during search after 1.Na3 and 11.02%
fewer after 1.g4. All 20 replies and all 60 guest durations were
unchanged across ten sets. The Maestro D1 and Analyst D2 searches
used 8.6–8.7% fewer instructions. Startup cost increased by 2.1% for
standalone Galileo and Leonardo. Chess 3008 used 0.8% more instructions
during the short search after 1.g4 and 29.9% fewer after 1.Na3.

An alternative SPARClite translator grouped deadline checks across
memory operations. It reduced RV32 instruction counts by 4.04% after
1.Na3 but improved search speed on the board by only about 1%.
The final build keeps the original translator.

## Reproduction

Install the [RV32 tools](../README.md) and put the combined archives in
`rom/`. From the repository root, collect the reference timings and run
the differential checks.

```sh
export FEMTOCHESS_BENCH_SETS="osa_sparc osa_sparc512a"
export FEMTOCHESS_BENCH_OPENINGS="b1a3 g2g4"
BENCH_FEATURES=sparc bash tools/vintage/rv32/build.sh target/sparc-rv32
python3 tools/vintage/rv32/run.py target/sparc-rv32 rom \
  $FEMTOCHESS_BENCH_SETS --references > target/sparc.csv
BENCH_FEATURES=sparc-check bash tools/vintage/rv32/build.sh target/sparc-check
SPARC_OPCODES=1 qemu-riscv32 target/sparc-check/bench
for name in $FEMTOCHESS_BENCH_SETS; do
  for move in $FEMTOCHESS_BENCH_OPENINGS; do
    FIRST_MOVE="$move" qemu-riscv32 target/sparc-check/bench "$name" < "rom/$name.zip"
  done
done
SPARC_GAME=1 qemu-riscv32 target/sparc-check/bench osa_sparc512a < rom/osa_sparc512a.zip
```

With those environment variables still set, follow the [board build
and capture instructions](README.md). Decode each boot separately.

```sh
python3 tools/vintage/rv32/board.py --sets "$FEMTOCHESS_BENCH_SETS" \
  --out target/sparc-board target/sparc-boot.log
python3 -m unittest discover -s tools/vintage/rv32
```
