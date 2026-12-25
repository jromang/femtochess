# Relative addresses in the Fidelity 68040 JIT

On 2026-12-23 we compared four JIT modes on a 400 MHz CoreP4X
with 256 KiB L2. Each of three boots ran Latency, RelBoard, RelStack
and RelSet in that order. Each V11 game started fresh in Fast mode
at the default level. The [capture](p4-229-relative.csv) contains
48 first replies and 144 phases. We checked each reply against the
[reference](../../../../tools/vintage/rv32/fidelity-exits.csv) and allowed at most one microsecond
of rounding in each emulated phase duration.

## Physical measurements

Medians across three boots. Speed covers the search alone. Total time
includes boot, input, search and diagnostic output. Reads count
[core 1 instruction requests to L2](v11-cache.md#what-the-counters-measure).

| Opening | Mode | Search (s) | Speed | Time vs Latency | Reads | Total (s) |
|---|---|---:|---:|---:|---:|---:|
| 1.Na3 | Latency | 6.4321 | 1.119× | — | 46,365,044 | 8.2628 |
| 1.Na3 | RelBoard | 6.4593 | 1.115× | +0.424% | 47,384,487 | 8.3699 |
| 1.Na3 | RelStack | 6.4551 | 1.115× | +0.358% | 47,749,501 | 8.3609 |
| 1.Na3 | RelSet | 6.4551 | 1.115× | +0.358% | 47,740,562 | 8.3608 |
| 1.c3 | Latency | 6.4481 | 1.117× | — | 47,205,286 | 8.2682 |
| 1.c3 | RelBoard | 6.4813 | 1.111× | +0.515% | 48,626,739 | 8.3959 |
| 1.c3 | RelStack | 6.4811 | 1.111× | +0.513% | 49,129,458 | 8.3868 |
| 1.c3 | RelSet | 6.4756 | 1.112× | +0.426% | 49,067,801 | 8.3829 |
| 1.h3 | Latency | 2.0173 | 1.091× | — | 13,795,006 | 3.8969 |
| 1.h3 | RelBoard | 2.0330 | 1.082× | +0.777% | 14,150,853 | 4.0053 |
| 1.h3 | RelStack | 2.0258 | 1.086× | +0.419% | 14,258,934 | 3.9801 |
| 1.h3 | RelSet | 2.0253 | 1.086× | +0.397% | 14,271,697 | 3.9938 |
| 1.g4 | Latency | 0.2311 | 9.520× | — | 781,009 | 1.7661 |
| 1.g4 | RelBoard | 0.2317 | 9.493× | +0.280% | 775,707 | 1.8475 |
| 1.g4 | RelStack | 0.2314 | 9.506× | +0.140% | 774,493 | 1.8446 |
| 1.g4 | RelSet | 0.2322 | 9.473× | +0.490% | 775,048 | 1.8449 |

**Keep Latency on the CoreP4X.** For 1.Na3, 1.c3 and 1.h3 the
three variants were slower in all 27 comparisons with Latency on
the same boot. RelSet took an extra 46 to 75 ms per boot across
those three searches. Its median instruction requests to L2 rose
by 3.0% to 3.9% despite the lower RV32 instruction counts below.
The counters do not isolate the cost of the new instruction layout.
The fixed run order and three boots also limit how precisely we can
distinguish small differences.

The median boot phase across 12 games per mode took 1.213 s for
Latency, 1.295 s for RelBoard, 1.291 s for RelStack and 1.293 s for
RelSet. This includes JIT compilation. The search times above exclude
this extra startup cost.

The lowest median speed for Latency here was 1.091× after 1.h3.
To reach 1.20× on that opening, the search needs to take at most
1.8333 s for 2.2 s of guest time, a reduction of 184 ms or 9.1%.
These first replies do not bound the speed of a full game.

## Address representation

The [byte experiment](v11-byte-test.md#next-experiment) found frequent
base subtractions while translating guest addresses. This experiment
keeps selected address registers as 32-bit wrapping offsets from the
guest base throughout the linked image.

* **Latency** keeps absolute guest addresses and uses
  [load scheduling](v11-schedule.md).
* **RelBoard** keeps A4 relative. The V11 often indexes the board with A4.
* **RelStack** keeps A7 relative, including across stack pushes and pops.
* **RelSet** keeps A1, A4 and A7 relative.

The pass runs before dense register allocation and RV32C compression.
It converts loads from guest CPU state on entry and restores absolute
values for state stores on exit. Increment, decrement and addition of
a single unscaled offset can preserve the representation. For an
indexed access followed by a base subtraction, the two base terms
cancel. The pass also accepts an intervening immediate displacement.
A direct branch or dispatch entry into this sequence prevents folding.

Instructions that need the full value, including register saves and
scaled indexing, get an explicit conversion around the instruction.
The memory range and alignment checks still operate on the original
offsets. A ROM retry still reconstructs the absolute address before
checking its range.

The compiler builds the new image separately. It updates branch
distances and dispatch table entries before publishing any change.
An unsupported transfer using a relative register, an out-of-range
branch or insufficient scratch memory leaves the original image
available. Only the Fidelity 68040 search layout can select these modes.
## RV32 verification

We ran each mode under QEMU on all 20 legal first moves for both
the V11 and V10. All 160 replies and emulated boot, input and search
durations matched the reference exactly. These RV32 instruction
totals cover only the searches. QEMU implements the 16-byte vector
transfers with scalar instructions.

| Mode | V11 total | vs Latency | V10 total | vs Latency |
|---|---:|---:|---:|---:|
| Latency | 9,190,011,714 | — | 3,857,124,159 | — |
| RelBoard | 9,165,552,519 | -0.27% | 3,849,076,304 | -0.21% |
| RelStack | 9,170,558,219 | -0.21% | 3,851,678,562 | -0.14% |
| RelSet | 9,122,512,238 | -0.73% | 3,836,551,381 | -0.53% |

Using the [same QEMU block filter and dense register patterns](v11-byte-test.md#next-experiment)
as before, we counted base subtractions and range checks from startup
through the first reply. RelSet removed about half of the subtractions
into a5. Some became copies or moved to other registers. The counts
of unsigned comparisons against t1 and additions of the RAM pointer
remained unchanged.

| Opening | Mode | Base subtractions into a5 | Range branches | RAM additions |
|---|---|---:|---:|---:|
| 1.Na3 | Latency | 65,418,346 | 50,391,626 | 78,506,106 |
| 1.Na3 | RelSet | 32,296,297 | 50,391,626 | 78,506,106 |
| 1.h3 | Latency | 21,293,025 | 16,318,076 | 25,631,944 |
| 1.h3 | RelSet | 10,399,912 | 16,318,076 | 25,631,944 |

An early prototype converted the caller's saved s9 after restoring it.
We reproduced the failure under QEMU and excluded the entire ABI
restore sequence. A regression test covers both uses of s9. All results
above use the corrected code. Each new mode passed the checked opcode
suite under QEMU, covering 148,590 guest instructions across 137,301
region calls.

We also replayed all four V11 openings with RelSet against the
interpreter. All 314,424 region calls and 798,756,550 guest
instructions matched. The relative address pass is compiled only
for tests and benchmarks.

After the three boots we reinstalled the normal Latency image from
main (commit `7df355b`). FemtoChess 0.2.2 reported 33 KiB of free
internal RAM at the first screen and again 60 seconds later.

## Next experiment

In the same Latency sample we counted ALU instructions that could use
RV32C if the JIT changed the register mapping. We considered in-place
SUB, XOR, AND and OR with two registers in x8–x15, plus in-place SRLI,
SRAI and ANDI with suitable immediates. We excluded branches, loads
and stores. In particular, counting scalar copies under QEMU would
favor a register that the P4 vector loop does not need.

The table estimates the net number of additional dynamic ALU
instructions eligible for 16-bit encoding if we assign two guest
data registers to a1 and a2. The current RAM pointer and cycle
counter then occupy the vacated registers.

| Guest pair | 1.Na3 | 1.h3 |
|---|---:|---:|
| D2, D5 | 27,743,809 | 9,248,927 |
| D2, D6 | 27,397,141 | 9,391,477 |
| D5, D6 | 27,609,672 | 9,298,632 |

These estimates cover about 1.6% of sampled instructions. Shortening
them would leave the instruction count unchanged. A trial must move
the incoming RAM pointer out of a1 before loading guest state, keep
the P4 vector pointers in a3 and a5, and measure search time on the
board. The effect on code placement and cache traffic is unknown.

## Reproduction

Follow the [CoreP4X procedure](../../../../tools/vintage/rv32/corep4x/README.md#reproduction) with
`FEMTOCHESS_BENCH_SETS=feagv11`,
`FEMTOCHESS_BENCH_OPENINGS='b1a3 c2c3 h2h3 g2g4'` and
`FEMTOCHESS_BENCH_TRACES=16`. Check for `P4COPY verified` before the
first game on each boot. Keep the serial logs private.

```sh
python3 -B tools/vintage/rv32/cache_trials.py --relative \
  --out target/relative.csv target/address229/mem-{1,2,3}.log
```

For the [RV32 runs](../../../../tools/vintage/rv32/corep4x/v11-icache.md#rv32-checks-and-cache-model),
set `V11_TRACES` to `latency`, `relboard`, `relstack` and `relset`
in turn. Run `JIT_OPCODES=1` with the checked build. For an
interpreter comparison, run each of the four openings with the checked
build, setting `FIRST_MOVE` and leaving `JIT_OPCODES` unset.
