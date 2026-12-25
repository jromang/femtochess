# Reusing register values in the Fidelity 68040 JIT

On 2026-12-22 we compared four register optimizations on a 400 MHz
CoreP4X with 256 KiB L2. Each of three boots ran Walk, Extend, Copies
and Flow in that order. Each V11 game started fresh in Fast mode at
the default level. The [capture](p4-229-width.csv) contains 48 first
replies and 144 phases. Every reply matched the [reference](../../../../tools/vintage/rv32/fidelity-exits.csv)
and every emulated phase duration was within one microsecond of it.

## Physical measurements

Medians over three boots. Speed covers the search alone. Total time
includes boot, input, search and diagnostic output. Reads count
[core 1 instruction requests to L2](v11-cache.md#what-the-counters-measure).

| Opening | Mode | Search (s) | Speed | Time vs Walk | Reads | Total (s) |
|---|---|---:|---:|---:|---:|---:|
| 1.Na3 | Walk | 6.6070 | 1.090× | — | 47,269,659 | 8.4501 |
| 1.Na3 | Extend | 6.5939 | 1.092× | -0.20% | 47,297,449 | 8.4077 |
| 1.Na3 | Copies | 6.6119 | 1.089× | +0.07% | 47,833,896 | 8.4236 |
| 1.Na3 | Flow | 6.5775 | 1.095× | -0.45% | 47,085,203 | 8.3874 |
| 1.c3 | Walk | 6.6396 | 1.084× | — | 48,694,259 | 8.4547 |
| 1.c3 | Extend | 6.6154 | 1.088× | -0.36% | 48,706,043 | 8.4330 |
| 1.c3 | Copies | 6.6402 | 1.084× | +0.01% | 49,475,559 | 8.4541 |
| 1.c3 | Flow | 6.6061 | 1.090× | -0.50% | 48,574,951 | 8.4204 |
| 1.h3 | Walk | 2.0717 | 1.062× | — | 14,069,670 | 3.9471 |
| 1.h3 | Extend | 2.0697 | 1.063× | -0.09% | 14,050,244 | 3.9503 |
| 1.h3 | Copies | 2.0736 | 1.061× | +0.09% | 14,270,915 | 3.9506 |
| 1.h3 | Flow | 2.0607 | 1.068× | -0.53% | 13,999,150 | 3.9342 |
| 1.g4 | Walk | 0.2292 | 9.597× | — | 771,204 | 1.7538 |
| 1.g4 | Extend | 0.2267 | 9.703× | -1.10% | 769,641 | 1.7407 |
| 1.g4 | Copies | 0.2267 | 9.703× | -1.10% | 771,105 | 1.7393 |
| 1.g4 | Flow | 0.2275 | 9.672× | -0.78% | 772,006 | 1.7411 |

Flow beat Walk on all nine long searches, saving 29.5 ms after 1.Na3,
33.5 ms after 1.c3 and 11.0 ms after 1.h3 at the median. Flow became
the default until the [counted loop experiment](v11-deadlines.md). Copies alone reduced RV32 instruction counts but increased
instruction traffic to L2 on all three long openings. The fast 1.g4
reply varied by a few milliseconds, with Flow faster than Walk on two
boots. The sample size and fixed order limit the precision of small
differences, particularly in startup time.

The three long openings still need reductions of 8.8%, 9.2% and 11.0%
in wall search time respectively to reach 1.20×. The measurements
cover first replies in the diagnostic image.

## Register forwarding

* **Walk** uses the [indexed board scans](v11-loops.md).
* **Extend** tracks equal low bytes, equal low words and equal
  32-bit values separately. It can reuse a sign or zero extension
  after a partial register write when a register still holds the
  correctly extended field.
* **Copies** forwards the source of a register copy as long as it
  still holds the same value.
* **Flow** combines the two.

The pass runs inside prepaid paths with one entry. A failed RAM check
can temporarily leave the path for a ROM read. Forwarding starts over
at the join so the retry can change the address and temporary registers.
A backwards pass still decides which definitions the exits need.

## RV32 verification

We ran each mode on the 20 legal first moves for both V11 and V10.
All 160 replies and emulated boot, input and search durations matched
the [reference](../../../../tools/vintage/rv32/fidelity-exits.csv) exactly. The counts below cover
the 20 searches for each machine.

| Set | Walk | Extend | Copies | Flow | Flow vs Walk |
|---|---:|---:|---:|---:|---:|
| V11 | 9,341,531,409 | 9,325,944,243 | 9,325,839,855 | 9,303,084,492 | −0.41% |
| V10 | 3,907,366,771 | 3,902,431,680 | 3,902,233,707 | 3,895,129,574 | −0.31% |

Flow used fewer instructions in all 40 searches. Across the 20 fresh
starts it added 32,737,180 boot instructions per set, about 1.64 million
per boot. A normal game pays the translation cost once for many moves.

In the same QEMU profile as the [board scan experiment](v11-loops.md#next-experiment),
the number of SEXT.B and SEXT.H instructions through the first reply
to 1.Na3 fell from 172,628,499 to 166,697,510. That removed 3.44% of
the sign extensions in frequently executed blocks.

All three new modes passed the checked opcode suite under QEMU. Flow
matched the interpreter on 314,424 region calls covering 798,756,550
guest instructions for the four V11 openings. After making Flow the
default, we repeated all 40 openings on V11 and V10. The replies and
emulated phase durations still matched. The respective search totals
were 9,303,083,392 and 3,895,128,374 instructions.

The normal application image occupied 11,158,800 bytes, an increase
of 1,440 bytes over Walk. The CoreP4X confirmed startup of firmware
0.2.2. Free internal RAM was 33 KiB both at the first screen and
60 seconds later.

## Reproduction

Use the [CoreP4X procedure](../../../../tools/vintage/rv32/corep4x/README.md#reproduction) with
`FEMTOCHESS_BENCH_SETS=feagv11`,
`FEMTOCHESS_BENCH_OPENINGS='b1a3 c2c3 h2h3 g2g4'` and
`FEMTOCHESS_BENCH_TRACES=10`. Keep the three serial logs private.
Extract the measurements from the repository root.

```sh
python3 -B tools/vintage/rv32/cache_trials.py --width \
  --out target/width.csv target/width229/width-{1,2,3}.log
```

For the [RV32 runs](../../../../tools/vintage/rv32/corep4x/v11-icache.md#rv32-checks-and-cache-model),
set `V11_TRACES` to `walk`, `extend`, `copies` and `flow` in turn.
Run `JIT_OPCODES=1` with the checked build, then replay the four
V11 games with Flow against the interpreter.
