# Vintage machines on RV32

[Results for 350 ROM sets](results.csv) compare the same harness on
`a388d01` and the optimized interpreters. Each value is the number of
RISC-V instructions executed per second of the machine's time. Lower is
better. No ROM data is included.

## What fits

The CoreP4X runs the engine on one 400 MHz core. At an **assumed** sustained
0.8 instructions per cycle, a machine needs to stay below 320 million
instructions per emulated second to keep up. Each row below counts the sets
that fit in **all three** short windows at the given throughput.

| Assumed throughput | Before | After |
| --- | ---: | ---: |
| 280 M/s | 312 | 321 |
| 300 M/s | 312 | 322 |
| 320 M/s | 312 | 325 |
| 360 M/s | 320 | 325 |

These are workload estimates. The Linux RV32GC bench enables Zba, Zbb and Zbs
and used size optimization and fat LTO in the 350-set campaign. The P4 uses RV32IMAFC
with these bit extensions. Linux has a different ABI, double precision and a
different runtime. QEMU instruction counts omit cache and PSRAM stalls,
branch penalties and the time other tasks spend on the core. For a hardware
check, compare machine time against elapsed time in fast mode over several
moves on a physical board. Espressif discusses [cycle counters, task pinning
and flash placement](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/api-guides/performance/speed.html).

The full CoreP4X firmware also played London 32 under esp-emu with the radio
disabled and vintage speed set to fast. From the player's move to the engine's
reply, 1.e4 took 4.17 → 3.27 simulated seconds, 2.d4 took 2.64 → 2.06, and
2.Nf3 after takeback took 2.64 → 2.04. Both runs saved the same moves and draw.

## Protocol

* Load a user's ZIP through the normal ROM loader and construct the machine.
  Each set gets its own process. The QEMU plugin counts instructions by
  translation block. A write to stdout marks each boundary.
* Measure 125 ms immediately after power-on (`boot`), advance another 875 ms,
  then measure 125 ms (`poll`). Ask the machine to play White via `Hands::go`
  and measure the next 125 ms (`play`). Use the actual machine clock delta
  to include the instruction crossing the end of each window.
* In a separate run, enter 1.Na3 instead of asking the machine to play White.
  Measure the next two seconds (`na3`). Blank cells mean the set was outside
  this 18-machine sample.
* The windows exercise the emulators, including display and timer activity.
  A program may still be starting up or already waiting after a book move.
  Use the integration tests to check that it actually plays. The harness
  covers public machine constructors with the required controls. It skips
  other sets and reports their count.

## Repeat the campaign

The run used Linux, Rust nightly-2026-10-19 with rust-src, Zig 0.17.0,
QEMU 11.1.3 with plugin headers, a C compiler, pkg-config, GLib headers
and Python 3. Run from the repository root with FEMTOCHESS_ROMS pointing
to the directory of ZIP files. Keep the two trees on the same toolchain.

```sh
work=$(mktemp -d)
mkdir "$work/base"
git archive a388d01 Cargo.toml crates/retro crates/engines crates/m68k |
    tar -C "$work/base" -xf -
tools=tools/vintage/rv32
export BENCH_SIZE_ONLY=1
for variant in before after; do
    root=$PWD
    if [ "$variant" = before ]; then root=$work/base; fi
    bash "$tools/build.sh" "$work/build" "$root"
    python3 "$tools/run.py" "$work/build" "$FEMTOCHESS_ROMS" > "$work/$variant.csv"
    BENCH_FEATURES=na3 bash "$tools/build.sh" "$work/build" "$root"
    python3 "$tools/run.py" "$work/build" "$FEMTOCHESS_ROMS" \
        mm4tk arbv2 mm5 polgar10 lond32 lyon32 port32 port32b dallas32 roma32 \
        berlinp gen32 avrmax atm18mcc feagv5 feagv7 feagv10 fdes2325 \
        > "$work/$variant-na3.csv"
done
unset BENCH_SIZE_ONLY
```

The `play` column of the second run supplies `na3` in the combined CSV.
Keep the generated Cargo.lock for future runs. ROMs reach QEMU on stdin.

## Design choices

* The 65C02 page table stores offsets relative to the CPU address. The
  MM IV/V, Polgar, Academy and ARB V2 use fixed maps with direct program
  fetches. The ARB V2 retains per-instruction VIA deadlines.
* The 68k loop picks its engine once per slice. The ROM has a checked
  halfword view and an ordinary byte fallback. Only infallible buses skip
  rollback logging. The V5 exchanges latches every 64 clocks. Inlining bus
  construction helps both CPUs without requiring 250,000 inter-core barriers
  per second. The other P4 core runs the application and services.
* The AVR decodes immutable flash once and shares it across snapshots.
  Each flash word needs two extra bytes, 8 KiB per program. An arithmetic
  table supplies the result flags. LED matrices walk only set bits via CTZ.
* The [interpreter dispatch study by Ertl and Gregg](https://jilp.org/vol5/v5paper12.pdf)
  and [QEMU translator documentation](https://qemu-project.gitlab.io/qemu/devel/tcg.html)
  describe ways to reduce dispatch overhead. This implementation keeps the
  instruction boundary for interrupts, faults and memory-mapped I/O.

## Shared 68020, 68030 and 68040 translator

Enable the experimental CoreP4X feature `m68k-jit` to translate loops on
the device. The earlier `genius-jit` name remains an alias. Both default to
off. The player supplies the usual ZIP. The firmware needs no external compiler,
preprocessed ROM or LLVM runtime. The separate 68000 engine stays on its
interpreter.

The shared CPU dispatch and bus have three paths for the flat-clock models.

* A repeated backward branch can start a trace of up to 48 guest instructions.
  The compiler follows known branches and matched BSR/RTS pairs. It requires a
  balanced stack and known final NZVC. RV32 computes the extend bit if needed.
  Following [LLVM's loop invariant code motion](https://llvm.org/docs/Passes.html#licm-loop-invariant-code-motion),
  the emitter loads live-in words once, holds D0–D7 in caller-saved registers
  and writes modified words once on exit. It reuses address calculations and
  removes repetitions with identical effects and no loop-carried dependency.
* Counted loops can use bulk tests, fills, copies or indirect word restores.
  The CPU checks the body again on entry and bounds each operation by both the
  memory window and the remaining clocks. One remembered entry stays active
  between full probes.
* Branches with data-dependent successors can use a smaller dispatch loop
  for code in zero-wait RAM. It reads instructions afresh, charges ROM waits
  and fuses common instruction pairs. The ordinary interpreter handles misses.

Native code only addresses the D register array and the primary RAM through
constant offsets. Calls check the map, address registers, instruction bytes
and specialized data. Guarded reads must be disjoint from stores. Device
accesses, pending interrupts, trace mode, unsupported address ranges and
unrecognized instructions go through the ordinary CPU. All paths share the
same interrupt deadlines and elapsed clocks for timed I/O.

The P4 reserves 2 KiB of scratchpad with PMP enabled. The native entry points
are immutable until reboot. Equal programs share space across snapshots and
machines. When the arena is full, new traces fall back to interpretation.
The Linux bench uses one RX mapping per entry and the same aggregate budget.

### Results for 31 ROM sets

[Raw instruction counts](m68k-jit.csv) compare `8fdb916` (before), the
updated interpreter at optimization level 3 for the retro and m68k crates
(interpreter), and the same build with `na3,jit` (after). Each row has
125 ms of boot, 125 ms of polling and four independent runs after entering
1.Na3. The four durations are cumulative from the same point. They can include
initialization, search and waiting for input. A fast average can hide a burst.
For example, London Tournament (`lond32t`) takes 412 M/s over the first 50 ms
and 140 M/s over two seconds.

Sets within budget in all six windows out of 31 tested, counting variants separately.

| Assumed RV32 throughput | Before | Updated interpreter | With JIT |
| --- | ---: | ---: | ---: |
| 280 M/s | 6 | 8 | 14 |
| 300 M/s | 6 | 9 | 15 |
| 320 M/s | 9 | 9 | 18 |

Millions of RV32 instructions per emulated second after the changes.
The last column divides 320 M/s by the most expensive of all six windows.

| Set | Boot | Poll | 50 ms | 250 ms | 500 ms | 2 s | Estimated minimum |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| gen32 | 35 | 70 | 261 | 163 | 213 | 118 | 1.23× |
| gen32a | 35 | 105 | 268 | 172 | 222 | 145 | 1.19× |
| gen32l | 35 | 69 | 265 | 146 | 215 | 123 | 1.21× |
| berlinp | 80 | 51 | 271 | 164 | 114 | 76 | 1.18× |
| lond32 | 67 | 34 | 143 | 149 | 149 | 137 | 2.14× |
| lyon32t8 | 251 | 181 | 88 | 182 | 587 | 891 | 0.36× |
| feagv7 | 107 | 33 | 774 | 748 | 740 | 727 | 0.41× |
| feagv10 | 354 | 34 | 2059 | 2063 | 2059 | 2073 | 0.15× |
| feagv11 | 674 | 304 | 5932 | 5958 | 5968 | 5923 | 0.05× |

For `gen32` at 50 ms the original interpreter used 618 M/s, the updated
interpreter 519 M/s and the JIT build 261 M/s. The tradeoff on `feagv7`
is 703 → 774 M/s during the first 50 ms, against 584 → 33 M/s when polling.
The V11 models a 68060 through the 68040 engine. The V10 and V11 fit during
polling but need much broader coverage of data-dependent search code. No
physical P4 timings have been collected for this experiment.

### Firmware check

In esp-emu with the radio off and vintage speed set to fast, Genius played
1.e4 e5 2.d4 exd4, took back the second move and replied to 2.Nf3 with Nc6.
The saved game ended in a draw. The firmware log shows 1.03, 0.94 and 0.84
simulated seconds from each player move to its reply, including application
work. The original interpreter took 7.57, 6.37 and 5.07 seconds. The four
native entries used 1,008 of 2,048 scratchpad bytes. The non-emulator
release image used 15,424,768 of 16,646,144 application bytes. The same game in the
RV32 differential build checked 92,322 native calls over 1,928,631 iterations.

### Reproduce the 68k runs

Use the toolchain above. The reference build uses the earlier CPU sources
and size optimization with the same timing harness. Use a fresh process for
each set. The CSV's first column lists the sets to run.

```sh
tools=tools/vintage/rv32
work=$(mktemp -d)
mkdir "$work/base"
git archive 8fdb916 Cargo.toml crates/retro crates/engines crates/m68k |
    tar -C "$work/base" -xf -
mapfile -t sets < <(tail -n +2 "$tools/m68k-jit.csv" | cut -d, -f1)
for variant in before interpreter after; do
    if [ "$variant" = before ]; then
        BENCH_SIZE_ONLY=1 BENCH_FEATURES=na3 bash "$tools/build.sh" "$work/build" "$work/base"
    elif [ "$variant" = interpreter ]; then
        BENCH_FEATURES=na3 bash "$tools/build.sh" "$work/build"
    else
        BENCH_FEATURES=na3,jit bash "$tools/build.sh" "$work/build"
    fi
    for ms in 50 250 500 2000; do
        NA3_MS=$ms python3 "$tools/run.py" "$work/build" "$FEMTOCHESS_ROMS" "${sets[@]}" \
            > "$work/$variant-$ms.csv"
    done
done
```

The check build replays each native call and compact RAM run with the
interpreter. It compares PC, D and A registers, SR, clocks and the whole
primary RAM bank. It requires at least one native call. Run directly under
QEMU without the counter plugin. The host unit tests compare bulk loops at
different budgets and try every opcode word on each of the three CPU models.

```sh
cargo test --release -p femtochess-retro --features m68k-jit-check --lib jit68k
BENCH_FEATURES=na3,jit-check bash "$tools/build.sh" "$work/build"
for set in gen32 gen32a gen32l berlinp lond32t8 van32t8 feagv7 feagv10 feagv11; do
    NA3_MS=250 qemu-riscv32 "$work/build/bench" "$set" < "$FEMTOCHESS_ROMS/$set.zip"
done
JIT_GAME=1 qemu-riscv32 "$work/build/bench" gen32 < "$FEMTOCHESS_ROMS/gen32.zip"
python3 tools/esp-emu/run.py --scenario game --no-radio --genius "$FEMTOCHESS_ROMS/gen32.zip" \
    --m68k-jit --out "$work/native"
```
