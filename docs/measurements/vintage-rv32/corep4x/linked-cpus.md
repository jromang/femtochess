# CoreP4X JIT measurements on the last ten sets below real time

The [original board and test protocol](../../../../tools/vintage/rv32/corep4x/README.md#vintage) were used again
on 2026-12-19. Both diagnostic builds include local changes on top of
`7e6a0e3`. Each search starts from a fresh machine at the default level
in Fast mode. The metric is emulated search time divided by wall time.
A larger value means a faster search. Startup and move entry have
separate timings in the CSV files.

The baseline takes the latest row for each set and opening in
[vintage.csv](../../../../tools/vintage/rv32/corep4x/vintage.csv), [jit68k.csv](../../../../tools/vintage/rv32/corep4x/jit68k.csv) and
[cache-68k.csv](../../../../tools/vintage/rv32/corep4x/cache-68k.csv), in that order. The [first pass](linked-cpus.csv)
covers the ten sets below 1× and two controls, V10 and Portorose.
The [second pass](classic.csv) replaces the seven MC68000 measurements
after changes to register handling, ROM reads and MOVEM.L.

## Results

Of the 413 ROM sets, **410 reached 1× on both searches**, up from 403.
The same 410 also kept pace during boot and input. For search alone, 389
sets reached 1.20× on both openings, up from 383. These totals combine
the 12 retested sets with the 401 unchanged measurements. All 38 replies
across the two passes and all 114 guest phase durations matched the
baseline exactly.

| Set | Previous minimum | 1.Na3 | 1.g4 | Ratio of minima |
|---|---:|---:|---:|---:|
| `fdes2265` | 0.932× | 4.265× | 1.766× | 1.89× |
| `fdes2265a` | 0.938× | 4.312× | 1.768× | 1.88× |
| `feagv10` | 1.506× | 1.581× | 7.806× | 1.05× |
| `feagv11` | 0.643× | 0.669× | 7.673× | 1.04× |
| `feagv5` | 0.424× | 0.448× | 0.873× | 1.06× |
| `fex68km3` | 0.897× | 4.590× | 4.563× | 5.08× |
| `fex68km3a` | 0.899× | 4.238× | 4.239× | 4.72× |
| `fex68km3b` | 0.896× | 4.254× | 4.261× | 4.75× |
| `osa_bforce` | 0.834× | 1.013× | 1.368× | 1.21× |
| `osa_sparc` | 0.484× | 0.657× | 1.026× | 1.36× |
| `port32t` | 1.662× | 1.689× | 3.130× | 1.02× |
| `premiere` | 0.982× | 2.345× | 3.150× | 2.39× |

The last column divides the new slower search speed by the previous
slower search speed. Brute Force has only 1.3% headroom on 1.Na3.
Both Designer sets went from about 1.005× on 1.g4 in the first pass
to over 1.76× in the second.

V5 improved on 1.Na3 relative to the baseline but regressed on 1.g4
from 1.025× to 0.873×. Boot and input fell from about 1× to 0.87×.
The second pass recovered part of the first pass loss (0.387× and
0.748× on the two searches). At 16 MHz, the V5 still needs a rendezvous
every 4 µs of guest time. V5, SPARC and V11 all remain below real time
on 1.Na3.

Each opening was timed once per build. Small differences can include
binary layout and run-to-run variation. Other openings, longer games
and higher levels may exercise different code.

## What changed

* The original MC68000 shares the 68k emitter and uses separate bus
  timings, a two-word prefetch queue and guarded ROM and RAM access.
  MOVEM.L handles stack transfers and MC68000 displacements. The latter
  accept longwords at even addresses and check the trailing read.
* The V5 uses the translator on both processors. The existing 64-clock
  synchronization interval stays in place. The second pass keeps native
  registers across slices and permits data reads across the 128 KiB ROM.
  The secondary CPU can test its status latch within a slice. Data ports
  and interrupt handling still use the interpreter.
* The H8 uses the selected 16 KiB OSA RAM bank on Brute Force. P6 writes
  leave native code before the next access. New translations cover
  indirect bit updates, DIVXU.B and decimal adjustment.
* SPARClite uses shared RV32 instruction compression and out-of-line
  exits. The translator handles signed and unsigned multiply with and
  without condition codes, Y register access and SCAN.
* The 68020–040 family benefits from indexed addressing using Zba,
  fewer register transfers and additional EXG, EXT.L, ADDX and SUBX
  forms. The emulated clock rates and timing models are unchanged.

## Reproduction

Follow the [board procedure](../../../../tools/vintage/rv32/corep4x/README.md#reproduction), setting
`FEMTOCHESS_BENCH_SETS` before building and supplying
`--sets "$FEMTOCHESS_BENCH_SETS"` to the decoder.

```sh
classic="fex68km3 fex68km3a fex68km3b fdes2265 fdes2265a premiere feagv5"
export FEMTOCHESS_BENCH_SETS="$classic osa_bforce osa_sparc feagv11 feagv10 port32t"
# For the MC68000 subset only, use this setting instead
export FEMTOCHESS_BENCH_SETS="$classic"
```

The two application SHA-256 digests in run order were
`07865ff1d394edf12b1cd82528d2e7d28cc8b49a78c81fd42e0fb1a346a2b7ab`
and `1c7f917bb9fbb788aa1e291bb679b4d5d2d02fd0bbff252778668bb89243a152`.

For differential checks on RV32 Linux, run these commands from the
repository root. These tests compare native execution to the interpreter.
The opcode sweeps use selected initial states and extension words.
Their counts measure accepted test cases, not dynamic coverage.

```sh
out="$PWD/target/rv32-check"
BENCH_FEATURES=sparc-check,h8-check bash tools/vintage/rv32/build.sh "$out"
for check in JIT_OPCODES SPARC_OPCODES H8_OPCODES H8S_OPCODES; do
    env "$check=1" qemu-riscv32 "$out/bench" || exit 1
done
```

The sweeps ran 33,598 native MC68000 forms, 33,753 family forms,
55,979 H8 forms, 46,949 H8S forms and 1,680 SPARClite arithmetic
cases. The MC68000 checks also exercise MOVEM.L at both RAM boundaries,
including the trailing read, an odd address and all 16 registers.
The H8 checks cover both 16 KiB and 32 KiB mapped banks.

To replay the V5 with both CPU threads and check the native blocks,
set `ROM` to the directory containing the prepared archives.

```sh
V5_PARALLEL=1 NA3_MS=350 qemu-riscv32 "$out/bench" feagv5 < "$ROM/feagv5.zip"
```
