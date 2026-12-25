# Scheduling the Fidelity 68040 search on the ESP32-P4

On 2026-12-22 we compared four JIT modes on a 400 MHz CoreP4X
with 256 KiB L2. Each of three boots ran Stream, Latency, Stagger
and Ahead in that order. Each V11 game started fresh in Fast mode
at the default level. The [capture](p4-229-schedule.csv) contains
48 first replies and 144 phases. We checked each reply against the
[reference](../../../../tools/vintage/rv32/fidelity-exits.csv) and allowed at most one microsecond
of rounding in each emulated phase duration.

## Physical measurements

Medians across three boots. Speed covers the search alone. Total time
includes boot, input, search and diagnostic output. Reads count
[core 1 instruction requests to L2](v11-cache.md#what-the-counters-measure).

| Opening | Mode | Search (s) | Speed | Time vs Stream | Reads | Total (s) |
|---|---|---:|---:|---:|---:|---:|
| 1.Na3 | Stream | 6.4549 | 1.115× | — | 46,455,508 | 8.2853 |
| 1.Na3 | Latency | 6.4235 | 1.121× | -0.49% | 46,394,950 | 8.2404 |
| 1.Na3 | Stagger | 6.4539 | 1.116× | -0.01% | 46,342,225 | 8.2709 |
| 1.Na3 | Ahead | 6.4543 | 1.116× | -0.01% | 46,343,151 | 8.2711 |
| 1.c3 | Stream | 6.4677 | 1.113× | — | 47,304,077 | 8.2804 |
| 1.c3 | Latency | 6.4330 | 1.119× | -0.54% | 47,250,855 | 8.2562 |
| 1.c3 | Stagger | 6.4562 | 1.115× | -0.18% | 47,188,474 | 8.2772 |
| 1.c3 | Ahead | 6.4643 | 1.114× | -0.05% | 47,190,837 | 8.2821 |
| 1.h3 | Stream | 2.0292 | 1.084× | — | 13,833,657 | 3.9104 |
| 1.h3 | Latency | 2.0265 | 1.086× | -0.13% | 13,812,610 | 3.9043 |
| 1.h3 | Stagger | 2.0264 | 1.086× | -0.14% | 13,789,870 | 3.9102 |
| 1.h3 | Ahead | 2.0243 | 1.087× | -0.24% | 13,789,396 | 3.9042 |
| 1.g4 | Stream | 0.2300 | 9.564× | — | 796,224 | 1.7628 |
| 1.g4 | Latency | 0.2308 | 9.530× | +0.35% | 795,442 | 1.7539 |
| 1.g4 | Stagger | 0.2279 | 9.653× | -0.93% | 798,885 | 1.7490 |
| 1.g4 | Ahead | 0.2276 | 9.667× | -1.07% | 795,948 | 1.7502 |

**Latency is the new CoreP4X default.** It beat Stream on all three
boots after 1.Na3 and 1.c3, saving 31.4 and 34.7 ms respectively
on median search time. The median boot across all 12 games per
mode took 1.206 s with Latency and 1.210 s with Stream. Neither
Stagger nor Ahead improved on Latency in the two long searches.

After 1.h3 the median saving was only 2.6 ms, smaller than the
variation between boots. The slowest Latency search ran at 1.085×
after 1.h3. After 1.g4 the median search took 0.8 ms
longer. Median total time fell for all four openings. The fixed
mode order and small sample limit what we can conclude from small
differences.

To reach 1.20× the median search would still need to take 6.6% less
time after 1.Na3, 6.7% less after 1.c3 and 9.5% less after 1.h3.
These first replies in the benchmark firmware cannot establish a
lower bound on speed over a whole game in the normal application.

## How the compiler moves work

* **Stream** uses the [two-iteration vector copy](v11-bursts.md).
* **Latency** looks for independent work to put between a load and
  an instruction that reads its result one or two slots later.
* **Stagger** also separates an arithmetic result from its immediate
  consumer when an independent operation is available.
* **Ahead** first tries to move a load up by two operations, then
  applies Stagger.

The scheduler operates on the ordered portion of the Fidelity search
window after linking and dead code elimination, before compression.
It reuses the linker's entry map. It searches at most six words ahead
and introduces no extra instructions in the guest execution path.
Words removed by the linker consume no execution slots.

Register read and write masks rule out reordering a producer and
consumer, changing an input before its last read or reversing two
writes to a register. All loads and stores share a dependency bit,
so even accesses through different addresses stay in program order.
Entry points, branches, PC-relative operations and Xespv instructions
block motion. The existing cycle checks and side exits stay in place.

## RV32 verification

We ran all 20 legal first moves for both the V11 and V10 in each
mode under QEMU. All 160 replies and emulated boot, input and search
durations matched the reference exactly. Each search and input phase
retained its original instruction count. Across the 20 searches the
totals stayed at 9,190,011,434 RV32 instructions for the V11 and
3,857,123,879 for the V10. Compilation added 486,996 instructions
to each boot for Latency, 1,034,252 for Stagger and 1,240,285 for Ahead.

We counted adjacent producer and consumer instructions within QEMU
translation blocks, weighting each pair by the block execution count.
The sample covers startup through the reply. As in the
[scan profile](v11-loops.md#next-experiment), it includes blocks
at addresses of at least 0x10000000 executed at least 20 times.
The load column counts the subset where the first operation was a
load. These are counts of register dependencies. They give no direct
measure of CPU stall cycles.

| Mode | 1.Na3 all | 1.Na3 loads | 1.h3 all | 1.h3 loads |
|---|---:|---:|---:|---:|
| Stream | 900,903,549 | 44,510,816 | 298,662,942 | 15,025,226 |
| Latency | 865,836,104 | 26,560,324 | 287,058,390 | 8,955,220 |
| Stagger | 675,031,398 | 38,158,734 | 224,646,124 | 12,743,488 |
| Ahead | 675,096,384 | 38,158,734 | 224,672,070 | 12,743,488 |

All three new modes passed the checked opcode suite under QEMU,
each covering 148,590 guest instructions across 137,301 region calls.
We also replayed all four hardware openings against the interpreter
under each new mode. Each matched across 314,424 region calls and
798,756,550 guest instructions.

The normal application image grew by 2,368 bytes to 11,163,392 bytes.
Other targets retain LongCounted as the default.
We installed this image on the CoreP4X. FemtoChess 0.2.2 reported
32 KiB of free internal RAM at the first screen and again 60 seconds
later. The [previous run](v11-bursts.md) reported 33 KiB.

## Next experiment

In the same Latency profile, we counted `andi r,r,-256` followed
by `or r,r,s` as the next use of r within six instructions in the
same block. This pair updates a low byte while preserving the upper
24 bits. The two instructions accounted for 8.56% of the sample after
1.Na3 (75,444,773 pairs) and 8.25% after 1.h3 (24,202,434 pairs).
These shares include required updates and say nothing about their
individual latency.

The [next experiment](v11-byte-test.md) reuses the register holding
the new byte when a second write overwrites the first one. Each side
exit can still restore the complete value before resuming execution.
The earlier [bit analysis](v11-live.md) required a complete register
at every guard and found no reduction in search instructions by itself.

## Reproduction

Follow the [CoreP4X procedure](../../../../tools/vintage/rv32/corep4x/README.md#reproduction) with
`FEMTOCHESS_BENCH_SETS=feagv11`,
`FEMTOCHESS_BENCH_OPENINGS='b1a3 c2c3 h2h3 g2g4'` and
`FEMTOCHESS_BENCH_TRACES=14`. Check for `P4COPY verified` before the
first game on each boot. Keep the serial logs private.

```sh
python3 -B tools/vintage/rv32/cache_trials.py --schedule \
  --out target/schedule.csv target/guard229/mem-{1,2,3}.log
```

For the [RV32 runs](../../../../tools/vintage/rv32/corep4x/v11-icache.md#rv32-checks-and-cache-model),
set `V11_TRACES` to `stream`, `latency`, `stagger` and `ahead` in turn.
Run `JIT_OPCODES=1` with the checked build.
QEMU implements each 16-byte vector transfer with scalar instructions.
Only the CoreP4X executes the Xespv instructions. For an interpreter
comparison, run each of the four openings with the checked build,
setting `FIRST_MOVE` and leaving `JIT_OPCODES` unset.
