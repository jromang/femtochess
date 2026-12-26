# Fidelity V11 feasibility study on 0a95983

The variants that are compared here and in the measurements that follow (`V11_TRACES`,
`FEMTOCHESS_BENCH_TRACES`) are not in the translator: it has the ones that were kept, `latency` for
the ESP32-P4 and `longcounted` for other chips. To build another, check out
[6696557](https://github.com/jromang/femtochess/tree/6696557). The decoders
`trace_trials.py` and `cache_trials.py` still read the captures.

## What would close the gap?

On the [last three CoreP4X boots](../../../../docs/measurements/vintage-rv32/corep4x/p4-229-exits.csv) the median 1.Na3
search took 8.358525 s for 7.200000 guest seconds. At 400 MHz, real
time needs 463.41 million fewer cycles, or 13.86% less elapsed time.
1.20× needs 6.00 s, a 28.22% reduction. These are search-only targets.
The initial model below uses offline RV32 traces. Hardware measurements
of the prototype follow the model.

The most useful experiment is to **compile frequent paths across 68040
branches and link them directly from the first tier**. The first tier
already links blocks. The difference is keeping values, flag expressions
and clock accounting live across those links. Use the existing
translator as the exact fallback. Combine this experiment with a
separate test of code placement.

## Why change how the second tier finds work?

The [current sampler](../../../../crates/retro-cpu/src/rv32/tier.rs) sees
region entries and selected deadline exits and ranks six 64-byte guest
ranges. It cannot see most transitions inside a long linked run. The
[earlier cold replay](../../../../docs/measurements/vintage-rv32/corep4x/p4-229-replay.csv) spent 43 ms on promotions.
Removing this alone would save very little. [Direct LLVM translation
of one routine](../../../../docs/measurements/vintage-rv32/aot.md) saved 0.37% of RV32 instructions on 1.Na3.

Under QEMU, the 1.Na3 reply ran 2,009,695,753 RV32 instructions.
1,891,920,458 ran in dynamic mappings, including 1,877,657,609 in the
main first-tier image. That image alone accounts for 93.4% of all
instructions. Less than 1% of all instructions ran in other dynamic
mappings. Inside the main image the trace includes about 97 million
immediate clock debits followed by a negative-budget branch and
56 million unsigned address comparisons against the RAM limit.

## Trial design

1. Use the [39 entry offsets](../../../../docs/measurements/vintage-rv32/corep4x/v11-trace-starts.csv) as an offline
   pilot. Start with 0x18cc, 0x0292 and 0x1a88. Build from the loaded
   image at runtime and validate the text, mapping and A5 assumptions.
   The offsets are relative to the 16 KiB guest code window. They are
   specific to this build and machine. A general implementation should
   sample internal edges, then relink an immutable replacement image.
2. Select a likely successor at each branch. Check the maximum clock
   cost of the selected path once. If it does not fit, enter the ordinary
   first-tier block at the same PC with its entire budget. On every
   earlier exit charge exactly the executed prefix. Avoid a reserve on
   all calls, which [already slowed both long searches](../../../../docs/measurements/vintage-rv32/corep4x/p4-229.md).
3. Keep N/Z/C/V/X as expressions until a consumer or an exit needs them.
   Record how to recover the exact PC, registers, flags and clocks before
   each potentially failing access. Retain every observable bus access.
   Stop at an unproved write, indirect transfer or variable-cost loop.
   A wrong branch prediction must be cheap. About one in five selected
   path entries leaves early in this model.
4. If the pilot works, test hoisting repeated memory checks for the same
   base and a proven interval. Check alignment, wrap, text boundaries
   and bank identity before any effect. End the proof on a base write.
   Keep the existing path for ROM, devices and aliases. The count of
   range comparisons above includes necessary checks.

This follows the trace selection and recovery principles in
[Dynamo](https://www.cs.cmu.edu/afs/cs/academic/class/15745-f09/www/papers/p1-bala.pdf)
and [QEMU's translator notes](https://www.qemu.org/docs/master/devel/tcg.html).

## How much work would paths cover?

The [model results](../../../../docs/measurements/vintage-rv32/corep4x/v11-trace-model.csv) report visits in the search
phase only. Path ranking used 1.Na3. The other openings test reuse.
The three runs returned 1...e6, 1...Nf6 and 1...e5 respectively.

| Original path bytes | Paths | 1.Na3 coverage | 1.c3 coverage | 1.h3 coverage | 1.Na3 gross opportunity |
|---:|---:|---:|---:|---:|---:|
| 8,190 | 39 | 33.73% | 34.22% | 32.94% | 6.19% |
| 32,752 | 136 | 63.69% | 63.32% | 61.80% | 11.60% |
| 65,532 | 254 | 72.15% | 71.50% | 70.62% | 12.91% |

Coverage is the share of all executed RV32 instructions falling in the
selected paths, including partial executions. Byte counts sum the
original instructions with duplication. The [32 KiB SRAM pool](../../../../boards/corep4x/src/jit/pool.rs)
is shared. Final native code, recovery stubs and alignment must be
measured separately.

Gross opportunity is an optimistic instruction count, **not a speed
forecast**. For 32,752 bytes on 1.Na3 the model finds 56.0 million
repeated debit/test pairs and 121.1 million unused register results.
88.5 million of those results are flag-register writes, already included
in the 121.1 million. The formula is (2 × repeat_tests + unused_results)
/ total_rv32. It assumes perfect knowledge of the executed prefix and
free recovery. Some loads, flags and tests must stay. Neither entry
guards nor branch repair, register spills or compilation are priced.
Increasing the limit from eight checks to sixteen at 32 KiB raises
this estimate only from 11.60% to 11.73%.

## Placement experiment

An independent simulation used 64-byte lines, four ways and 16 KiB
of L1 instruction cache as specified in the
[ESP32-P4 datasheet](https://documentation.espressif.com/esp32-p4_datasheet_en.pdf#page=47).
The table gives millions of simulated line misses during search.

| Move | Original | Compact in address order | By frequency density | Group connected chains | Change vs original |
|---|---:|---:|---:|---:|---:|
| 1.Na3 | 48.35 | 45.84 | 46.07 | 41.98 | −13.17% |
| 1.c3 | 51.36 | 48.33 | 48.87 | 44.89 | −12.60% |
| 1.h3 | 14.19 | 13.38 | 13.52 | 12.30 | −13.31% |

Group overlapping blocks and observed fallthroughs, merge chains
connected by at least 1,000 transfers up to 1 KiB per group, then
order by dynamic instruction count per byte. Use 1.Na3 for the layout.
This is a simple heuristic inspired by [basic block reordering](https://arxiv.org/abs/1809.04676).
The model uses LRU, Linux mapping addresses and the executed blocks.
It omits speculative fetch, added jumps, relocation constraints, cold
code and interference from other tasks. It cannot predict physical
stall cycles. Do not add these percentages to instruction savings.

## Measurement protocol

Trace single-threaded QEMU RV32 with the h8 benchmark, recording
translation block addresses, instruction counts, sizes and execution
order between the fifth and sixth stdout markers in [the phase
harness](../run.py). Compared with the [paired runs](../fidelity-exits.csv)
on the same build, the counts are 200 higher on 1.Na3 and 1.c3 and
100 higher on 1.h3. Match the first
tier's offset table to guest PCs. All three offset tables matched.
Keep raw traces, disassembly and ROMs local.

Start at a guest label consisting of a debit and check. Follow the
most frequent observed edge if its share is at least 60%. Stop before
a repeated block, an indirect transfer, unsupported clock arithmetic,
the ninth debit or the 65th QEMU block. Rank by repeat checks per
original byte in a greedy replay with all candidates enabled. Replay
again with each size limit. Count unused results backwards within each
executed prefix, treating all registers as live at its end, retaining
branches and stores. Exclude unknown blocks. The entry CSV gives
training weights and original block visits before selection.

Compare four builds on the P4 with the same clocks and peripherals.
Use the current reference, placement alone, paths alone and both.
Alternate boots, report medians and ranges, and include first-use
compile time. Use 1.Na3, 1.c3, 1.h3, a later middlegame and 1.g4 as
a short control. Check V10 and V5. Before enabling the new tier,
replay all 20 openings against the interpreter, test interrupt and
guard exits at every boundary, and verify cancellation and takeback.

## Prototype with 136 entry points

The [profile](https://github.com/jromang/femtochess/blob/6696557/crates/retro/src/jit68k/region/emit/profile.rs)
contains relative guest PCs for the 32,752-byte selection in address
order. It contains neither guest instructions nor replies. Only a
16 KiB block at 0x1018000 with the expected A5 anchor and direct ROM
mapping qualifies. Both V10 and V11 use that mapping.

The emitter follows a hint only if it matches a fallthrough or a direct
edge decoded from the current image. An entry pays for at most 15 guest
instructions, subject to the existing instruction-specific restrictions.
If there is too little time it refunds the reservation and runs the
ordinary block. A misprediction refunds the unexecuted suffix and jumps
to the actual successor. Memory guards still resume at the failing
instruction. When a later definition kills a clear of C/V, intervening
guards reconstruct it on exit.

Use the RV32 `h8` build with `V11_TRACES` set to one of the following
values. For the board use `board-bench`, `FEMTOCHESS_BENCH_SETS=feagv11`,
`FEMTOCHESS_BENCH_TRACES=1` and
`FEMTOCHESS_BENCH_OPENINGS="b1a3 c2c3 h2h3 g2g4"`. Each boot runs
all four modes in the same order in a single firmware. Each move
starts a new machine. Split serial output at `BOARDTEST TRACE` before
decoding the phase records.

| Mode | Entry placement | Successor fusion |
|---|---|---|
| baseline | Original blocks | None |
| layout | Copy selected heads together after the linear pass | None |
| inline | Immediately after each ordinary block | Yes |
| grouped | Pack paths together after the linear pass | Yes |

This tests the cost of copying and redirecting entries. The layout
variant does not implement the simulated whole-image chain ordering.
Inline also changes branch distances and the placement of exit stubs.

### Results with duplicate entries

The [paired RV32 counts](../../../../docs/measurements/vintage-rv32/fidelity-paths.csv) compare 0a95983 to
grouped paths. Across the 20 legal first moves, search instruction
counts fell 3.94% on V11 and 3.13% on V10. Boot counts increased 1.44%
and 1.75% respectively. Only six searches on each machine used fewer
instructions. The controls were V4, V5 and Port32t on 1.Na3 and 1.g4.
All 46 pairs matched on replies and emulated phase durations. An
independent native interpreter run also matched all 40 V10/V11 games.
The checked RV32 replay on 1.Na3 verified 337,197,331 V11 instructions
and 119,689,599 V10 instructions. Both V10 takeback scenarios matched.

[Three boots on CoreP4X](p4-229-traces.csv) gave the median search
times below in seconds. The final column is the size of the first
linked PSRAM image, including the offset table and all recovery code.

| Variant | 1.Na3 | 1.c3 | 1.h3 | 1.g4 | Image bytes |
|---|---:|---:|---:|---:|---:|
| Baseline | 8.395 | 8.489 | 2.662 | 0.258 | 435,628 |
| Layout | 9.452 | 9.479 | 2.987 | 0.261 | 446,804 |
| Inline | 9.736 | 9.714 | 3.082 | 0.254 | 472,644 |
| Grouped | 9.020 | 8.986 | 2.874 | 0.262 | 473,604 |

On 1.Na3 the baseline range was 8.394–8.416 s and the grouped range
was 9.009–9.021 s. Grouping reduced executed instructions by 4.27%,
but increased elapsed time by 7.45%. Even copying just the heads
increased elapsed time by 12.59%. The image sizes and results are
consistent with a code locality or branch cost, but these timings
alone cannot distinguish instruction-cache misses from branch stalls.
The baseline here shares the comparison firmware. Its cold boot time
differs from the earlier standalone build.

### Keeping the hot entry in place

Set `FEMTOCHESS_BENCH_TRACES=2` to replace the three copy variants.
The original fallthrough reaches the trace directly. Deadline exits
alone reach the backup copies after the linear pass.

* `strict` accepts a predicted fallthrough only if the next PC has
  no known incoming direct jumps.
* `linear` allows fallthrough across a jump target. Other arrivals at
  the target can still use its standalone entry.
* `inplace` also follows predicted taken edges. The linear scan resumes
  at the first skipped PC, preserving entries for the other path.

To decode three complete serial logs, run the following in
`tools/vintage/rv32`. The decoder checks the moves and guest phase
durations against the last committed reference.

```sh
python -B trace_trials.py --out corep4x/p4-229-traces.csv first-{1,2,3}.log
python -B trace_trials.py --in-place --out corep4x/p4-229-inplace.csv second-{1,2,3}.log
```

[Three more boots](p4-229-inplace.csv) yielded these median search
times in seconds. Use the reference in the same image for comparisons.
There are 96 fresh games across both experiments. All matched the
reference replies and emulated phase times to within one microsecond.

| Variant | 1.Na3 | 1.c3 | 1.h3 | 1.g4 | Image bytes |
|---|---:|---:|---:|---:|---:|
| Baseline | 8.400 | 8.518 | 2.660 | 0.241 | 435,628 |
| Strict | 8.285 | 8.376 | 2.641 | 0.245 | 442,256 |
| Linear | 9.703 | 9.709 | 3.064 | 0.242 | 446,144 |
| InPlace | 9.656 | 9.572 | 3.056 | 0.242 | 463,548 |

Strict 1.Na3 took 8.269–8.352 s versus 8.361–8.417 s for baseline.
The change in median search wall time was −1.37% on 1.Na3, −1.66% on
1.c3, −0.74% on 1.h3 and +1.81% on the short 1.g4 control. Including
boot and input, the median 1.Na3 call went from 10.347 to 10.262 s.
On 1.g4 the call went from 1.810 to 1.834 s. The ordering is fixed and
there were only three boots, so small differences merit confirmation.
The best 1.Na3 search median gives 0.869×. It still needs 1.085 s
(13.10% of its elapsed time) removed to reach real time.

Keep these modes opt-in on the benchmark builds. Production uses the
ordinary pass. With broader fusion, a PC in the middle of a trace can
become a standalone one-instruction entry for other callers. The
synthetic 12-cycle test demonstrates this directly. Its first two
instructions take eight clocks. A standalone TST can now use the next
four, leaving the following BEQ pending. The checked replay compares
the registers, flags, memory and elapsed clocks at that boundary.

For another placement experiment, preserve the original blocks and
their fallthroughs at all shared targets. Measure the frequency of
entries into standalone code, branches to recovery stubs and cache
stalls on P4 before changing the layout again. Increasing the number
of duplicated paths looks unpromising given both hardware comparisons.

The checked in-place RV32 replay on 1.Na3 returned 1...e6 after
337,198,035 verified 68040 instructions. The strict, linear and
in-place modes passed all 132 synthetic deadline and side-exit cases.
The checked replay and hardware measurements used the prototype before
the benchmark-only code was isolated from production. The synthetic
checks were repeated after that separation.
