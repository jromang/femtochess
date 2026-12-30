# Physical CoreP4X measurements

The [ChessMachine, cartridges and tapes campaign](additions369.md)
compares the first two openings and six consecutive replies on each of
39 additional programs. It also checks the five GGM modules on both hosts.
The [console and home computer results](additions369.md#console-and-home-computer-cartridges)
cover the eight Atari 2600, Master System, Spectrum, M5 and MSX cartridges.

The [Almeria and motorised board measurements](additions364.md) compare
the first two replies from each of eight additional programs, with the
original Almeria and Portorose as controls.

The [Fidelity V11 and Tasc R40 comparison](v11-r40.md) covers the
256 KiB default and the 68040 search layout. The [V11 side exit
measurements](../../../../docs/measurements/vintage-rv32/corep4x/v11-live.md), [indexed board scans](../../../../docs/measurements/vintage-rv32/corep4x/v11-loops.md),
[register forwarding](../../../../docs/measurements/vintage-rv32/corep4x/v11-width.md), [counted loop clock checks](../../../../docs/measurements/vintage-rv32/corep4x/v11-deadlines.md),
[longword copies](../../../../docs/measurements/vintage-rv32/corep4x/v11-memory.md), [P4 vector loops](../../../../docs/measurements/vintage-rv32/corep4x/v11-bursts.md) and
[instruction scheduling](../../../../docs/measurements/vintage-rv32/corep4x/v11-schedule.md)
cover the subsequent JIT optimizations. The [byte write and zero test
experiment](../../../../docs/measurements/vintage-rv32/corep4x/v11-byte-test.md) compares three more variants.
The [relative address experiment](../../../../docs/measurements/vintage-rv32/corep4x/v11-relative.md) measures the cost
of keeping 68040 address registers relative to guest RAM.
Earlier measurements below use the settings documented for each run.

The [Novag Star Sapphire measurements](../../h8s.md#corep4x)
cover all 20 legal first moves and a continuous 15-move game.

The [Fidelity Elite 2325 measurements](elite2325.md) compare V6 and V7
on the 68020 with 512 KiB or 1 MiB of hash RAM.
The [Fidelity Elite V9 measurements](elitev9.md) compare the four
program revisions on the 68030 at 32 and 40 MHz.

The [Fidelity Elite 2265 measurements](elite2265.md) compare the V2
and V3 with their matching 1 MiB configurations.

The [Genius 68030 measurements](genius66.md) cover v4.01, v4.00
and London at 33 and 66 MHz.

The [Mephisto 68020 measurements](modular24.md) cover all three
Portorose revisions, Lyon, Vancouver and London at both clock speeds.

The [Berlin 68000 measurements](berlin24.md) compare the
interpreter and RV32 compiler on three programs at both clock speeds.

The [Chess Challenger 1 measurements](cc1.md) compare the original and
modified coordinate displays on the 2 MHz 8080.

The [Conic 7012 measurements](conic.md) compare the original program
with the modified CB-Emu version at 1 MHz.

The [Saitek D++ trials](saitek-dpp.md) compare Corona II and Turbo King II
with their modified programs.

The [Milano and Nigel Short trials](milano.md) cover the four
accelerated CB-Emu profiles at 10 and 20 MHz.

The [Conchess Plymate Amsterdam trials](conchess.md) compare the 4,
5.5 and 8 MHz profiles.

The [SPARC trials](sparc.md) cover revisions 512A and 518 on Galileo.

The [Maestro trials](maestro.md) and [Analyst trials](analyst.md) cover all
twelve Maestro and eight Analyst revisions. Analyst B uses Renaissance
and the other modules use Galileo.

The [Conic 7013 measurements](../korchnoi.md) cover level 1 with a model of the OKI interface.

The [U880 measurements](../u880.md) cover the LC 80 Export, Poly-Computer 880
and the second SLC 1 program.

See the [Mini Sensory Z8 measurements](../../../../docs/measurements/vintage-rv32/z8.md) for the 1981 Fidelity
board and both available program cartridges.

The 2026-12-19 run used an M5Stack CoreP4X, ESP32-P4 revision 3.2 at
400 MHz, 32 MiB PSRAM, ESP-IDF 6.1.1 and a 128 GB exFAT card. The
instrumented release build uses the same engine tasks, priorities, PIE
kernels, memory protection and JIT configuration as the standard firmware.
The display, radio and USB drivers were running. No other engine was
searching. The build was based on 727e37c with the startup screen and
instrumentation added locally. The diagnostic application was 10,932,864
bytes (SHA-256 `4e38211fcbfa11861b3c9fea0b3f75a5b3fdc62a15cf8eb7183dda433770c6fc`).

## GaiaChess

[Per-position results](gaia.csv) use GaiaChess 4.5.1 at 555306b, one
search thread on core 1, 4 MiB hash, GaiaNet P4-B n3200, full strength
and the board's PIE kernels. The network loaded once in 2.527 s. Timing
covers `Gaia::nodes_to_depth`, including clearing the hash and histories
before each position. It excludes loading and serial output. The benchmark
uses the 27 FENs in GaiaChess's `src/bench.rs`, indexed from zero.
The best move and node count matched a separate PC run in all 28 cases.

| Position | Depth | Nodes | Wall time | Nodes/s |
|---|---:|---:|---:|---:|
| All 27, total nodes divided by total wall time | 9 | 440,788 | 35.866775 s | 12,290 |
| Initial position, separate search | 12 | 36,529 | 2.648416 s | 13,793 |

## Vintage

### Full survey on 23 December 2026

The [complete measurements](survey-2026-12-23.csv) cover 494 opponents in one
boot of a 400 MHz CoreP4X with 256 KiB L2. Each opening started a fresh game
in Fast mode at the default level without an optional cartridge. The
[catalogue](https://jromang.github.io/femtochess/vintage/) uses this run for both
searches. See [issue #209](https://github.com/jromang/femtochess/issues/209) for
the comparison with earlier builds.

For each ROM profile, divide guest search time by wall time for each opening
and take the lower ratio. The median was 3.63×. Counts use the unrounded times.

| Slower search after 1.Na3 and 1.g4 | ROM profiles |
|---|---:|
| At least 2× | 407 |
| 1.20× to below 2× | 77 |
| 1× to below 1.20× | 8 |
| Below 1× | 0 |

All 984 replies matched the RV32 references. With boot and move entry included,
490 of 492 profiles kept pace in every phase. Only startup fell short for
`gen32a_oc` (0.976×) and `mm4tk` (0.992×). A book reply can inflate the search
ratio. These opening samples do not predict performance across a whole game.

The two built-ins are separate. MicroChess reached 14.13× and 14.15×.
Turochamp has no reference clock, so use `go_us` for its full calls
(13.56 ms and 11.98 ms).

To repeat this survey, follow [Reproduction](#reproduction) at
[2e70115](https://github.com/jromang/femtochess/commit/2e70115dc308ba9bc720388b15d81efb7276e052)
with ESP-IDF 6.1.1. Set `FEMTOCHESS_BENCH_SETS` to all 494 registry IDs in order
and pass that list to `board.py --sets`. Use the default openings and traces.

### Earlier measurements

The [ARB V2 and Fidelity V4 trials](../../../../docs/measurements/vintage-rv32/corep4x/margin.md) compare RAM scans and
display writes on the same board before and after batching.

The [block optimization measurements](../../../../docs/measurements/vintage-rv32/corep4x/block-flow.md) cover the V5
scheduler, 68k comparisons and register use across linked RV32 branches.

The [LLVM comparison](../../../../docs/measurements/vintage-rv32/corep4x/llvm-68k.md) follows the V5 and V11 hot paths
from RV32 assembly to timings on the physical board.

The [deadline and display measurements](../../../../docs/measurements/vintage-rv32/corep4x/deadlines.md) cover SPARC, V5,
V10 and V11 on the physical board.

The [JIT exit and chaining measurements](../../../../docs/measurements/vintage-rv32/corep4x/chains.md) compare nine
machines and identify expensive returns to the interpreter.

The [search-only measurements and RV32 library checks](search.md)
compare first replies and replays with the same guest memory, then
check SLJIT and asmkit against the firmware's instruction encodings.

The [optimizing JIT work log](tier2.md) covers automatic recompilation
and the nine-set campaign on 68k, SPARC, H8, H8S and AVR hardware models.

The [SRAM and code size measurements](../../../../docs/measurements/vintage-rv32/corep4x/sram.md) revisit both OSA modules,
the V5 and the V11 and check three additional machines with the updated JIT.

The [four-machine follow-up](../../../../docs/measurements/vintage-rv32/corep4x/hot-blocks.md) compares Brute Force,
Kasparov SPARC, V5 and V11 across four builds on this board.

The [multi-CPU JIT follow-up](../../../../docs/measurements/vintage-rv32/corep4x/linked-cpus.md) tracks the ten sets
previously below real time and two controls, including individual results
for both openings and the second MC68000 run.

See the [68k JIT follow-up](../../../../docs/measurements/vintage-rv32/corep4x/jit68k.md) for updated measurements on 19
of these sets and a 12-move Portorose game. The full baseline below
remains available for comparisons.

**398 of 413 ROM sets** kept pace in all six timed phases. For the two
reply phases, 377 reached at least 1.20× on both, 21 reached 1× with
less than 20% headroom and 15 missed 1× on one or both moves. All 826
ROM replies matched the previous RV32 tests. The built-in programs also
returned four legal moves. MicroChess reached 14.06× and 14.08×.
Turochamp took 16.88 ms and 12.29 ms. See [the full table](https://github.com/jromang/femtochess/issues/107#issuecomment-7871396561)
and [the support inventory](https://github.com/jromang/femtochess/issues/209).

| Five slowest sets by minimum search speed | 1.Na3 | 1.g4 |
|---|---:|---:|
| Portorose 68030 (`port32t`) | 0.348× | 3.03× |
| Elite Avant Garde V5 (`feagv5`) | 0.424× | 1.025× |
| Kasparov SPARC (`osa_sparc`) | 0.484× | 0.920× |
| Elite Avant Garde V11 (`feagv11`) | 0.591× | 6.83× |
| TM Berlin prototype (`berl32t8p`) | 0.814× | 1.93× |

[Per-move results](vintage.csv) use the default levels in the machine
registry and Fast mode. Each reply starts with a fresh engine. The
archives come from the SD card, with no optional HG modules. The timers
cover the emulated machine's power-up, input of the opening move, then
the wait for the machine's answer. Times are in microseconds. The
`*_x` columns divide the guest time by the wall time for that phase.
`go_us` includes the whole engine call, including snapshots and printing
the individual measurements. Reading and unpacking the ZIP precede it.

The original program may use a book move. Two openings give comparable
samples across machines, with no guarantee of sustained speed at other
levels or on longer searches. Guest time follows each emulator's timing
model. MicroChess uses KIM-1 cycles at 1 MHz for the whole reply.
Turochamp has no hardware clock. Only its elapsed time is meaningful.

## P4 cache arbiter check

On 2026-12-19 we repeated the [Gaia searches](../../../../docs/measurements/vintage-rv32/corep4x/cache-gaia.csv) and
[six 68k sets](cache-68k.csv) on the same board with the
[ESP-IDF 6.1.1 backport](../../../../docs/book/board/architecture.md#esp32-p4-cache-arbitration-during-startup).
The diagnostic build used 6c7bb3e plus the backport. The application
SHA-256 was `3e4566853e4644e051b82569cf564802c307c1a4238041ebbc0a2a158a684037`.
The serial log confirmed the switch from strategy 0 to monitored strategy 2.

All 28 Gaia moves and node counts matched [the original run](gaia.csv).
The 27 depth-9 searches took 36.311928 s in total (12,139 nodes/s,
down 1.23%). The depth-12 search took 2.640419 s (13,835 nodes/s,
up 0.30%). The 12 vintage replies and all emulated phase times matched
the [68k JIT run](jit68k.csv). Total wall time for the 12 searches went
from 44.310 to 44.647 s. Each measurement was taken once per build.
These differences include run-to-run and binary layout variation.

| Slower of the two searches | Previous JIT | Monitored |
|---|---:|---:|
| TM Berlin prototype | 1.258× | 1.225× |
| TM Lyon 50 MHz | 1.270× | 1.243× |
| TM London 50 MHz | 1.127× | 1.113× |
| TM Vancouver 50 MHz | 1.174× | 1.156× |
| Portorose 68030 | 1.655× | 1.662× |
| Fidelity Elite Avant Garde V11 | 0.645× | 0.643× |

## Reproduction

[Measure a release](../../../../docs/book/board/campaign.md) has the usual campaign and its comparison
with another. What follows is about the other modes.

Use a card provisioned with the networks and your ROM sets. From the
repository root, set `GAIA` to the checkout pinned in the board's
Cargo.lock. The FEN list stays in the build directory.

```sh
export OUT="$PWD/target/corep4x-bench"
python3 tools/vintage/rv32/board.py --positions "$GAIA/src/bench.rs" --out "$OUT"
(
    cd boards/corep4x
    export FEMTOCHESS_GAIA_FENS="$OUT/positions.txt"
    cargo build --release --locked --features board-bench
)
```

Follow the [board instructions](../../../../boards/corep4x/README.md)
to install the diagnostic build and capture its USB console. It runs
the checks at every boot before the game. A complete run ends with
`BOARDTEST FINISHED`. Rebuild with `cargo build --release` and reinstall the regular game image afterwards.
For a partial repeat, set `FEMTOCHESS_BENCH_SETS` before building to a
space-separated list of set IDs. This skips Gaia and filters the registry.
For the cache check, also set `FEMTOCHESS_BENCH_GAIA=1` before building
and pass `--gaia --sets "$FEMTOCHESS_BENCH_SETS"` to the decoder.
The six IDs are `port32t berl32t8p lyon32t8 lond32t8 van32t8 feagv11`.

Set `FEMTOCHESS_BENCH_COMPARE_REGIONS=1` to run the same selection twice
in one boot, before and after registering the RV32 region publisher. This
only changes linked regions. Other acceleration remains enabled. Capture
through the second `BOARDTEST FINISHED`, split the log at `P4REGIONS ON`
and decode each half separately.

```sh
python3 tools/vintage/rv32/board.py --out "$OUT" "$OUT/campaign.log"
```

The parser accepts additional logs for retries. The last complete timing
for each opening wins. It compares the ROM replies with the previous
RV32 runs, checks coverage and returns a nonzero exit status for a
missing result or a different move. Keep raw USB logs private.

## Repeated trials and V5 diagnostics (#229)

Use a fresh output directory per build. Capture one complete serial log per
trial, with the same set filter, default levels and Fast mode. Keep logs and
ROMs private. From the repository root, run

```sh
python3 -m unittest discover -s tools/vintage/rv32
python3 tools/vintage/rv32/trials.py --out target/corep4x-bench/baseline \
  --sets "feagv5 feagv11 osa_sparc osa_bforce feagv10" \
  target/corep4x-bench/trial-{1,2,3}.log
```

The decoder checks the two fresh openings against the recorded RV32 replies.
The two built-ins have no RV32 reference. Each trial has its own
CSV files. The summary gives the minimum, median and maximum guest/wall
ratio by opening and phase. Decode replays separately with board.py --replay.

To include the host regression games, set the filter and generate the
continuations **before** building the diagnostic above. Leave
`FEMTOCHESS_BENCH_REPLAY` unset. Each comma-separated game names a set
and supplies only White's moves. The machine starts afresh for the game
and plays Black throughout, retaining its state between replies.

```sh
export FEMTOCHESS_BENCH_SETS="feagv5 feagv11 osa_sparc osa_bforce feagv10"
export FEMTOCHESS_BENCH_LINE="$(python3 tools/vintage/rv32/trials.py \
  --emit-lines --sets "$FEMTOCHESS_BENCH_SETS")"
```

After three separate boots, check both sides of each game against
[`golden.tsv`](../../../../crates/retro/tests/it/golden.tsv) and compare
the search ratios per turn in `line-summary.csv`. The two fresh openings
still appear in `summary.csv`.

```sh
python3 tools/vintage/rv32/trials.py --golden --sets "$FEMTOCHESS_BENCH_SETS" \
  --out target/corep4x-bench/games target/corep4x-bench/trial-{1,2,3}.log
```

The [Tasc Final ChessCard](chesscard.md) runs four G65SC02 programs.
Each has a reference and a board capture for all twenty first moves.

The [Fidelity cache comparison](../../../../docs/measurements/vintage-rv32/corep4x/v11-cache.md) uses the additional
`P4CACHE` records to distinguish L1 miss counts from requests to L2
and external memory. Its four-opening captures use `cache_trials.py`.
The [V11 instruction placement experiment](v11-icache.md) compares block
ordering and register assignment with the same cache settings in one image.
The [V11 cycle budget experiment](../../../../docs/measurements/vintage-rv32/corep4x/v11-budget.md) then shares deadline and
memory checks across likely paths. Its Reuse diagnostic passed real time
on all four first replies across three boots at 400 MHz.
The [indexed byte experiment](../../../../docs/measurements/vintage-rv32/corep4x/v11-bytes.md) reduces the median search
time by another 1.20% to 1.46% on the three long openings. It also
compares cancellation and takeback under QEMU with and without a
shared search table.
The [indirect branch experiment](../../../../docs/measurements/vintage-rv32/corep4x/v11-returns.md) uses guarded links
for frequent RTS and JMP destinations. Multi improves all nine long
searches over Pairs, reaching 1.060× on 1.Na3. Testing six destinations
at a single jump increases cache traffic and costs time on the P4.
The [cache placement experiment](../../../../docs/measurements/vintage-rv32/corep4x/v11-split.md) moves recovery code
and prediction misses out of the hot blocks. Cluster cuts requests to
L2 by 5.44% to 5.71% on the three long openings, reaching 1.072× on 1.Na3.
The [next experiment](../../../../docs/measurements/vintage-rv32/corep4x/v11-live.md) moves calculations needed only on
failed checks into the corresponding recovery code.

The cycles column now uses a stable high-low-high read on RV32. Old logs
still contain only the low 32 bits. Cache misses include other tasks on each
core. For a separate V5 run, build with --features bench-waits instead of
--features board-bench. Compare wall time against the baseline to measure
instrumentation overhead. The additional waits.csv reports cycles per role
and phase for linked native work, polling inside generated handoffs, Rust
polling and interpreter steps in the linked 68000 engine. Native work excludes
the measured native polls. These categories do not cover scheduler work,
scan shortcuts or time before the JIT is installed. Each short interval must
fit in 32 bits (10.74 seconds at 400 MHz). Totals are accumulated in 64 bits.
Use physical board measurements for speed claims.

See the [physical measurements for issue #229](../../../../docs/measurements/vintage-rv32/corep4x/p4-229.md) for all three builds and the separate replay run.
The [five-machine retest](../../../../docs/measurements/vintage-rv32/corep4x/p4-229-lines.md)
adds six consecutive replies per machine, verified against the host games.
