# CoreP4X optimizing JIT work log

The [previous run](../../../../docs/measurements/vintage-rv32/corep4x/sram.md) is the baseline. A point needs an executable
check or a measurement. Reaching real time is tracked separately.

| # | Scope | Acceptance check | State |
|---|---|---|---|
| 1 | Hardware profiling | Record guest times, wall times and hardware counters on the same board | Measured on the CoreP4X |
| 2 | Brute Force | Keep H8 port and event boundaries, replay a full reply | Both openings replayed on RV32 |
| 3 | V5 | Check serial and dual scheduling, latch and interrupt deadlines | Host equivalence, both openings and two-thread replay passed |
| 4 | Shared storage | Verify lifetime, dual-core publication and fallback if SRAM is full | Three lease tests passed, both fallbacks replayed |
| 5 | SPARClite | Check arithmetic, branch delay slots, annul and recovery | 3,360 cases and both openings passed |
| 6 | Optimizing tier | Observe automatic promotion on 68k, SPARC, H8/H8S and AVR, exercise each common pass | All six variants executed optimized entries |
| 7 | 68040 and comparison | Check loop boundaries, compare the two openings, restore playable firmware | DBRA and both openings passed, game boot confirmed |

## Hardware results on 2026-12-19

**The second compiler runs on all four families but costs time overall.**
Every game triggered a promotion. All 54 replies matched the independent
references. Guest durations for boot, input and search were identical to
the previous timings. Each cell below shows guest search time divided by
wall time. A larger ratio is faster.

| Set | 1.Na3 previous | 1.Na3 selective | 1.g4 previous | 1.g4 selective |
|---|---:|---:|---:|---:|
| OSA Brute Force | 1.174× | 1.162× | 1.571× | 1.536× |
| Elite Avant Garde V5 | 0.481× | 0.457× | 1.202× | 1.092× |
| Kasparov SPARC | 0.688× | 0.647× | 1.173× | 1.125× |
| Elite Avant Garde V11 | 0.693× | 0.696× | 7.336× | 7.462× |
| feagv10 | 1.618× | 1.629× | 7.682× | 7.557× |
| fdes2265 | 5.028× | 4.890× | 1.777× | 1.628× |
| premiere | 2.406× | 2.388× | 3.112× | 3.038× |
| sdiamond | 1.466× | 1.434× | 1.464× | 1.434× |
| avrmax | 5.874× | 5.129× | 6.707× | 5.869× |

The first seven sets have a direct comparison with the previous SRAM
experiment. The last two controls use [older data](vintage.csv) and
are excluded from the aggregate. Elapsed time across 14 games was
145.57 s previously, 150.91 s with full sampling, 152.20 s with the
compressed entry and 151.80 s with selective dispatch. The last build
needed 4.28% more time than the previous SRAM experiment. Of the 6.23 s
difference, 2.80 s was in startup, 0.89 s in input and 2.55 s in
search. The three searches below real time remain below real time.
V5 boot also fell to 0.993×. SPARC input ran at 0.820–0.832×.

The final build published 24 second-generation mappings over 18 games.
The compiler recorded 656 constant simplifications, 107 dead writes
removed, 12 register reassignments, 187 fusions and 14 loop rewrites.
Samples fell from 225,284 in the compact run to 29,160. Search still
slowed down. On 1.Na3 the core 1 instruction cache counter rose by 18%
on SPARC and 8% on V5. These counters include other tasks. They cannot
establish a single cause for the slowdown.

The [follow-up experiment](search.md) profiles search independently
from startup and compares repeated searches on the same live image.
It measures promotion and compares dispatch with and without the
second mapping. The faster
pre-experiment game image was restored and its flash hash verified.
The startup confirmation appeared after 77.355 s with the SD card,
DGT, Gaia, 415 vintage programs, 290 table files and 41 opening books.
The existing intermittent CST3XX touch read warnings were still present.

The selective diagnostic application occupied 10,910,832 bytes, SHA-256
`6292746cec16d2f171fe8384f88a9c67423424b444dc754777621770f371596c`.
The corresponding game candidate occupied 10,856,864 bytes, SHA-256
`032aaf5495f62f612238920795f63d6bba52c9bf05f2f5e1faf83de18ef1364e`.

## Point 6

- [x] Sample real native execution per image and select hot guest blocks.
- [x] Recompile after warmup and keep the original mapping for cold blocks.
- [x] Lift operations into a shared value representation.
- [x] Propagate constants, remove unused computations and redundant flags.
- [x] Assign physical registers to temporary values by lifetime.
- [x] Fuse operations across fallthroughs and optimize loops.
- [x] Verify dispatch, SRAM placement and PSRAM fallback on RV32.

## Design

The initial emitters still own guest instruction semantics, memory
guards, exception recovery, cycle budgets and delay slots. The common
second compiler lifts the emitters' RV32 operations before compression.
It uses local SSA value numbers inside a straight-line block, plus
register liveness across direct edges. Guest flags are ordinary values
in this representation. It pins the existing register assignment at
joins and calls. There are no global SSA merges or speculative memory
loads. This runs inside the firmware with no LLVM runtime.

* [Sampling and publication](../../../../crates/retro/src/rv32/tier.rs)
  use one profile per linked image. The final build samples one call in
  eight with a rotating slot. A call that spends no guest clocks earns
  no heat. Entry cost is capped at 256 clocks. A scheduler deadline
  contributes a second PC observation with weight 128. Samples stop at
  4,096 calls or at 125,000 sampled clocks after at least 128 samples.
* [Extraction](../../../../crates/retro/src/rv32/hot.rs) starts with
  up to six 64-byte guest ranges. It follows direct edges and includes
  recovery code, then retries with fewer ranges if necessary. A hot
  section can occupy at most 14 KiB. H8 far jumps are recognized as
  AUIPC/JALR pairs. Known cold destinations point to retained first-tier
  labels. Unresolved indirect transfers still check the guest PC.
* [Optimization](../../../../crates/retro/src/rv32/ir.rs) threads
  jumps, skips proven invariant reloads on loop back edges, folds
  constants, fuses scaled adds and memory displacements, removes dead
  integer writes and assigns short-lived values to available RV32C
  registers when this saves space. Loads and stores are retained.
  If liveness does not converge within 24 passes the compiler treats
  every register as live.
* [Publication](../../../../boards/corep4x/src/jit.rs) uses the existing
  32 KiB of SRAM and 2 MiB of PSRAM. The first mapping stays executable
  throughout compilation. A single caller takes the profile, releases
  the lock and publishes a second immutable mapping. Concurrent callers
  can continue on the first. A bitmap selects the mapping for subsequent
  calls. The new table covers cold destinations reached within a hot
  call. A promotion failure leaves the first mapping in service.

The profile retains a temporary copy of uncompressed emitter output
in heap memory until a promotion attempt or image destruction. The
executable arenas did not grow. This implementation promotes at most
once per image. A warmup dominated by reset and polling may miss the
later search. Direct-entry counts exclude internal transitions and
can include an immediate guard exit.

## Hardware protocol

The [board procedure](README.md#reproduction) uses one fresh machine
per opening. It includes compilation cost in the phase where it occurs.
Use the same selection for the firmware and the decoder.

```sh
export FEMTOCHESS_BENCH_SETS="feagv5 osa_bforce osa_sparc feagv11 feagv10 fdes2265 premiere sdiamond avrmax"
python3 tools/vintage/rv32/board.py --out "$results" --sets "$FEMTOCHESS_BENCH_SETS" "$results/test.log"
```

[Measured runs](../../../../docs/measurements/vintage-rv32/corep4x/tier2.csv) use the following build names.

* `warm` sampled all calls and switched the whole image to the new table.
* `compact` compressed the new entry sequence and added jump threading
  and memory displacement fusion.
* `selective` used the sampling schedule above, entered the second
  mapping only for selected ranges and linked known cold edges directly.

The CSV sums compiler events and published code sizes across promotions
within each game. These are counts of compile-time transformations.
The SRAM and PSRAM byte columns count optimized bodies, excluding tables,
alignment, temporary data and the first generation. Search counter
columns follow the [hardware counter protocol](../../../../docs/measurements/vintage-rv32/corep4x/hot-blocks.md#reproduction-and-checks).
The 32-bit cycle counter wraps every 10.74 seconds at 400 MHz.
Use elapsed time for ratios. One run per cell cannot establish small gains.

## RV32 execution evidence

The final six RV32 replays per opening compared CPU state, memory
effects and clocks with the interpreter on 1,353,972,092 translated
guest instructions. The counters observed 6,098,275 direct calls into
optimized labels, summed over all linked images. The counters run on
Linux RV32 and do not enter the hardware timing measurements.

| Set | 1.Na3 instructions | 1.Na3 direct entries | 1.g4 instructions | 1.g4 direct entries |
|---|---:|---:|---:|---:|
| avrmax | 6,688,345 | 33,761 | 5,398,049 | 26,733 |
| feagv11 | 337,371,137 | 163,341 | 7,125,113 | 68,112 |
| feagv5 | 39,006,581 | 1,891,786 | 24,059,072 | 2,053,513 |
| osa_bforce | 102,522,080 | 624,332 | 92,528,826 | 636,941 |
| osa_sparc | 347,534,889 | 88,863 | 286,316,526 | 88,348 |
| sdiamond | 52,645,048 | 211,246 | 52,776,426 | 211,299 |

Both V5 fallback runs checked 6,688,911 instructions each. The two-thread
run checked 4,655,956 on the reporting thread. The full V5 replays used
serial scheduling. The physical board used both cores. RV32 sweeps
covered 33,598 MC68000 forms, 33,881 later 68k forms, 3,360 SPARC cases,
55,979 H8 forms, 46,949 H8S forms and 58,369 AVR forms.

All 891 active host tests in the retro crate passed with all four
translators enabled. The harness skipped 25 marked tests. Three
standalone allocation tests covered lease lifetime and alignment.

## Reproducing the differential checks

```sh
set -eu
BENCH_FEATURES=sparc-check,h8-check,avr-check bash tools/vintage/rv32/build.sh "$out"
for check in JIT_OPCODES SPARC_OPCODES H8_OPCODES H8S_OPCODES AVR_OPCODES; do
    env "$check=1" qemu-riscv32 "$out/bench"
done
for move in b1a3 g2g4; do
    for set in feagv5 feagv11 osa_bforce osa_sparc sdiamond avrmax; do
        log="$out/$set-$move.log"
        FIRST_MOVE="$move" qemu-riscv32 "$out/bench" "$set" < "$ROM/$set.zip" > "$log" 2>&1
        grep -E '^[1-9][0-9]* direct tier 2 entries' "$log"
        grep 'instructions checked' "$log"
    done
done
SKIP_HOT=1 NA3_MS=250 qemu-riscv32 "$out/bench" feagv5 < "$ROM/feagv5.zip"
DECLINE_TIER2=1 NA3_MS=250 qemu-riscv32 "$out/bench" feagv5 < "$ROM/feagv5.zip"
V5_PARALLEL=1 NA3_MS=600 qemu-riscv32 "$out/bench" feagv5 < "$ROM/feagv5.zip"
```

The two failure scenarios force a single mapping for the optimized
section and a declined second publication respectively. They are Linux
bench controls. The opcode sweeps sample operand states. Their totals
are independent of runtime coverage.
