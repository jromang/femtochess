# Measure a release on the board

Two measurements go with a release. They answer different questions.

| | Counts | Says |
|---|---|---|
| `cargo xtask bench`, on a PC | The instructions of the processor cores, the network kernels, the engines and the views | Whether the code does more work than it did. The same on any PC, busy or not |
| `board-bench`, on the CoreP4X | The time of Gaia's searches and of each vintage machine's first replies | How long the player waits: caches, memories and the JITs included |

## On a PC

It needs [Valgrind](https://valgrind.org). `--data` adds the engines, whose weights
`cargo xtask data` fetches, and `--full` the vintage machines, whose ROMs are found as
[the tests find them](https://github.com/jromang/femtochess/blob/main/CONTRIBUTING.md#check-a-change).

```sh
cargo xtask bench --full --record 0.3.0      # writes docs/measurements/releases/0.3.0.csv
cargo xtask bench --compare 0.2.9 0.3.0      # two records, case by case
```

The first takes a minute, `--full` some twenty: the ARM's and the SPARC's machines think for tens of
billions of instructions.

A round of each case is counted: a run of two rounds less a run of one, so that what is done once does
not count. The C library is told to use its plainest functions, whatever the processor. The record's
first lines name the compiler, the C library and Valgrind: with others the counts move a little without
a change in the code. To be sure, count both releases on one PC, each in its own worktree.

The same program counts the same twice, to a millionth, but for the views (a ten-thousandth or two) and
the drawing (up to 2 % for the seconds of the clock), where Slint and the hash tables draw lots.

The first record is of 26 December 2026, between releases 0.2.9 and the next:
[`2026-12-26.csv`](https://github.com/jromang/femtochess/blob/main/docs/measurements/releases/2026-12-26.csv).

The network kernels are those of the PC. The board's own, in assembly, are checked and timed by
[the firmware](kernels.md).

## On the board

The diagnostic build plays instead of starting the application: Gaia searches 28 positions to a fixed
depth, then each vintage machine answers 1.Na3 and 1.g4, in the application's threads, with the
screen, the radio and the USB host running. The card holds the networks and the ROMs.

1. Take Gaia's positions from the checkout that `boards/corep4x/Cargo.lock` pins, and build:

   ```sh
   export OUT="$PWD/target/corep4x-bench/0.3.0"
   python3 tools/vintage/rv32/board.py --positions "$GAIA/src/bench.rs" --out "$OUT"
   (
       cd boards/corep4x
       FEMTOCHESS_GAIA_FENS="$OUT/positions.txt" cargo build --release --locked --features board-bench
   )
   ```

2. Install it and record the console, as [the board's README](https://github.com/jromang/femtochess/blob/main/boards/corep4x/README.md)
   says, into `$OUT/campaign.log`, until `BOARDTEST FINISHED`. The measurements start again at each
   boot. Put the usual firmware back afterwards.

3. Read the log:

   ```sh
   python3 tools/vintage/rv32/board.py --out "$OUT" "$OUT/campaign.log"
   ```

   This writes `vintage.csv`, `gaia.csv` and, with the counters, `counters.csv`. It fails if a machine
   is missing or replied another move than under QEMU. A second log, given after the first, fills
   what the first missed.

4. Compare with the release before:

   ```sh
   python3 tools/vintage/rv32/campaigns.py "$BEFORE/vintage.csv" "$OUT/vintage.csv" \
       --gaia "$BEFORE/gaia.csv" "$OUT/gaia.csv"
   ```

   The median, the least and the greatest ratio of each phase, then each opening that takes over 3 %
   longer (`--over` changes that). It fails when a reply has changed.

| Set before the build | To |
|---|---|
| `FEMTOCHESS_BENCH_SETS="feagv5 im01"` | measure these machines alone, without Gaia. Give the same list to `board.py --sets` |
| `FEMTOCHESS_BENCH_GAIA=1` | keep Gaia with them, and `board.py --gaia` |
| `FEMTOCHESS_BENCH_OPENINGS="b1a3 e2e4"` | play other first moves, and `board.py --openings` |

Compare a difference of a few percent over three boots at least: `tools/vintage/rv32/trials.py` gives
the least, the median and the greatest of several logs of one build.

The survey of 23 December 2026, before release 0.2.9, is the first to compare with:
[`survey-2026-12-23.csv`](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/survey-2026-12-23.csv)
and [`gaia.csv`](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/gaia.csv)
(19 December). [Their notes](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/README.md)
give the conditions. A log may hold what is private to the board: keep it out of the repository, and
commit the tables.
