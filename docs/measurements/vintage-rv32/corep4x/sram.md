# Code placement and compression on CoreP4X

We tested three more firmware builds on the [same board](../../../../tools/vintage/rv32/corep4x/README.md)
on 2026-12-19. The reference is the final diagnostic run from the
[previous campaign](hot-blocks.md), merged in `673ce35`. The table
shows emulated search time divided by elapsed search time. Each game
started from power-on at the default level in Fast mode. There was one
run per opening per build. Small changes need repeated measurements.

| Set | 1.Na3 reference | 1.Na3 final | 1.g4 reference | 1.g4 final |
|---|---:|---:|---:|---:|
| OSA Brute Force | 1.147× | 1.174× | 1.548× | 1.571× |
| Elite Avant Garde V5 | 0.457× | 0.481× | 1.134× | 1.202× |
| Kasparov SPARC | 0.665× | 0.688× | 1.171× | 1.173× |
| Elite Avant Garde V11 | 0.685× | 0.693× | 7.647× | 7.336× |

Across the eight games, elapsed time through the first reply went
from 120.56 to 117.99 seconds including startup and move entry.
The V5 saved 835 ms on the search after 1.Na3. It still needs a 2.08×
speedup on that search. SPARC needs 1.45× and the V11 needs 1.44×.
SPARC also trails real time during input at 0.865–0.877×. V11 took
300 ms after 1.g4, up from 288 ms.

Three controls ran on the final build. Search ratios after 1.Na3 and
1.g4 respectively were 5.028× and 1.777× for `fdes2265`, 1.618× and
7.682× for `feagv10`, and 2.406× and 3.112× for `premiere`. All three
also kept pace during startup and input.

The [timings and counters](sram.csv) include the eight reference runs
and 30 new games. All replies matched the independent RV32 references.
All three guest phase durations were identical across builds for each
opening. For the controls we checked against [classic](classic.csv) and
[linked CPU](linked-cpus.csv) timings. Search counters are raw register
deltas on the same basis as the [previous counters](hot-blocks.md#reproduction-and-checks).
The cycle counter wraps every 10.74 seconds. Cache counters include
other tasks on the respective cores. Use wall time to compare speed.

## What changed

* `main` repeats the previous diagnostic data for comparison.
* `placement` duplicated selected blocks in [internal SRAM](../../../../tools/vintage/rv32/sram.md).
  V5 used 5,908 and 5,236 bytes, SPARC 9,824 and V11 20,840.
  Only V5 improved on 1.Na3. Brute Force used PSRAM throughout.
* `loops` added V5 wait-loop accounting on the second core, SPARC
  comparisons and conditional branches with empty delay slots, and
  68k word accumulation loops ending in DBRA. The V5 still checks
  both ports, reset, interrupts and the cycle deadline. A final lap
  executes normally to restore flags and prefetch state.
* `final` kept SRAM placement only on V5, guarded A5-relative 68000
  accesses against the live register and used more RV32C encodings.
  The V5 copies total 10,072 bytes before cache-line rounding. The
  two PSRAM images shrank from 1,366,968 to 1,257,280 bytes combined.
  SPARC shrank from 538,216 to 497,812 bytes and Brute Force from
  790,788 to 757,464. These changes were measured together.

The V5 profiles select 64-byte guest address ranges from sampled PCs.
The compiler follows the generated control flow, retains guards and
recovery code, redirects cold boundaries through normal dispatch and
compresses the copy independently. Profile selection never changes
which instructions the loaded ROM supplies.

## Reproduction

Use the [board procedure](../../../../tools/vintage/rv32/corep4x/README.md#reproduction) with the following
selection and pass the same list to the decoder with `--sets`.

```sh
export FEMTOCHESS_BENCH_SETS="feagv5 osa_bforce osa_sparc feagv11 feagv10 fdes2265 premiere"
```

The final diagnostic application was 10,891,872 bytes with SHA-256
`c3ba48c68cb2498a9f5ef8c56d95bada78ec45e2a669d2c9a0e2ce09e5ce24a5`.
The standard game image was 10,837,952 bytes.

The [RV32 replays](hot-blocks.md#reproduction-and-checks) checked
39,006,581 V5 instructions, 102,522,080 Brute Force instructions,
347,534,889 SPARC instructions and 337,371,137 V11 instructions
against the interpreter through the first reply to 1.Na3. The V5
replay uses serial scheduling. A separate `V5_PARALLEL=1 NA3_MS=600`
run checked 4,655,956 instructions on the reporting thread. The
physical board used both cores.
The dispatch fallback can be checked separately with
`SKIP_HOT=1 NA3_MS=250 qemu-riscv32 "$out/bench" feagv5 < "$ROM/feagv5.zip"`.
The opcode tests also cover 68k DBRA deadlines and register aliases,
and SPARC signed comparisons, annulled slots and direct branch entry.
