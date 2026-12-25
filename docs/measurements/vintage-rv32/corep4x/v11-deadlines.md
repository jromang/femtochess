# Clock checks in Fidelity 68040 counted loops

On 2026-12-22 we compared four JIT modes on a 400 MHz CoreP4X
with 256 KiB L2. Each of three boots ran Flow, Counted, LongBudget
and LongCounted in that order. Each V11 game started fresh in Fast
mode at the default level. The [capture](p4-229-deadlines.csv)
contains 48 first replies and 144 phases. Every reply matched the
[reference](../../../../tools/vintage/rv32/fidelity-exits.csv) and every emulated phase duration
was within one microsecond of it.

## Physical measurements

Medians across three boots. Speed covers the search alone. Total time
includes boot, input, search and diagnostic output. Reads count
[core 1 instruction requests to L2](v11-cache.md#what-the-counters-measure).

| Opening | Mode | Search (s) | Speed | Time vs Flow | Reads | Total (s) |
|---|---|---:|---:|---:|---:|---:|
| 1.Na3 | Flow | 6.5788 | 1.094× | — | 47,071,765 | 8.4148 |
| 1.Na3 | Counted | 6.5910 | 1.092× | +0.18% | 47,544,894 | 8.4285 |
| 1.Na3 | LongBudget | 6.5600 | 1.098× | -0.29% | 46,779,047 | 8.3951 |
| 1.Na3 | LongCounted | 6.5555 | 1.098× | -0.36% | 46,574,970 | 8.3829 |
| 1.c3 | Flow | 6.6149 | 1.088× | — | 48,572,443 | 8.4328 |
| 1.c3 | Counted | 6.6136 | 1.089× | -0.02% | 49,002,495 | 8.4411 |
| 1.c3 | LongBudget | 6.5774 | 1.095× | -0.57% | 48,214,676 | 8.4042 |
| 1.c3 | LongCounted | 6.5615 | 1.097× | -0.81% | 47,341,570 | 8.3821 |
| 1.h3 | Flow | 2.0659 | 1.065× | — | 13,999,148 | 3.9428 |
| 1.h3 | Counted | 2.0747 | 1.060× | +0.42% | 14,119,248 | 3.9670 |
| 1.h3 | LongBudget | 2.0618 | 1.067× | -0.20% | 14,034,740 | 3.9539 |
| 1.h3 | LongCounted | 2.0527 | 1.072× | -0.64% | 13,831,154 | 3.9372 |
| 1.g4 | Flow | 0.2286 | 9.625× | — | 769,767 | 1.7566 |
| 1.g4 | Counted | 0.2288 | 9.616× | +0.09% | 775,049 | 1.7597 |
| 1.g4 | LongBudget | 0.2293 | 9.596× | +0.30% | 784,267 | 1.7545 |
| 1.g4 | LongCounted | 0.2287 | 9.621× | +0.03% | 766,998 | 1.7519 |

LongCounted beat Flow on all nine long searches, saving 23.4 ms
after 1.Na3, 53.4 ms after 1.c3 and 13.3 ms after 1.h3 at the
median. LongCounted became the default for the next experiment on
[longword copies](v11-memory.md). See [instruction scheduling](v11-schedule.md)
for the current CoreP4X default. Counted alone executed fewer
RV32 instructions but increased instruction traffic to L2 and lost
time on 1.Na3 and 1.h3. LongBudget alone gave smaller median gains
than the combination on all three long openings.

The fast 1.g4 reply took 0.079 ms longer at the median with LongCounted.
Three boots and fixed mode order limit the precision of small differences.
The three long openings still require wall search time reductions of
8.5%, 8.6% and 10.7% respectively to reach 1.20×. The measurements
cover first replies in the diagnostic image.

## How the clock checks work

* **Flow** uses [register forwarding](v11-width.md) and reserves at
  most 128 clocks across consecutive fixed-cost blocks.
* **Counted** includes a final DBRA in the reservation on a predicted
  edge when the eight extra clocks fit. Earlier exits refund the unused
  clocks. If the full reservation fails, the original entry checks the
  first block on its own. An independent entry into DBRA still needs
  only one clock to start and can finish past the deadline.
* **LongBudget** raises the reservation limit from 128 to 384 clocks
  and retains Flow's ordinary DBRA.
* **LongCounted** combines Counted with the 384-clock limit.

The translator checks the actual opcode and displacement before
changing a DBRA. The fast path saves the old low word, decrements
the register and branches back if that word was nonzero. On the
last trip it adds 0x10000 to undo the borrow from the high half.
This preserves the 68040 condition codes. A branch to itself keeps
the existing variable-trip implementation. The edge threshold stays
at 75 for all four modes. See the [original budget experiment](v11-budget.md)
for how the profile guides placement.

## RV32 verification

We compared all 20 legal first moves for the V11 and V10 in each
mode under QEMU. All 160 replies and emulated boot, input and search
durations matched the [reference](../../../../tools/vintage/rv32/fidelity-exits.csv) exactly.
The table counts RV32 instructions over the 20 searches for each set.

| Set | Flow | Counted | LongBudget | LongCounted | LongCounted vs Flow |
|---|---:|---:|---:|---:|---:|
| V11 | 9,303,084,492 | 9,237,253,700 | 9,247,953,305 | 9,187,523,054 | −1.24% |
| V10 | 3,895,129,574 | 3,871,518,538 | 3,878,339,237 | 3,856,506,979 | −0.99% |

LongCounted reduced the count on six V11 openings and all 20 V10
openings. The largest increase on the other V11 openings was 2,051
instructions. During the search after 1.Na3, LongCounted saved
24,399,513 instructions compared with Flow.

A separate profile counted BLTZ and BLEZ tests of the remaining clocks
in register a2 from startup through the V11 reply to 1.Na3. The count
fell from 68,986,653 for Flow to 64,935,824 for Counted, 65,147,760
for LongBudget and 61,111,057 for LongCounted. As in the
[earlier profile](v11-loops.md#next-experiment), this counts blocks
at addresses of at least 0x10000000 executed at least 20 times.

All three new modes passed the checked opcode suite under QEMU.
Synthetic tests cover a single remaining clock, the high word on
counter wrap, a taken branch that skips DBRA and a 148-clock path
with early exits. On the four board openings, LongCounted matched
the interpreter across 314,424 region calls covering 798,756,550
guest instructions. With LongCounted selected by default we repeated
all 40 V11 and V10 openings and again matched all reference replies and
durations. The respective search totals were 9,187,521,954 and
3,856,505,779 RV32 instructions.

The normal application image occupied 11,158,832 bytes, 32 more than
Flow. The CoreP4X confirmed startup of firmware 0.2.2. Free internal
RAM remained at 33 KiB from the first screen to the next report
60 seconds later.

## Reproduction

Use the [CoreP4X procedure](../../../../tools/vintage/rv32/corep4x/README.md#reproduction) with
`FEMTOCHESS_BENCH_SETS=feagv11`,
`FEMTOCHESS_BENCH_OPENINGS='b1a3 c2c3 h2h3 g2g4'` and
`FEMTOCHESS_BENCH_TRACES=11`. Keep the three serial logs private.
Extract the measurements from the repository root.

```sh
python3 -B tools/vintage/rv32/cache_trials.py --deadlines \
  --out target/deadlines.csv target/dead229/dead-{1,2,3}.log
```

For the [RV32 runs](../../../../tools/vintage/rv32/corep4x/v11-icache.md#rv32-checks-and-cache-model),
set `V11_TRACES` to `flow`, `counted`, `longbudget` and `longcounted`
in turn. Run `JIT_OPCODES=1` with the checked build, then replay
the four V11 games with LongCounted against the interpreter.
