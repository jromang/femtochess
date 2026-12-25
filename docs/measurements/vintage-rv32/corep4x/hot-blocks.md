# CoreP4X measurements for the V5, V11 and two OSA modules

We reran four sets on the [same physical CoreP4X](../../../../tools/vintage/rv32/corep4x/README.md#vintage)
on 2026-12-19. Each build starts each opening on a fresh machine, using
the default level and Fast mode. The display and board services run
during the test. The numbers below divide the emulated time waiting for
the reply by the wall time for that phase. Values above 1× keep pace.
Each cell represents one run. Small differences can be noise.

## Results

| Set | 1.Na3 baseline | 1.Na3 final | 1.g4 baseline | 1.g4 final |
|---|---:|---:|---:|---:|
| OSA Brute Force | 1.008× | 1.147× | 1.349× | 1.548× |
| Elite Avant Garde V5 | 0.442× | 0.457× | 0.850× | 1.134× |
| Kasparov SPARC | 0.658× | 0.665× | 1.024× | 1.171× |
| Elite Avant Garde V11 | 0.667× | 0.685× | 7.654× | 7.647× |

Brute Force gained 13.9% on its slower reply. Its linked H8 image
shrank from 933,500 to 790,788 bytes between the last two builds.
The V5 gained 33.4% on 1.g4 and now also keeps pace during startup
and move entry. SPARC input is still below real time at 0.865–0.877×.
The V11 change on 1.g4 was below 0.1%.

All 32 replies matched the reference moves. Each opening reproduced
the same guest times for all three phases across the four builds.
Total elapsed time for eight fresh games through the first reply fell
from 141.65 to 120.56 seconds, including startup and input.
Only these four sets were measured again.

The largest gap is still the V5 on 1.Na3. It needs another 2.19×
speedup on that search. SPARC needs 1.50× and the V11 needs 1.46×.
The next useful experiment is to measure code fetch costs in active
search separately from polling. Linked images still live in PSRAM,
and the 32 KiB internal arena still holds small 68k traces.

[All timings](hot-blocks.csv) include startup, move entry and search in
microseconds. The four builds used the following changes in sequence.

* `baseline` used the CPU code from `5e9bc8e` with hardware counters.
* `shared` added the shared RV32 optimizer, ROM polling on the HD6301,
  H8 input snapshots, grouped SPARC arithmetic, a larger MC68000 code
  window and additional 68k translations.
* `loops` added shared recovery code generation, H8 carry loops,
  SPARC polling with byte counters and adaptive V5 synchronization.
* `final` shared H8 memory access routines across instructions, emitted
  direct SPARC loads into resident registers and shared the aligned page
  check between SPARC and the 68040.

## What the JIT checks

The shared RV32 pass marks all dispatch entries, branch targets and call
returns before eliminating dead register writes, combining address
arithmetic and shortening jumps. The H8, SPARClite and 68k emitters share
the placement and patching of slow paths. Only guards with matching
recovery state can reuse one. The 68k state includes outstanding clocks
and flags. The SPARC state includes the return register of a pending call.

The HD6301 recognizes read-only ROM polling and stops before timer events.
The H8 treats port inputs as stable only during a call, exits on port
writes and leaves the final increment of a carry loop to ordinary code.
SPARC can count multiple polls when loads read stable RAM disjoint from
the counter. It leaves a complete iteration for flags, registers and
delay slots. No loop depends on a specific ROM address.

The V5 still checks the main processor at 64-clock intervals. A worker
can defer an exchange during reset or a verified wait on an empty latch.
Port activity, the next interrupt and early returns all limit deferral.
The V11 still runs the 72 MHz 68060 model with the 68040 core. Register
shifts now cover 128 more byte and word forms.

## Reproduction and checks

Use the [board procedure](../../../../tools/vintage/rv32/corep4x/README.md#reproduction) with the following
selection, also passed to the decoder via `--sets "$FEMTOCHESS_BENCH_SETS"`.

```sh
export FEMTOCHESS_BENCH_SETS="feagv5 osa_bforce osa_sparc feagv11"
```

The final diagnostic application was 10,878,288 bytes with SHA-256
`d663eb82b0510d6f243bd8b79d299d61fe14472583d86732f1ad28651fc25405`.
The subsequent game build also packs the MC68000 cache's three size
fields into eight bytes. The guest code and timing rules are unchanged.
[Final counters](hot-counters.csv) record the raw 32-bit cycle delta
and L1 instruction and data miss counters on cores 0 and 1. The cycle
delta wraps every 10.74 seconds at 400 MHz. Use wall time for ratios.
The cache counters include other tasks. They are cleared per phase.
The baseline used cumulative counters and reached saturation, so its
cache samples are excluded.

The [RV32 differential tests](linked-cpus.md#reproduction) exercised
33,598 MC68000 forms, 33,881 later 68k forms, 55,979 H8 forms, 46,949
H8S forms and 1,680 SPARC arithmetic cases. The H8 boundary checks
cover partial iterations and both byte and word rollover. The sweeps
sample operands and initial states. They do not measure runtime coverage.

The RV32 checks also replayed each translated region in the interpreter.
Through the reply to 1.Na3, this checked 102,522,080 guest instructions
on Brute Force, 347,657,372 on SPARC, 39,006,581 on the V5 and
337,371,137 on the V11. The SPARC 1.g4 replay checked another
286,469,011. The V5 used serial scheduling for the full differential
replay. A separate two-thread run checked 4,655,956 instructions
through boot, polling and 600 ms of play. The physical board used
both cores on both V5 openings.

```sh
for set in osa_bforce osa_sparc feagv5 feagv11; do
    FIRST_MOVE=b1a3 qemu-riscv32 "$out/bench" "$set" < "$ROM/$set.zip" || exit 1
done
FIRST_MOVE=g2g4 qemu-riscv32 "$out/bench" osa_sparc < "$ROM/osa_sparc.zip"
V5_PARALLEL=1 NA3_MS=600 qemu-riscv32 "$out/bench" feagv5 < "$ROM/feagv5.zip"
```
