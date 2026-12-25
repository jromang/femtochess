# Fidelity cache traffic on CoreP4X

This experiment predates the [256 KiB default and V11 search layout](../../../../tools/vintage/rv32/corep4x/v11-r40.md).
The current firmware also places the main engine stack in PSRAM.

The [trace experiment](../../../../tools/vintage/rv32/corep4x/v11-traces.md) reduced the number of instructions
executed under QEMU, but the wider traces slowed down on CoreP4X.
In the three boots of the in-place comparison on 1.Na3, the median
L1 instruction miss counter on core 1 was 1,070,748,048 for baseline,
1,070,611,654 for Strict, 1,504,229,677 for Linear and 1,564,152,429 for
InPlace. The last two variants also increased the L1 data miss counter
by 25.8% and 24.8%.

## Results on 97475a8 with local instrumentation

The [72 accepted games](../../../../tools/vintage/rv32/corep4x/p4-229-cache.csv) cover three fresh boots per
setting on the same board. All replies matched, and each boot, input
and search duration on the guest clock was within one microsecond of
the RV32 reference. The 128 KiB runs came first. The final 256 KiB
build also reports heap usage between machines. The table shows
medians for search wall time in seconds, guest seconds per wall
second and instruction requests from L2 to external memory on core 1.
The percentage change compares wall time.

| Set | Move | 128 KiB (s) | 256 KiB (s) | Change | 128 speed | 256 speed | 128 reads | 256 reads |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| V11 | 1.Na3 | 8.4307 | 7.7370 | -8.23% | 0.854× | 0.931× | 507,894 | 79,603 |
| V11 | 1.c3 | 8.5026 | 7.8341 | -7.86% | 0.847× | 0.919× | 494,152 | 77,483 |
| V11 | 1.h3 | 2.6725 | 2.4138 | -9.68% | 0.823× | 0.911× | 184,429 | 30,960 |
| V11 | 1.g4 | 0.2380 | 0.2266 | -4.81% | 9.243× | 9.710× | 4,460 | 2,874 |
| V10 | 1.Na3 | 3.4057 | 2.9837 | -12.39% | 2.114× | 2.413× | 308,452 | 54,186 |
| V10 | 1.c3 | 2.5613 | 2.2520 | -12.07% | 2.811× | 3.197× | 213,848 | 41,200 |
| V10 | 1.h3 | 1.1984 | 1.0199 | -14.89% | 1.836× | 2.157× | 130,856 | 25,873 |
| V10 | 1.g4 | 0.1979 | 0.1891 | -4.46% | 11.117× | 11.636× | 3,438 | 2,406 |
| V5 | 1.Na3 | 7.6982 | 3.6730 | -52.29% | 1.000× | 2.096× | 2,642,177 | 421,640 |
| V5 | 1.c3 | 5.9846 | 3.0141 | -49.63% | 1.287× | 2.555× | 1,968,571 | 292,039 |
| V5 | 1.h3 | 2.3714 | 1.3165 | -44.48% | 1.139× | 2.051× | 659,490 | 117,686 |
| V5 | 1.g4 | 0.5615 | 0.5477 | -2.46% | 4.809× | 4.930× | 5,440 | 4,017 |

V11 on 1.Na3 took 8.409–8.453 s with the original L2 and 7.728–7.743 s
with the larger L2. The median full call including boot and input fell
from 10.384 s to 9.526 s. L1 instruction requests to L2 barely moved
(66.301 to 66.252 million), but external instruction requests fell
84.3%. The median search still needs to lose 537 ms or 6.94% to run
7.2 guest seconds in real time. L1 fetch locality is a good next test
now that the external traffic is much lower.

V5 uses both cores and a different worker stack location in the
larger-cache build. Its 52.3% reduction on 1.Na3 measures the combined
change. The full call fell from 9.058 s to 5.034 s. V5 wall time
includes synchronization, so a change in stalls on either core can
also change the time the other spends waiting.

## What the counters measure

The [board sampler](../../../../boards/corep4x/components/femtochess_jit/arenas.c)
reads the cycle counter and the cache access registers in ESP-IDF 6.1.1
for ESP32-P4 revision 3. P4COUNTERS retains its five existing fields.
P4CACHE records ten more fields for core 1, where the engine task runs.
The counters include other work on that core. V5 also has a worker
on core 0, whose next-level requests are outside these new measurements.

* The hit, miss and conflict columns are raw hardware counts. Avoid
  interpreting a miss as one external transaction or one lost cycle.
* L1 reads and writes are requests to the next level. L2 reads and
  writes are requests to external memory. The instruction counts
  include fetches outside the JIT. Data counts include the rest of
  the engine and runtime.
* Counter windows cover boot, input and search separately. Each starts
  with a hardware reset of the selected counters. Both timestamps
  precede the serial output for that phase. The total go time includes
  diagnostic output. Compare the search phase for sustained speed.
* The board reports its build-time L2 size in bytes with P4L2.
  The two settings use 64-byte lines, a 400 MHz CPU, the ordinary
  68040 translator and identical opening order.

## Internal RAM budget

The 256 KiB L2 costs 128 KiB of internal RAM. After Bluetooth startup
the diagnostic reported 252 KiB free with the original 128 KiB L2 and
124 KiB with the larger cache. The engine's 64 KiB stack comes out of
that budget. The availability of a *contiguous* block also matters.

In the first 256 KiB build, the V5 secondary still requested a 16 KiB
internal stack. There were 89, 95 and 87 failed task creations on
the three boots. The engine could return a correct move through its
serial fallback. These runs are excluded from the comparison.

The optional [cache configuration](../../../../boards/corep4x/sdkconfig.l2-256)
selects an external stack for the V5 secondary only. The worker runs
guest code and never writes flash. Its affinity, priority and stack
size stay the same. V10 and V11 use no secondary. The diagnostic now
reports any failed V5 worker creation, and the decoder rejects these
runs and the original pthread failure messages. It also checks the
stack setting before accepting a 256 KiB result. The original 128 KiB
captures predate the stack marker.

All three final 256 KiB boots created the worker without errors.
The engine task reported 59 KiB free before V5 and 42 KiB before
V10 and V11. The largest free internal block was only 30 KiB. Keep
this configuration opt-in pending application tests with the playing
UI, connected boards, audio and network operations. This test ran the
diagnostic firmware with the display and radio initialized.

## Reproduction

The measurements above predate Ethernet support. They used an internal
engine stack for both cache sizes. On newer builds with a 256 KiB L2,
the [instruction placement experiment](../../../../tools/vintage/rv32/corep4x/v11-icache.md) moves that stack
to PSRAM. Use the same firmware for both sides of a layout comparison.

Run from the repository root with the usual CoreP4X toolchain and
the local Gaia positions file prepared as in [the guide](../../../../tools/vintage/rv32/corep4x/README.md).
Build one setting at a time, keeping each application image separately.
Check the generated sdkconfig and the P4L2 line for every build.
Use separate cold boots and keep serial logs outside version control.

```sh
export FEMTOCHESS_GAIA_FENS="$PWD/target/corep4x-bench/positions.txt"
export FEMTOCHESS_BENCH_SETS="feagv11 feagv10 feagv5"
export FEMTOCHESS_BENCH_OPENINGS="b1a3 c2c3 h2h3 g2g4"
unset FEMTOCHESS_BENCH_TRACES FEMTOCHESS_BENCH_REPLAY
# Reference, then larger cache
(cd boards/corep4x && ESP_IDF_SDKCONFIG_DEFAULTS=sdkconfig.defaults \
  cargo build --release --locked --features board-bench)
# Save and run the first image before rebuilding.
(cd boards/corep4x && ESP_IDF_SDKCONFIG_DEFAULTS='sdkconfig.defaults;sdkconfig.l2-256' \
  cargo build --release --locked --features board-bench)
```

Decode the captures with the following command. The reader checks
the twelve games in each boot against the existing RV32 references.

```sh
python -B tools/vintage/rv32/cache_trials.py --out tools/vintage/rv32/corep4x/p4-229-cache.csv \
  target/corep4x-bench/l2-{128,worker}-{1,2,3}.log
```
