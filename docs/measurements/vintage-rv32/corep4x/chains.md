# JIT exits, direct branches and SPARC register allocation

On 2026-12-20 the same 400 MHz CoreP4X ran the [two openings on nine
machines](chains.csv). All 18 moves matched their references. Boot, input
and search guest times matched the [previous cold runs](search-timing.csv).
The sum of search wall times fell from 82.065 s to 75.455 s (8.1%).
15 of 18 searches reached real time in each build. These are individual
runs, so small changes need repeats. The new run used fresh games without
the additional replay measurements.

| Machine | 1.Na3 before | 1.Na3 after | 1.g4 before | 1.g4 after |
|---|---:|---:|---:|---:|
| Kasparov SPARC | 0.647× | 0.902× | 1.093× | 1.606× |
| OSA Brute Force | 1.154× | 1.161× | 1.513× | 1.511× |
| Elite Avant Garde V5 | 0.460× | 0.479× | 1.083× | 1.073× |
| Elite Avant Garde V11 | 0.683× | 0.669× | 6.608× | 6.355× |
| feagv10 | 1.582× | 1.526× | 6.537× | 6.302× |
| fdes2265 | 4.498× | 5.610× | 1.633× | 1.660× |
| premiere | 2.317× | 2.445× | 2.939× | 2.932× |
| sdiamond | 1.435× | 1.410× | 1.435× | 1.411× |
| avrmax | 4.895× | 4.878× | 5.495× | 5.471× |

Total time through the first reply (go_us) dropped from 162.704 to
154.081 s. For the 14 games comparable with [the earlier game
build](sram.md), the total went from 145.567 to 142.735 s. SPARC accounts
for the entire net improvement against the latter baseline. The other
six machines each took 1.3–5.2% longer. The nine-set diagnostic image
occupied 10,939,728 bytes, SHA-256
`b4f772d7e9727a459e9f5a1d06b80be1e5f7bc455f8ccf5a249c418fbf788f45`.

## Where the time goes

* Both RV32 tiers now follow direct jumps through up to eight links
  per visit, keeping branch reach, call returns and independent entries
  intact. The optimization runs before code compaction.
* The SPARC translator now covers the last 296 bytes of the search
  routine, including its return delay slot. The same extent controls
  verification and invalidation on writes. A single assignment of guest
  registers to physical registers follows the most frequent operands in
  the program across direct and indirect branches. Window changes and
  exits synchronize them. After 1.Na3, 473,641 exits outside the compiled
  range disappeared. Native instructions per call rose from 144 to 609.
* On V5, both CPUs can test their respective status registers directly.
  I/O with side effects still returns to the interpreter. Classic 68k
  also handles register bit changes and their variable cycle cost.
  Early exits fell from 455,221 to 280,850 after 1.Na3. Of 3,694,646
  calls, 3,413,796 still ended at a deadline. The 64-clock handoffs
  leave room for just 6.1 guest instructions per call on average.
* V11 already executes 1,887 guest instructions per call after 1.Na3.
  Two display write sites account for 64,936 of 169,064 early returns.
  The next experiment should batch output while preserving timestamps,
  interrupt boundaries and all externally visible changes.
* H8 now handles more immediate CCR masks while preserving the interrupt
  deferral rules. Brute Force early exits fell from 63,526 to 45,132
  after 1.Na3, with little change to wall time.

## Reproducing the counters

The [exit counts](exits.csv) come from checked Linux RV32 runs under
QEMU. Wall times above come from the physical P4. From the repository
root, with a private ROM directory in ROM, run the following commands.

```sh
BENCH_FEATURES=sparc-check,h8-check,avr-check bash tools/vintage/rv32/build.sh /tmp/check-exits
for opening in b1a3 g2g4; do
    JIT_EXITS=1 FIRST_MOVE="$opening" qemu-riscv32 /tmp/check-exits/bench osa_sparc < "$ROM/osa_sparc.zip"
done
```

Sum the JIT_EXITS lines for the same search over all linked regions.
Each call ends at a deadline or returns early with a positive budget.
Empty returns consumed no clocks. Outside returns ended beyond the
image. These two subsets can overlap. Step excludes early returns
redirected to other fast paths on later 68k CPUs. JIT_EXIT reports the
most common early offsets relative to the image. Native instruction
counts require the check features and cover guest instructions during
search. Checked totals include reset and input as well. The 18 games
checked 1,543,468,540 instructions after the changes. The counters are
absent from the board firmware.

## SPARC follow-up

A separate development build counted guest PCs over 135 million
instructions during 1.Na3. About 14.1 million branches had an annulled
integer delay slot, and 7.7 million memory operations used %g6 with an
immediate offset. The [SPARC-only run](sparc-chains.csv) combined two
changes. It folded one-cycle annulled slots into the preceding arithmetic
and cached a checked pointer for the 4 KiB below %g6. Updating %g6
recomputes the pointer. An unaligned base, a window outside RAM or a
window intersecting executable text forces an interpreter exit on access.

| Opening | Original | Nine-set build | SPARC follow-up | Guest seconds | Wall seconds |
|---|---:|---:|---:|---:|---:|
| 1.Na3 | 0.647× | 0.902× | 0.917× | 10.000015 | 10.904986 |
| 1.g4 | 1.093× | 1.606× | 1.609× | 5.000006 | 3.107490 |

Both replies and all six guest durations matched. Move entry rose from
0.832× and 0.820× to 1.378× and 1.377×. The combined changes saved
another 181 ms on 1.Na3 and 7 ms on 1.g4 in these runs. The latter
difference is too small to draw a conclusion. A further 905 ms is needed
on 1.Na3. [Early returns](sparc-exits.csv) rose from 43,309 to 70,513 on
1.Na3 as the JIT requires enough cycles for the entire fused group.
This is still 90.4% below the initial 734,546 returns. The next candidate
is a short-budget path to the individual instructions already compiled
for independent entry at branch and slot addresses.

The SPARC diagnostic image occupied 10,940,960 bytes, SHA-256
`3f8c233733215aebead191682a5e832352b95fd0aaed6ebafbe4faba9362b8aa`.
The two builds differ in code layout and the number of enabled sets.
No timings from the SPARC-only run are included in the nine-set totals.

## Validation

The release host suite passed 896 tests across 84 binaries, with 25
ignored. Linux RV32 checked 33,814 MC68000 forms, 33,881 later 68k
forms, 55,979 H8, 46,949 H8S and 58,369 AVR forms. The final SPARC
sweep checked 4,360 cases, including 160 at data window boundaries.
A separate SPARC three-reply game checked 574,469,436 instructions.
The two V5 fallback runs checked 6,689,833 instructions each. The
two-thread replay checked 4,657,093 instructions on the main CPU.

The separate run with the exit counters enabled passed 482 library
tests, including the partition of early returns and deadlines. The
release game candidate passed image verification at 10,888,624 bytes
(65.41% of the application partition), SHA-256
`bae119160f1a164005f2646b41a76f0fc046fea353660ebae9a6be72c90e0caf`.
The physical runs above used the instrumented builds.

We restored the original 10,837,952-byte game image and verified its
flash hash. The board confirmed startup at 77.365 s with the SD card,
DGT, Gaia, 415 vintage programs, 290 endgame files and 41 opening
books. The restored firmware logged eight transient CST3XX touch read
errors in the 98 s capture. The previous startup capture had none.
The effect on physical touch input remains unverified.
