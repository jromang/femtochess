# Byte writes and zero tests in the Fidelity 68040 JIT

On 2026-12-22 we compared four modes on a 400 MHz CoreP4X with
256 KiB L2. Each of six boots ran Latency, LateByte, ByteTest
and LateTest in that order. Each V11 game started in Fast mode at
the default level. The [capture](p4-229-byte-test.csv) contains
96 replies and 288 phases. We checked each reply against the
[reference](../../../../tools/vintage/rv32/fidelity-exits.csv) and allowed at most one microsecond
of rounding in each emulated phase duration.

## Physical measurements

Medians across six boots. Speed covers the search alone. Total time
includes boot, input, search and diagnostic output. Reads count
[core 1 instruction requests to L2](v11-cache.md#what-the-counters-measure).

| Opening | Mode | Search (s) | Speed | Time vs Latency | Reads | Total (s) |
|---|---|---:|---:|---:|---:|---:|
| 1.Na3 | Latency | 6.4312 | 1.120× | — | 46,333,301 | 8.2607 |
| 1.Na3 | LateByte | 6.4258 | 1.120× | -0.083% | 46,779,896 | 8.2440 |
| 1.Na3 | ByteTest | 6.4545 | 1.115× | +0.364% | 47,114,616 | 8.2686 |
| 1.Na3 | LateTest | 6.4383 | 1.118× | +0.111% | 47,093,403 | 8.2501 |
| 1.c3 | Latency | 6.4450 | 1.117× | — | 47,176,998 | 8.2608 |
| 1.c3 | LateByte | 6.4441 | 1.117× | -0.015% | 47,833,251 | 8.2706 |
| 1.c3 | ByteTest | 6.4557 | 1.115× | +0.166% | 48,041,200 | 8.2745 |
| 1.c3 | LateTest | 6.4451 | 1.117× | +0.001% | 48,094,510 | 8.2639 |
| 1.h3 | Latency | 2.0210 | 1.089× | — | 13,791,151 | 3.8989 |
| 1.h3 | LateByte | 2.0313 | 1.083× | +0.508% | 13,990,594 | 3.9120 |
| 1.h3 | ByteTest | 2.0279 | 1.085× | +0.344% | 14,038,320 | 3.9109 |
| 1.h3 | LateTest | 2.0223 | 1.088× | +0.066% | 14,050,882 | 3.8991 |
| 1.g4 | Latency | 0.2286 | 9.625× | — | 773,682 | 1.7548 |
| 1.g4 | LateByte | 0.2305 | 9.545× | +0.836% | 780,202 | 1.7576 |
| 1.g4 | ByteTest | 0.2300 | 9.564× | +0.631% | 778,210 | 1.7559 |
| 1.g4 | LateTest | 0.2294 | 9.592× | +0.337% | 777,276 | 1.7553 |

**Latency remains the CoreP4X default.** LateTest used fewer RV32
instructions, but beat Latency in only three of the six trials for
each long opening. For each boot we also summed the search times
after 1.Na3, 1.c3 and 1.h3. The median of these sums was 14.904 s
for Latency and 14.905 s for LateTest. On the same boot, the difference
ranged from 23.3 ms faster to 32.1 ms slower. The fixed mode order
limits the precision of small comparisons.

LateByte alone lost time in five of six trials after 1.h3, the opening
with the least headroom. ByteTest alone took longer for the three
searches combined on all six boots. Compared with Latency, LateTest
increased median instruction requests to L2 by 1.6% to 1.9% across
the three searches. These counts include other work on the same core.
They cannot isolate the cause of the timing differences.

Only diagnostic builds and tests enable the new passes. Reaching
1.20× still requires lowering Latency's median search time by 6.7%
after 1.Na3, 6.9% after 1.c3 and 9.3% after 1.h3. These first replies
do not establish a minimum speed for a full game.

## What changed

* **Latency** uses [load scheduling](v11-schedule.md).
* **LateByte** reuses the [delayed byte merge](v11-bytes.md) once
  per completed run, after pairing indexed reads and before register
  forwarding. If a later write discards a byte before any use, the JIT
  can omit its mask and OR. Any intervening side exit must still have
  the byte available to reconstruct the full register.
* **ByteTest** looks for a sign extension of a zero-extended byte load.
  BEQ and BNE can compare the unsigned byte directly with zero.
  Both representations agree for zero, even when bit 7 is set in
  a nonzero byte. The pass requires another definition of the flags
  before the run ends. It preserves sign tests and other consumers
  of the signed value. Intervening exits reconstruct the signed
  result from the byte and clear carry and overflow.
* **LateTest** combines the two passes. Both use the same instruction
  scheduling as Latency.

## RV32 verification

We ran each mode under QEMU on all 20 legal first moves for both
the V11 and V10. All 160 replies and emulated boot, input and search
durations matched the reference exactly. These RV32 instruction
totals cover only the searches. QEMU implements the 16-byte vector
transfers with scalar instructions.

| Mode | V11 total | vs Latency | V10 total | vs Latency |
|---|---:|---:|---:|---:|
| Latency | 9,190,011,714 | — | 3,857,124,159 | — |
| LateByte | 9,167,990,192 | -0.24% | 3,849,937,841 | -0.19% |
| ByteTest | 9,178,426,286 | -0.13% | 3,853,322,637 | -0.10% |
| LateTest | 9,156,404,764 | -0.37% | 3,846,135,378 | -0.28% |

Using the [same block sample and six-instruction window](v11-schedule.md#next-experiment)
as before, we counted byte merges and sign extensions through the
first reply. LateTest removed 3.38% of the observed mask and OR pairs
after 1.Na3 and 3.12% after 1.h3. Most pairs still execute.

| Opening | Mode | Byte merges | SEXT.B |
|---|---|---:|---:|
| 1.Na3 | Latency | 75,444,773 | 77,360,767 |
| 1.Na3 | LateTest | 72,891,674 | 75,034,743 |
| 1.h3 | Latency | 24,202,434 | 25,683,201 |
| 1.h3 | LateTest | 23,446,228 | 24,974,070 |

All three new modes passed the checked opcode suite under QEMU,
each covering 148,590 guest instructions across 137,301 region calls.
We also replayed the four board openings against the interpreter
under LateByte and LateTest. Each matched across 314,424 region
calls and 798,756,550 guest instructions.

We reinstalled the normal Latency image from main (commit `7df355b`).
FemtoChess 0.2.2 reported 33 KiB of free internal RAM at the first
screen and again 60 seconds later.

## Next experiment

In the Latency profiles above, several common instructions implement
address translation and range checks. These are execution counts for
specific RV32 instruction patterns in the dense register layout.

| Operation | 1.Na3 | 1.h3 |
|---|---:|---:|
| Subtract the guest RAM base into a5 (`sub a5,rs,a4`) | 65,418,346 | 21,293,025 |
| Unsigned branch comparing a5 and t1 | 50,391,626 | 16,318,076 |
| Add the host RAM pointer (`add a5,a5,a1`) | 78,506,106 | 25,631,944 |
| All instructions in sample | 1,762,461,792 | 586,785,932 |

These patterns account for 11.0% and 10.8% of their respective
samples. Their frequency gives no direct estimate of the time that
could be saved. A first experiment could track addresses relative to
the guest RAM base across consecutive indexed accesses. A known offset
could avoid a repeat subtraction. Sharing the range check also needs
proof that the entire access fits, including displacements, size and
wraparound. A failed check must still allow the original ROM retry,
and exits must restore absolute guest addresses. The
[relative address measurements](v11-relative.md) cover three register
choices with the original range checks.

## Reproduction

Follow the [CoreP4X procedure](../../../../tools/vintage/rv32/corep4x/README.md#reproduction) with
`FEMTOCHESS_BENCH_SETS=feagv11`,
`FEMTOCHESS_BENCH_OPENINGS='b1a3 c2c3 h2h3 g2g4'` and
`FEMTOCHESS_BENCH_TRACES=15`. Check for `P4COPY verified` before the
first game on each boot. Keep the serial logs private.

```sh
python3 -B tools/vintage/rv32/cache_trials.py --byte-test \
  --out target/byte-test.csv target/byte229/mem-{1,2,3,4,5,6}.log
```

For the [RV32 runs](../../../../tools/vintage/rv32/corep4x/v11-icache.md#rv32-checks-and-cache-model),
set `V11_TRACES` to `latency`, `latebyte`, `bytetest` and `latetest`
in turn. Run `JIT_OPCODES=1` with the checked build. For an
interpreter comparison, run each of the four openings with the checked
build, setting `FIRST_MOVE` and leaving `JIT_OPCODES` unset.
