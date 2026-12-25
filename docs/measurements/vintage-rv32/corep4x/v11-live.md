# Moving 68040 register calculations to side exits

On 2026-12-22 we compared four layouts on a 400 MHz CoreP4X with
256 KiB L2. Each boot ran Cluster, Sink, Narrow and Live in that order.
Each search started from a fresh machine at the default level in Fast
mode. The [capture](p4-229-live.csv) contains all 48 replies and
144 phase records. Each reply and emulated phase duration matched
the [RV32 reference](../../../../tools/vintage/rv32/fidelity-exits.csv) within one microsecond.

## Physical measurements

Medians over three boots. Speed covers the search alone. The total
includes boot, input, search and diagnostic output. L1 reads count
instruction requests to L2 from core 1. See the [counter definitions](v11-cache.md#what-the-counters-measure).

| Opening | Mode | Search (s) | Speed | Search change | L1 reads | Full call (s) |
|---|---|---:|---:|---:|---:|---:|
| 1.Na3 | Cluster | 6.7269 | 1.070× | — | 48,624,748 | 8.5719 |
| 1.Na3 | Sink | 6.6427 | 1.084× | -1.25% | 47,646,751 | 8.4761 |
| 1.Na3 | Narrow | 6.7132 | 1.073× | -0.20% | 48,317,765 | 8.5454 |
| 1.Na3 | Live | 6.6489 | 1.083× | -1.16% | 47,694,336 | 8.4776 |
| 1.c3 | Cluster | 6.7528 | 1.066× | — | 50,081,525 | 8.5859 |
| 1.c3 | Sink | 6.6624 | 1.081× | -1.34% | 48,767,812 | 8.4986 |
| 1.c3 | Narrow | 6.7432 | 1.068× | -0.14% | 49,822,709 | 8.5782 |
| 1.c3 | Live | 6.6767 | 1.078× | -1.13% | 48,907,874 | 8.5087 |
| 1.h3 | Cluster | 2.1104 | 1.042× | — | 14,398,010 | 3.9982 |
| 1.h3 | Sink | 2.0862 | 1.055× | -1.15% | 14,101,750 | 3.9792 |
| 1.h3 | Narrow | 2.1018 | 1.047× | -0.41% | 14,286,112 | 3.9964 |
| 1.h3 | Live | 2.0819 | 1.057× | -1.35% | 14,112,597 | 3.9740 |
| 1.g4 | Cluster | 0.2306 | 9.541× | — | 764,146 | 1.7626 |
| 1.g4 | Sink | 0.2295 | 9.587× | -0.48% | 756,391 | 1.7561 |
| 1.g4 | Narrow | 0.2297 | 9.576× | -0.36% | 771,481 | 1.7601 |
| 1.g4 | Live | 0.2303 | 9.551× | -0.10% | 762,466 | 1.7665 |

Sink was faster than Cluster on all nine long searches, saving 84.2 ms
after 1.Na3, 90.3 ms after 1.c3 and 24.2 ms after 1.h3 at the median.
The short book reply varied by a few milliseconds. Sink gave the best
median on the two 7.2 s searches. Live saved a further 4.3 ms on 1.h3
but cost 6.2 and 14.3 ms on 1.Na3 and 1.c3. Three boots and fixed mode
order limit the precision of small differences. Sink became the default
until the [indexed board scan experiment](v11-loops.md).

The V11 still needs a 9.7%, 9.9% and 12.1% reduction in search time
respectively to reach 1.20× on the three long openings. The timings
measure first replies in the diagnostic image. They do not predict the
speed of a full game or of other machines.

## Implementation

* **Cluster** uses the [previous code layout](v11-split.md) and shares
  a single clock check across frequent sequences of guest blocks.
* **Sink** scans these sequences backwards. An integer calculation can
  move to a guard's failure path when its result dies on the ordinary
  path, the branch does not use it, and retained instructions cannot
  overwrite its operands or destination. Each earlier guard must still
  preserve all inputs of the later recovery code. A taken guard replays
  the operations in their original order before the usual recovery.
  Loads, stores and guards that can retry from ROM stay in place.
  The six-word limit reuses the space budget for a ROM retry.
* **Narrow** propagates the bits required from a result back through
  register operations, for example when only a byte reaches a store.
  Every guard requires all bits. **Live** combines Narrow and Sink.
  The bit analysis is available only in tests and diagnostic builds.

The linked V11 images occupied 471,188, 471,220, 471,180 and 471,212
bytes respectively. The diagnostic stored up to six instructions per
guard. The final implementation keeps the instructions in a shared
vector during translation and stores only an offset and count on
each guard. If storage is unavailable, the operation stays in place.

## RV32 verification

Every mode reproduced the reference replies and guest durations exactly
across all 20 legal first moves on V11 and V10, 160 runs altogether.
These instruction totals cover search only. Narrow had identical
counts to Cluster and Live had identical counts to Sink.

| Machine | Cluster | Sink | Change |
|---|---:|---:|---:|
| V11 | 9,510,488,334 | 9,429,125,840 | −0.86% |
| V10 | 3,964,713,636 | 3,938,695,223 | −0.66% |

All three new modes passed the checked opcode suite under QEMU. With
Sink, the four board openings matched the interpreter across 314,621
region calls covering 798,756,353 guest instructions. After the change
to shared storage, the default layout again reproduced all 40 replies
and phase durations on V11 and V10. The new V11 search total was
9,429,129,613 instructions. The V11 boot total dropped from 6,849,961,280
to 6,696,597,680. Physical timings above come from the four-mode image
before the storage change.

The regular release image with shared storage occupied 11,151,824
bytes. On CoreP4X the application built its engine, drew the first
screen and confirmed startup. Internal RAM free remained at 33 KiB
from the first screen to the next report 60 seconds later.

## Reproduction

Follow the [board procedure](../../../../tools/vintage/rv32/corep4x/README.md#reproduction) with
`FEMTOCHESS_BENCH_SETS=feagv11`,
`FEMTOCHESS_BENCH_OPENINGS='b1a3 c2c3 h2h3 g2g4'` and
`FEMTOCHESS_BENCH_TRACES=8`. Capture three complete USB logs in
a private directory. Extract the measurements from the repository root.

```sh
python3 -B tools/vintage/rv32/cache_trials.py --live \
  --out target/live.csv target/live229/sinking-{1,2,3}.log
```

For QEMU use the [RV32 procedure](../../../../tools/vintage/rv32/corep4x/v11-icache.md#rv32-checks-and-cache-model)
with `V11_TRACES` set to `cluster`, `sink`, `narrow` and `live`.
Use the checked build for the opcode tests and interpreter comparison.
