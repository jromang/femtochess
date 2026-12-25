# Indexed board scans in the Fidelity 68040 JIT

On 2026-12-22 the CoreP4X ran the four modes below in order on
each of three boots, at 400 MHz with 256 KiB L2. Each V11 game
started fresh in Fast mode at the default level. The [capture](p4-229-loops.csv)
contains 48 first replies and 144 phases. Every reply matched the
[reference](../../../../tools/vintage/rv32/fidelity-exits.csv) and every emulated phase duration
was within one microsecond of it.

## Physical measurements

Medians across the three boots. Speed is emulated search time divided
by wall search time. The total includes boot, input and diagnostic
output. Reads count [core 1 instruction requests to L2](v11-cache.md#what-the-counters-measure).

| Opening | Mode | Search (s) | Speed | Time vs Sink | Reads | Total (s) |
|---|---|---:|---:|---:|---:|---:|
| 1.Na3 | Sink | 6.6442 | 1.084× | — | 47,711,451 | 8.4753 |
| 1.Na3 | Scan | 6.6268 | 1.087× | -0.26% | 47,729,335 | 8.4466 |
| 1.Na3 | Probe | 6.6394 | 1.084× | -0.07% | 47,502,086 | 8.4550 |
| 1.Na3 | Walk | 6.6172 | 1.088× | -0.41% | 47,270,199 | 8.4293 |
| 1.c3 | Sink | 6.6752 | 1.079× | — | 48,823,601 | 8.4935 |
| 1.c3 | Scan | 6.6519 | 1.082× | -0.35% | 49,159,503 | 8.4730 |
| 1.c3 | Probe | 6.6725 | 1.079× | -0.04% | 49,072,680 | 8.4904 |
| 1.c3 | Walk | 6.6428 | 1.084× | -0.49% | 48,685,575 | 8.4592 |
| 1.h3 | Sink | 2.0837 | 1.056× | — | 14,113,686 | 3.9608 |
| 1.h3 | Scan | 2.0822 | 1.057× | -0.07% | 14,191,129 | 3.9626 |
| 1.h3 | Probe | 2.0815 | 1.057× | -0.10% | 14,120,221 | 3.9600 |
| 1.h3 | Walk | 2.0750 | 1.060× | -0.42% | 14,067,953 | 3.9491 |
| 1.g4 | Sink | 0.2287 | 9.620× | — | 762,233 | 1.7509 |
| 1.g4 | Scan | 0.2284 | 9.634× | -0.15% | 777,736 | 1.7456 |
| 1.g4 | Probe | 0.2288 | 9.616× | +0.04% | 781,516 | 1.7478 |
| 1.g4 | Walk | 0.2279 | 9.652× | -0.33% | 775,077 | 1.7475 |

Walk beat Sink in all nine long searches, saving 27.0 ms after
1.Na3, 32.4 ms after 1.c3 and 8.7 ms after 1.h3 at the median.
Walk became the default until the [register forwarding experiment](v11-width.md). The short 1.g4 reply was slightly slower
on two of the three boots. The fixed mode order and small sample
make sub-millisecond differences hard to interpret.

Reaching 1.20× still requires a further 9.3%, 9.7% and 11.6%
reduction in wall search time on the three long openings respectively.
These comparisons cover only the first reply in the diagnostic image.

## How the scans work

After 1.Na3 two loops each run about 1.06 million times. Both read a
signed displacement from a list and add it to the low byte of D3. The
following word test masks D3 with 0xff88. A zero result proves that
the signed word index is between 0 and 0x77. With A5 checked at
region entry, the indexed byte lies between offsets 0x4ce0 and 0x4d57
in the 32 KiB bank.

* **Sink** is the [previous default](v11-live.md).
* **Scan** uses the test above to omit the second RAM check. The
  addition computes X directly from bit 8 of the unsigned byte sum.
  The subsequent logical operation supplies N, Z, V and C.
* **Probe** recognizes two conditional reads eight bytes apart.
  A single range check covers both addresses. Only the nonzero exit
  of the first read needs its result in D4. The zero path overwrites
  that byte with the second result.
* **Walk** combines Scan and Probe.

The translator checks the actual instructions, operands and branch
destinations. It reserves 52 or 32 clocks for the longest path and
refunds unused clocks at each early exit. A short budget or failed
range check takes the ordinary translation before changing guest
state. Interrupts can still resume inside either sequence.

## RV32 verification

We tested all 20 legal first moves for the V11 and V10 under QEMU
in all four modes. The 160 replies and emulated boot, input and search
durations matched the [reference](../../../../tools/vintage/rv32/fidelity-exits.csv) exactly.
The table counts RV32 instructions during the 20 searches for each set.

| Set | Sink | Scan | Probe | Walk | Walk vs Sink |
|---|---:|---:|---:|---:|---:|
| V11 | 9,429,130,713 | 9,359,048,285 | 9,411,681,364 | 9,341,531,409 | −0.93% |
| V10 | 3,938,697,288 | 3,913,717,475 | 3,932,285,907 | 3,907,366,771 | −0.80% |

Walk reduced the search count on six openings for each machine.
The largest increase on the other 14 was 2,118 instructions on V11
and 3,183 on V10.

All four modes passed the checked opcode suite. Synthetic cases vary
the clock budget from 0 to 88, preserve the high register bytes,
exercise the end marker and carry, and check a probe at the last
byte of RAM. Walk matched the interpreter on 314,424 region calls
covering 798,756,550 guest instructions across the four V11 openings.

The diagnostic image and four-mode counts above preceded a change
to match instructions as pairs of bytes. With that change and Walk
selected by default, we repeated all 40 V10 and V11 openings. Replies
and emulated durations still matched. Search totals were 9,341,530,309
instructions on V11 and 3,907,365,571 on V10.

The normal release image occupied 11,157,360 bytes. The CoreP4X
started the engine, drew the first screen and confirmed startup
with application version 0.2.2. Internal RAM free remained at
33 KiB from the first screen to the next report 60 seconds later.

## Next experiment

In a separate QEMU profile of Walk from startup through the reply
to 1.Na3, frequently executed blocks contained 93.9 million SEXT.H
and 78.7 million SEXT.B operations. The profile counted blocks at
addresses of at least 0x10000000 executed at least 20 times.
These counts include necessary conversions and are not a speedup
estimate. One candidate is to track which registers already contain
a sign-extended value across adjacent blocks. A different incoming
edge or a guard that needs the full 32-bit value must still see the
original high bits.

## Reproduction

Use the [CoreP4X procedure](../../../../tools/vintage/rv32/corep4x/README.md#reproduction) with
`FEMTOCHESS_BENCH_SETS=feagv11`,
`FEMTOCHESS_BENCH_OPENINGS='b1a3 c2c3 h2h3 g2g4'` and
`FEMTOCHESS_BENCH_TRACES=9`. Save three complete serial captures
privately, then extract the measurements from the repository root.

```sh
python3 -B tools/vintage/rv32/cache_trials.py --loops \
  --out target/loops.csv target/loops229/loops-{1,2,3}.log
```

For the [RV32 runs](../../../../tools/vintage/rv32/corep4x/v11-icache.md#rv32-checks-and-cache-model),
set `V11_TRACES` to `sink`, `scan`, `probe` and `walk` in turn.
Use the checked build for `JIT_OPCODES=1` and for replaying the
four V11 games against the interpreter.
