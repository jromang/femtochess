# Vintage machines on RV32

This folder holds the benchmarks and the records that they, their tests or other pages use. The
other records are in [docs/measurements/vintage-rv32](../../../docs/measurements/vintage-rv32).

The [386 measurements](i386.md) cover the DOS programs that run in real
mode or with a 32-bit DOS extender.

For the [physical CoreP4X measurements](corep4x/README.md), see the runs on
all 415 programs and GaiaChess P4-B n3200. The campaigns below describe
earlier runs in QEMU and esp-emu. Use the physical timings for hardware
speed comparisons. The [exit counters](../../../docs/measurements/vintage-rv32/corep4x/chains.md#reproducing-the-counters)
identify where linked code returns to the interpreter.

The [Fidelity V5 and V11 campaign](../../../docs/measurements/vintage-rv32/fidelity.md) compares RV32 search
costs on all 20 opening moves and checks dual-core execution in esp-emu.
The [V5 secondary](../../../docs/measurements/vintage-rv32/rendezvous.md) and [primary](../../../docs/measurements/vintage-rv32/primary.md) measurements
show how often both 68000s keep their registers in the JIT across
64-clock exchanges. The [V11 profile](../../../docs/measurements/vintage-rv32/v11-hot.md) breaks down the
effect of strided masks, RV32 bit operations, display writes and
returning to translated RAM after ROM calls.

The [ARM2 and ARM60 campaign](arm.md) covers ten additional programs,
including the Mephisto RISC modules, with four replies per set under QEMU.
The [Tasc R40 comparison](arm.md#tasc-r40) measures four more hardware
profiles with the same R30 archives on CoreP4X at both L2 sizes.

The [V11 LLVM AOT experiment](../../../docs/measurements/vintage-rv32/aot.md) compares five offline builds
with the current JIT under QEMU and includes a local reproduction script.

The [V11 studies](corep4x/v11-traces.md) compare some fifty variants of the 68k translator, of which
two were kept. The others are in the source up to
[6696557](https://github.com/jromang/femtochess/tree/6696557), and their results in these pages.

See [H8S/2000](../h8s.md#performance) for the Star Diamond JIT measurements,
differential replay and firmware game with takeback. The [Star Sapphire
references](ssapphire-openings.csv) cover all twenty legal opening moves.

## Saitek OSA

See [Kasparov SPARC](../sparclite.md) for the MB86930 interpreter, RV32
translator, differential tests and firmware measurements on Galileo.
See the [CoreP4X measurements](corep4x/sparc.md) for both the 512A and 518.

The [RV32 counts](osa.csv) include Galileo and the attached module. Each
number is a count of host instructions per guest second in the named phase.
The table gives the peak search cost across 1.Na3 and 1.g4 in millions.
The [firmware runs](../../../docs/measurements/vintage-rv32/osa-esp-emu.csv) use esp-emu 1.6.0 in fast mode with
radio off. Each speed below is the slowest search after 1.Na3, 2.d4 and
2.Nf3 replacing 2.d4 after takeback. Times exclude boot and move entry.

| Module | Initial RV32 M/s | Optimized RV32 M/s | Initial speed | Optimized speed |
| --- | ---: | ---: | ---: | ---: |
| Maestro A | 442.4 | 214.6 | 0.96× | 1.89× |
| Maestro D | 525.6 | 243.7 | 0.81× | 1.67× |
| Analyst D2 | 525.6 | 243.9 | 0.81× | 1.67× |
| Brute Force | 402.1 | 226.7 | 0.99× | 1.82× |

Both versions use the HD6303Y and R65C02 interpreters and enable the
existing H8 JIT for Brute Force. The optimized scheduler uses slices of
192 host E cycles while quiet and four cycles for 100 µs around a
handshake. Data and control accesses always synchronize the module first.
The R65C02 also has direct RAM and ROM paths and accounts for elapsed
cycles once per slice. The initial scheduler used fixed 16-cycle slices.
The replies matched across both versions. See the [physical Maestro trials](corep4x/maestro.md)
for all twelve revisions on CoreP4X, the [eight Analyst revisions](corep4x/analyst.md)
and the [Brute Force results](../../../docs/measurements/vintage-rv32/corep4x/p4-229.md)
for the H8 module.

The `interpreter` rows use the optimized bus with H8 translation disabled.
Brute Force needed 391.4 and 429.3 million RV32 instructions per guest
second after 1.Na3 and 1.g4 respectively. With translation, the counts
fell to 218.7 and 226.7 million. Differential replay checked 101,366,896
and 91,766,046 translated H8 instructions against the interpreter without
a mismatch. The 16 KiB bank window and OSA ports go through the board
callbacks. The firmware test also checks that the H8 code was linked.
With the same optimized bus, the slowest firmware search ran at 1.09×
with the interpreter and 1.82× with the JIT. Both runs played the same
three replies and saved the game after takeback.

See the [OSA setup and firmware tests](../README.md#saitek-osa). To
repeat the optimized instruction counts, run from the repository root.

```sh
tools=tools/vintage/rv32
work=$(mktemp -d)
BENCH_FEATURES=avr bash "$tools/build.sh" "$work/release"
for move in b1a3 g2g4; do
    python3 "$tools/run.py" "$work/release" "$FEMTOCHESS_ROMS" \
        osa_maestroa osa_maestro osa_analyst osa_bforce --first-move "$move"
    INTERPRET=1 python3 "$tools/run.py" "$work/release" "$FEMTOCHESS_ROMS" \
        osa_bforce --first-move "$move"
done
BENCH_FEATURES=h8-check bash "$tools/build.sh" "$work/check"
for move in b1a3 g2g4; do
    FIRST_MOVE="$move" qemu-riscv32 "$work/check/bench" osa_bforce \
        < "$FEMTOCHESS_ROMS/osa_bforce.zip"
done
# Keep the firmware search timer and SRAM layout with H8 translation off.
python3 tools/esp-emu/run.py --scenario game --no-radio --na3 \
    --vintage "$FEMTOCHESS_ROMS/osa_bforce.zip" --out "$work/interpreter"
```

## HMCS400

All four Sphinx models use the interpreter. The [RV32 counts](hmcs400.csv)
cover boot, move entry and search after 1.Na3 and 1.g4. The table gives
the largest count over all six phases in millions of host instructions
per guest second. The last column gives the slowest of the three
[firmware searches](../../../docs/measurements/vintage-rv32/hmcs400-esp-emu.csv) after 1.Na3, 2.d4 and the
replacement 2.Nf3 following takeback.

| Model | Set | Peak RV32 M/s | Minimum search speed in esp-emu |
| --- | --- | ---: | ---: |
| Sphinx Junior | sjunior | 109.7 | 4.16× |
| Sphinx Royal | sroyal | 52.4 | 7.82× |
| Sphinx Granada | granada | 52.4 | 7.78× |
| Sphinx Supra | supra | 52.4 | 7.78× |

The firmware ran in fast mode on esp-emu 1.6.0 with radio off. Timings
exclude boot and move entry. The [game test](../README.md#testing-the-hitachi-4-bit-machines)
also checks the three replies and the saved PGN. Physical board timing
remains unverified.

To repeat the RV32 run with the same build features as the other cores,
set `FEMTOCHESS_ROMS` to the local ROM directory and run from the repository root.

```sh
tools=tools/vintage/rv32
work=$(mktemp -d)
BENCH_FEATURES=avr bash "$tools/build.sh" "$work/release"
for move in b1a3 g2g4; do
    python3 "$tools/run.py" "$work/release" "$FEMTOCHESS_ROMS" \
        sjunior sroyal granada supra --first-move "$move"
done
```

## Protected JIT and HMCS45–47

The 68k, H8 and AVR8 backends now share one checked entry point and
[dedicated executable storage](sram.md). The firmware keeps ESP-IDF
memory protection enabled. The five new HMCS sets use the interpreter.

The [403-set RV32 run](protected.csv) covers 1.Na3 and 1.g4. All 796
replies from the [previous 398-set campaign](v11.csv) matched. The
remaining ten replies are new baselines. The boot, input and search
columns give host instructions per guest second. At an assumed 320 M/s,
401 sets fit all six phases. V11 peaks at 348.3 M/s and the two-CPU V5
at 506.4 M/s in this single-worker run. The latter does not measure
the P4's parallel worker. These instruction counts exclude the board
publisher and physical cache latency.

The [firmware run](../../../docs/measurements/vintage-rv32/protected-esp-emu.csv) uses esp-emu 1.6.0 with radio
off and vintage speed set to fast. All 12 machines completed the game,
takeback and PGN checks. Each row below gives the slowest of the three
searches after 1.Na3, 2.d4 and the replacement 2.Nf3. The 21 previous
replies and guest search durations were unchanged.

| ROM set | Minimum simulated search speed |
| --- | ---: |
| feagv11 | 1.15× |
| berl32t8p | 2.64× |
| feagv10 | 2.73× |
| diamond2 | 2.83× |
| atm18mcc | 3.38× |
| fdes2325 | 3.52× |
| berlinpl | 4.27× |
| pmicrodx | 17.04× |
| cpchess2 | 26.70× |
| electrio | 27.29× |
| mk12 | 27.38× |
| pchess | 35.58× |

The V11 searches used 6.255, 7.126 and 6.232 simulated seconds for
7.2, 8.2 and 7.2 guest seconds. These timings exclude move entry and
startup. Physical board validation remains open.

The combined differential build checked 33,277 68k, 54,987 H8 and
58,369 AVR opcode forms. During 1.Na3 through the first reply it compared
337,345,268 linked V11 instructions, 71,938,754 Diamond II instructions
and 172,808,172 ATmega88 instructions to interpretation. V11 also ran
3,459 checked trace calls. Run from the repository root with local ROMs.

```sh
tools=tools/vintage/rv32
work=$(mktemp -d)
mapfile -t sets < <(tail -n +2 "$tools/protected.csv" | cut -d, -f1 | sort -u)
BENCH_FEATURES=avr bash "$tools/build.sh" "$work/release"
for move in b1a3 g2g4; do
    python3 "$tools/run.py" "$work/release" "$FEMTOCHESS_ROMS" "${sets[@]}" \
        --first-move "$move" > "$work/$move.csv"
done
BENCH_FEATURES=avr-check,h8-check bash "$tools/build.sh" "$work/check"
for test in JIT_OPCODES H8_OPCODES AVR_OPCODES; do
    env "$test=1" qemu-riscv32 "$work/check/bench"
done
for set in feagv11 diamond2 atm18mcc; do
    FIRST_MOVE=b1a3 qemu-riscv32 "$work/check/bench" "$set" < "$FEMTOCHESS_ROMS/$set.zip"
done
for set in feagv11 feagv10 berl32t8p berlinpl fdes2325 diamond2 atm18mcc \
           cpchess2 pchess electrio mk12 pmicrodx; do
    python3 tools/esp-emu/run.py --scenario game --no-radio --na3 \
        --vintage "$FEMTOCHESS_ROMS/$set.zip" --seconds 600 --out "$work/$set"
done
```

## Earlier campaigns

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
  rollback logging. The V5 exchanges latches every 64 clocks. Both CPUs
  keep their memory maps for the duration of a run.
* The AVR decodes immutable flash once and shares it across snapshots.
  Each flash word needs two extra bytes, 8 KiB per program. An arithmetic
  table supplies the result flags. LED matrices walk only set bits via CTZ.
* The [interpreter dispatch study by Ertl and Gregg](https://jilp.org/vol5/v5paper12.pdf)
  and [QEMU translator documentation](https://qemu-project.gitlab.io/qemu/devel/tcg.html)
  describe ways to reduce dispatch overhead. This implementation keeps the
  instruction boundary for interrupts, faults and memory-mapped I/O.

## Shared 68020, 68030 and 68040 translator

CoreP4X translates loops on the device in every firmware build. The player supplies the usual ZIP. The firmware needs no external compiler,
preprocessed ROM or LLVM runtime. The separate 68000 engine stays on its
interpreter.

The protected build has three fast paths for the flat-clock models.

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

Native loop traces only address the D register array and the primary RAM through
constant offsets. Calls check the map, address registers, instruction bytes
and specialized data. Guarded reads must be disjoint from stores. Device
accesses, pending interrupts, trace mode, unsupported address ranges and
unrecognized instructions go through the ordinary CPU. All paths share the
same interrupt deadlines and elapsed clocks for timed I/O.

The [CoreP4X memory layout](sram.md) reserves 32 KiB of protected internal
SRAM for traces and [dynamically selected blocks](corep4x/tier2.md), and 2 MiB of
PSRAM for linked images. Native trace entry points
are immutable until reboot. Equal programs share space across snapshots and
machines. When the arena is full, new traces fall back to interpretation.
The Linux bench uses one RX mapping per entry.

### Original results for 31 ROM sets before linked regions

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
The V11 models a 68060 through the 68040 engine. In that run the V10 and V11 fit during
polling but need much broader coverage of data-dependent search code. No
physical P4 timings have been collected for this experiment.

### Original firmware check

In esp-emu with the radio off and vintage speed set to fast, Genius played
1.e4 e5 2.d4 exd4, took back the second move and replied to 2.Nf3 with Nc6.
The saved game ended in a draw. The firmware log shows 1.03, 0.94 and 0.84
simulated seconds from each player move to its reply, including application
work. The original interpreter took 7.57, 6.37 and 5.07 seconds. The four
native entries used 1,008 of 2,048 scratchpad bytes. The non-emulator
release image used 15,424,768 of 16,646,144 application bytes. The same game in the
RV32 differential build checked 92,322 native calls over 1,928,631 iterations.

### Linked 68040 code on the development build

The initial 68040 implementation could keep D0–D7 and A0–A7 live across branches,
including calls and returns. It compiles the first 16 KiB of a zero-wait
32 KiB bank when the CPU starts running there. Each even PC has a label.
The emitter links direct branches and checks indirect targets before indexing
the label table. It also batches repeated longword moves and self-branching
DBRA loops up to the cycle deadline. A backward BSR in a ROM polling loop
no longer hides the loop's own back edge from the trace compiler.

Native loads stay inside the bank. Native stores stay in its upper half.
A failed address, alignment or opcode check returns to the interpreter before
the instruction changes guest state. An interpreted write into the translated
half ends the region run. Entry on a later slice compares the full text with
the saved copy. An oversized image or failed installation leaves the usual
traces and interpreter available.

The development firmware and the Linux bench register this backend. The original V10
image took 451,528 bytes in PSRAM, separate from the 32 KiB internal trace
arena. The Linux benchmark keeps its previous 2 KiB trace limit. Both
limits fit the four 52-byte traces observed during the 1.e4 game. Snapshots
share the immutable region. See [memory and protection](sram.md) before
building the development firmware.

[New counts for the same 31 sets](../../../docs/measurements/vintage-rv32/m68k-regions.csv) put 19 sets under
320 M/s in all six windows, up from 18. The table shows millions of RV32
instructions per emulated second. The last column assumes one core
sustaining 320 M/s and takes the slowest window.

| Set | Boot | Poll | 50 ms | 250 ms | 500 ms | 2 s | Estimated minimum |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| feagv10 | 232 | 38 | 236 | 246 | 246 | 242 | 1.30× |
| feagv11 | 468 | 103 | 644 | 645 | 635 | 636 | 0.50× |

On the V10, the two-second cost fell by a factor of 8.6. Polling went from
34 to 38 M/s. The V11 uses the same engine at the substantially higher
68060 clock. Several 68020 and 68030 sets still exceed the budget, including
the V7 and Lyon Tournament. The separate 68000 core does not use this path.

### Initial 68040 game checks

For each opening, play 2.d4, take it back and play 2.Nf3. Measure only
`answer_within`, including the machine's move on the virtual board. The
fast-mode firmware prints the corresponding guest and elapsed times as
`vintage search`. The two games exercise very different amounts of polling
and search. Simulated time in esp-emu and the Linux instruction budget
are both estimates. Neither accounts for actual P4 cache and PSRAM latency.

| Line | Reply | Guest seconds | esp-emu seconds | Simulated speed | Linux RV32 M/s | At 320 M/s |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 1.e4 | e6 | 2.2 | 0.149 | 14.78× | 27.1 | 11.80× |
| 1.e4 e6 2.d4 | d5 | 2.2 | 0.149 | 14.78× | 27.2 | 11.77× |
| 1.e4 e6 2.Nf3 | d5 | 2.2 | 0.149 | 14.78× | 27.2 | 11.77× |
| 1.Na3 | e6 | 7.2 | 4.689 | 1.54× | 261.6 | 1.22× |
| 1.Na3 e6 2.d4 | d5 | 7.2 | 4.808 | 1.50× | 268.3 | 1.19× |
| 1.Na3 e6 2.Nf3 | Nf6 | 8.2 | 5.374 | 1.53× | 263.3 | 1.22× |

The first response to 1.e4 had taken 8.388 simulated seconds before the
backward BSR fix. That opening spends much of its time waiting. Use the
1.Na3 line to assess search. The largest observed cost requires at least
0.671 sustained instructions per cycle at 400 MHz on one dedicated core.
The board emulator ran with the radio off. Both games ended in a draw
after takeback and were saved on the card. No physical board was timed.

The differential build checked 35,568,262 instructions in linked code on
the V10 through the two-second 1.Na3 window, including startup. It also
tested every first opcode word with one synthetic state per word. Of
65,536 cases, 32,274 ran natively. The remainder returned unchanged to
the interpreter. The test does not exhaust operands or addressing modes.

### Linked code on the 68020, 68030 and 68040

[The new campaign](../../../docs/measurements/vintage-rv32/m68k-family.csv) puts **27 of 31 sets** within the
320 M/s budget in every window, up from 19 in [the 68040 run](../../../docs/measurements/vintage-rv32/m68k-regions.csv).
The 31 sets include ROM revisions. Values are millions of RV32 instructions
per guest second. Boot includes any compilation in the measured interval.
The estimates divide 320 M/s by the most expensive of the six windows.

| Set | Boot | Poll | 50 ms | 250 ms | 500 ms | 2 s | Earlier minimum | New minimum |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Lyon Tournament 8 MiB | 258 | 177 | 76 | 100 | 206 | 266 | 0.36× | 1.20× |
| Lyon Tournament 2 MiB | 244 | 78 | 116 | 150 | 193 | 198 | 0.47× | 1.31× |
| Fidelity V7 | 207 | 69 | 141 | 157 | 129 | 103 | 0.41× | 1.55× |
| Fidelity V10 | 270 | 40 | 206 | 210 | 210 | 206 | 1.30× | 1.19× |
| Fidelity V11 | 510 | 105 | 536 | 535 | 529 | 527 | 0.50× | 0.60× |

* On the 68020 and 68040, straight-line blocks share one deadline check
  and charge up to seven instructions. A failed access charges only the
  completed prefix. A backwards pass removes dead register writes before
  linking. Each guard preserves the architectural state. Signed branches,
  immediate arithmetic, indexed jumps, rotates and selected ROM reads now
  stay in native code. The 68020 can also translate up to four hot 4 KiB
  ROM pages. Primary RAM writes remain confined to data.
* On the 68030, machines with a 256 KiB bank at zero can translate
  `$4000..$BFFF`. The first 5 KiB remain reachable from linked code,
  while external entry there uses the existing polling optimizations.
  Compiling short polling loops with frequent exits raised London 8 MiB's
  two-second cost to 500 M/s during tuning. The final gate brings it back
  to 105 M/s. The CPU reuses a text comparison only within an exclusive
  bus borrow with all writes checked.
* Tournament snapshots share the 2 or 8 MiB transposition table. Each
  snapshot retains its own registers and main RAM. Taking back a move
  keeps recent hash entries, as on Fidelity. A fresh start clears the table.
  Copying 8 MiB per snapshot exhausted PSRAM during the Lyon game.
* The V5 uses two 68000 interpreters. On the CoreP4X,
  the engine runs the main CPU on core 1 and starts a worker on core 0
  for the other CPU. They exchange the two port states at the same slice
  boundaries as the serial implementation. The worker catches up through
  the final instruction before applying a reset or publishing the latches.
  Short runs and failed task creation use serial execution. The worker
  joins before snapshotting. The serial two-second window costs 512 M/s.
  Host instruction totals with two spinning threads depend on scheduling,
  so the dual-core measurement uses esp-emu separately from the 31 sets.

The V11 uses the existing 68040 engine at the 72 MHz 68060 model's rate.
Its search still exceeds the budget. The other three misses are
`fdes2325` (polling rose from 780 to 864 M/s, while two-second search
fell from 727 to 100 M/s), `lond32t` and `van32t` (416 and 417 M/s at
50 ms). On the V10, startup costs more. Its full 1.Na3 replies now cost
227, 234 and 226 M/s, giving a minimum of 1.37× during search. The 1.e4
replies cost about 29 M/s each.

The differential harness checked 33,197 native forms across all 65,536
first words, then exercised a grouped deadline, a rejected store into
translated text and a successful data write. With the 250 ms 1.Na3
window it compared 22,238,469 linked instructions on V11, 8,492,692 on
V10, 4,824,475 on V7 and 206,728 on Lyon 8 MiB, including startup.
The two-second checks replayed 99,828,034 instructions on V11,
35,643,207 on V10 and 14,193,524 on V7 without divergence.
The V5 host test compares both CPUs, RAM, hash contents and ports with
the serial run across startup, move input and search.

### Five games on the emulated P4

[Measured guest and simulated seconds](../../../docs/measurements/vintage-rv32/m68k-esp-emu.csv) use esp-emu
1.6.0 with the development firmware, radio off and vintage speed set to
fast. Each game starts with 1.Na3. The second column of replies is the
answer to 2.d4, then 2.Nf3 replaces 2.d4 after takeback. All 15 replies
matched the interpreter. All five games ended in a draw and saved a PGN.
The V5 log also confirmed the second CPU task on core 0.

| Machine | 1.Na3 | 2.d4 | 2.Nf3 |
| --- | ---: | ---: | ---: |
| Lyon Tournament 8 MiB | Nc6 1.38× | e5 1.43× | e5 1.46× |
| Fidelity V7 | e6 3.89× | d5 3.97× | Nf6 3.99× |
| Fidelity V11 | e6 0.73× | Nf6 0.72× | Nf6 0.73× |
| Fidelity V5 | d5 1.15× | e6 1.14× | e6 1.14× |
| Fidelity V10 | e6 1.77× | d5 1.72× | Nf6 1.78× |

The V11 needs about 38% more throughput to sustain 1× on this line in
esp-emu. The V5 has little spare capacity for other tasks. These timings
exclude startup, move input and the UI. Physical P4 testing with cache
misses, PSRAM contention and radio services is still needed.

### Reproduce the 68k runs

Use the toolchain above. The reference build uses the earlier CPU sources
and size optimization with the same timing harness. Use a fresh process for
each set. The CSV's first column lists the sets to run.
With current sources, the after variant reproduces the 68k family
campaign. Use the CPU sources from `2eeece9` for the older results with
the matching bench and build script from that commit.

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
for opening in e4 na3; do
    python3 "$tools/run.py" "$work/build" "$FEMTOCHESS_ROMS" --v10-game "$opening"
done
```

The check build replays each native call and compact RAM run with the
interpreter. It compares PC, D and A registers, SR, clocks and the whole
primary RAM bank. It requires at least one native call. Run directly under
QEMU without the counter plugin. The host unit tests compare bulk loops at
different budgets and try every opcode word on each of the three CPU models.

`cargo xtask test` also runs the checks below on the PC, for every JIT, on an interpreter of these
instructions (`crates/rv32-sim`) that refuses any access outside the guest's memories. With `--full`
it plays a few moves of a real machine for each. QEMU stays the reference for that interpreter, and
measures.

```sh
cargo test --release -p femtochess-retro-cpu -p femtochess-retro --features jit-check --lib -- jit
BENCH_FEATURES=na3,jit-check bash "$tools/build.sh" "$work/build"
for set in gen32 gen32a gen32l berlinp lond32t8 van32t8 feagv7 feagv10 feagv11 lyon32t lyon32t8 port32t; do
    NA3_MS=250 qemu-riscv32 "$work/build/bench" "$set" < "$FEMTOCHESS_ROMS/$set.zip"
done
JIT_OPCODES=1 qemu-riscv32 "$work/build/bench"
for set in feagv7 feagv10 feagv11; do
    NA3_MS=2000 qemu-riscv32 "$work/build/bench" "$set" < "$FEMTOCHESS_ROMS/$set.zip"
done
V10_GAME=e4 qemu-riscv32 "$work/build/bench" feagv10 < "$FEMTOCHESS_ROMS/feagv10.zip"
JIT_GAME=1 qemu-riscv32 "$work/build/bench" gen32 < "$FEMTOCHESS_ROMS/gen32.zip"
python3 tools/esp-emu/run.py --scenario game --no-radio --genius "$FEMTOCHESS_ROMS/gen32.zip" \
    --out "$work/native"
python3 tools/esp-emu/run.py --scenario game --no-radio --feagv10 "$FEMTOCHESS_ROMS/feagv10.zip" \
    --seconds 350 --out "$work/e4"
python3 tools/esp-emu/run.py --scenario game --no-radio --feagv10 "$FEMTOCHESS_ROMS/feagv10.zip" \
    --seconds 350 --na3 --out "$work/na3"
for set in feagv5 feagv7 feagv11 lyon32t8; do
    python3 tools/esp-emu/run.py --scenario game --no-radio --na3 \
        --vintage68k "$FEMTOCHESS_ROMS/$set.zip" --seconds 600 --out "$work/$set"
done
```

## H8/300 linked ROM translator

The [30-set campaign](h8.csv) runs the full first reply to 1.Na3 and 1.g4
with each local ROM. Each pair uses the same RV32 executable, with native
publication disabled for the interpreter run. The counters cover power-on
(including translation), entering the move and waiting for the reply. Each
column measures RV32 instructions per second of guest time. All 60 moves
matched. At the assumed 320 M/s, **30 of 30** sets fit across both games
and all three phases, up from 27. The median reduction in instructions per
guest second during the reply was a factor of 5.46. The highest cost was
201.8 M/s at MM VI power-on.

| Reply to 1.Na3 | Interpreter M/s | H8 JIT M/s | Estimated speed at 320 M/s | esp-emu search speed |
| --- | ---: | ---: | ---: | ---: |
| Diamond II | 430.1 | 161.4 | 1.98× | 2.63× |
| Sapphire II | 422.1 | 154.3 | 2.07× | 2.75× |
| Cougar | 424.0 | 53.2 | 6.02× | 7.61× |
| MM VI | 185.1 | 47.8 | 6.70× | 8.57× |
| GK 2100 | 203.6 | 35.9 | 8.92× | 11.31× |

[Five firmware games on esp-emu](../../../docs/measurements/vintage-rv32/h8-esp-emu.csv) used fast mode, radio
off and the same three-reply scenario as the 68k tests. All 15 replies
matched the host interpreter, including 2.Nf3 after taking back 2.d4.
All five games were saved to the emulated SD card. The speed column uses
the guest and simulated seconds between the start and end of search.
A physical P4 still needs to be timed for cache and PSRAM effects.

### How it runs

The H8 and 68k compilers share the RV32 emitter, linked image format,
checked entry interface and PSRAM publisher. Each guest owns its decode,
register allocation, flags, clocks and interrupt rules. On first use the
H8 compiler translates the immutable mask ROM. It gives each even address
a label, including extension words, and links jumps inside that image.
Snapshots share one image. The five firmware games used 964,828 to
1,056,280 bytes each in PSRAM. The existing 32 KiB internal arena remains
available for 68k traces.

Each instruction checks the event deadline. The compiler handles ROM,
internal RAM, selected plain serial registers, stopped counters and an
optional 32 KiB window into the current external RAM bank. Changing banks
requires a port write that returns to the interpreter. Active timers,
side-effecting I/O, unmapped targets and unsupported operations also return
to the interpreter. Without a publisher or if image publication fails,
the machine continues in the interpreter.

The firmware uses the [protected SRAM configuration](sram.md) for H8
and 68k translation. The earlier build with just those translators
occupied 15,581,232 of 16,646,144 bytes in the application partition.

### Reproduce the H8 runs

Use the toolchain above and point FEMTOCHESS_ROMS to the directory of
local ZIPs. Run from the repository root in Bash.

```sh
tools=tools/vintage/rv32
work=$(mktemp -d)
mapfile -t sets < <(tail -n +2 "$tools/h8.csv" | cut -d, -f1 | sort -u)
BENCH_FEATURES=h8 bash "$tools/build.sh" "$work/build"
for move in b1a3 g2g4; do
    INTERPRET=1 python3 "$tools/run.py" "$work/build" "$FEMTOCHESS_ROMS" \
        "${sets[@]}" --first-move "$move" > "$work/interpret-$move.csv"
    python3 "$tools/run.py" "$work/build" "$FEMTOCHESS_ROMS" \
        "${sets[@]}" --first-move "$move" > "$work/native-$move.csv"
    diff <(cut -d, -f1,5 "$work/interpret-$move.csv") <(cut -d, -f1,5 "$work/native-$move.csv")
done
```

The checking build replays each native call with the interpreter and checks
the internal and mapped external RAM. The 30 games starting with 1.Na3
matched across 1,831,267,314 translated instructions. The synthetic sweep tries every
16-bit first word in three CPU states. 54,987 words executed natively in
at least one state. Additional cases cover timer modes, IRQ deferral,
memory boundaries, invalid jumps and long links. Run without the timing
plugin. Copying external RAM for every call makes the banked sets slower.

```sh
BENCH_FEATURES=h8-check bash "$tools/build.sh" "$work/check"
H8_OPCODES=1 qemu-riscv32 "$work/check/bench"
for set in "${sets[@]}"; do
    FIRST_MOVE=b1a3 qemu-riscv32 "$work/check/bench" "$set" < "$FEMTOCHESS_ROMS/$set.zip"
done
for set in diamond2 sapphire2 cougar mm6 gk2100; do
    python3 tools/esp-emu/run.py --scenario game --no-radio --na3 \
        --vintage "$FEMTOCHESS_ROMS/$set.zip" --seconds 600 --out "$work/$set"
done
```

## AVR8 and 68k campaign

[RV32 measurements](avr-68k.csv) compare the H8 and 68k build at
`253880b` with the combined AVR8, H8 and 68k build. Each row gives the
RV32 instructions per guest second for startup, entering the player's
move, and waiting for the complete reply. Both runs started a fresh game
for each opening. All 796 replies agreed across the 398 sets.

| Single-core budget | All six windows before | All six windows after |
| --- | ---: | ---: |
| 280 M/s | 386 | 392 |
| 300 M/s | 389 | 396 |
| 320 M/s | 391 | 396 |
| 360 M/s | 392 | 396 |

The V5 runs both 68000s serially in those counts. The firmware runs
the second processor on core 0. [Firmware timings](../../../docs/measurements/vintage-rv32/avr-68k-esp-emu.csv)
cover nine games in esp-emu 1.6.0 with radio off and speed set to fast.
The player plays 1.Na3, then 2.d4, takes that move back and plays 2.Nf3.
All 27 replies and guest durations matched the earlier games. All nine
games saved a draw on the simulated card.

| Machine | Slowest search before | Slowest search after |
| --- | ---: | ---: |
| ATM18 Mini Chess | 0.87× | 3.16× |
| CC2-Schachzwerg | 0.87× | 3.16× |
| Berlin Professional London | 0.87× | 4.16× |
| Designer Mach IV | 3.35× | 3.35× |
| Berlin Tournament prototype | 1.24× | 2.52× |
| London Tournament 8 MiB | 1.14× | 2.27× |
| Elite Avant Garde V10 | 1.72× | 1.97× |
| Elite Avant Garde V11 | 0.72× | 0.81× |
| Elite Avant Garde V5 | 1.14× | 1.16× |

The Designer's gain comes before the search. On 1.Na3 its startup cost
fell from 669 to 265 M/s, and input from 615 to 164 M/s. The two Berlin
Professional sets pay about 8 M/s extra at startup to translate the
relocated engine. V11 models a 72 MHz 68060 with the 68040 core. On
1.Na3 it still needs 494 M/s, down from 558 M/s. Its slowest firmware
search took 10.102 simulated seconds for 8.200 guest seconds.
These are simulated timings. Physical P4 cache and PSRAM costs remain
unmeasured.

### Implementation and checks

* The ATmega88 translator links all 4,096 flash words with the shared
  RV32 backend. Snapshots share the immutable mapping. Each entry stops at
  the first instruction boundary reaching the timer event or the slice
  deadline. The interpreter handles I/O, sleep, interrupts and unsupported
  operations. The two 16 MHz programs use 210,184 and 210,500 bytes of
  linked code in PSRAM.
* The 68020 translator supports a 32 KiB code window at offset 0xe4000
  in 1 MiB of RAM. A TRAP polling loop can advance by whole periods
  within a slice if a private trial repeats the entire CPU and RAM state
  without any external access or pending interrupt.
* The 68030 and other family cores reuse a code check while the bus has
  exclusive access to RAM. Writes overlapping code and paths that can
  bypass the write barrier require revalidation. DBEQ, ASR.W and
  ROXR.B have additional native forms.
* The 68040 translator guards A5 on entry and checks A6 within a block.
  Displacements inside a validated data page use RV32 load and store
  immediates. A failed guard returns to the interpreter before the access.
* Both V5 buses stay mapped across slices. The main core alternates
  request epochs locally and still waits for the reply every 64 clocks.
  The host test compares serial and parallel state through boot and play.

The checking builds replay native instructions against the interpreter.
The synthetic sweeps exercised 58,369 AVR8 and 33,277 68k first words
natively. Extra cases check timer deadlines, indirect I/O, stack bounds,
invalid frame pointers, code writes and slice exits. The four AVR8 sets
matched through 424,089,056 translated instructions across both openings.
On 1.Na3, V11 matched through 334,160,422 translated instructions
and Berlin Tournament through 76,581,005.

### Reproduce the campaign

Set `FEMTOCHESS_ROMS` to the local ZIP directory. The CSV lists the
measured sets. The comparison rejects missing sets and changed replies
before writing the combined CSV. It reports the number of sets meeting
each budget on stderr.

```sh
tools=tools/vintage/rv32
work=$(mktemp -d)
mapfile -t sets < <(tail -n +2 "$tools/avr-68k.csv" | cut -d, -f1 | sort -u)
mkdir "$work/base" "$work/before" "$work/after"
git archive 253880b Cargo.toml crates/retro crates/engines crates/m68k |
    tar -C "$work/base" -xf -
BENCH_FEATURES=h8 bash "$tools/build.sh" "$work/before" "$work/base"
BENCH_FEATURES=avr bash "$tools/build.sh" "$work/after"
for variant in before after; do
    for move in b1a3 g2g4; do
        python3 "$tools/run.py" "$work/$variant" "$FEMTOCHESS_ROMS" "${sets[@]}" \
            --first-move "$move" > "$work/$variant/$move.csv"
    done
done
python3 "$tools/compare.py" "$work/before" "$work/after" > "$work/results.csv"
BENCH_FEATURES=avr-check bash "$tools/build.sh" "$work/check"
AVR_OPCODES=1 qemu-riscv32 "$work/check/bench"
JIT_OPCODES=1 qemu-riscv32 "$work/check/bench"
for set in atm18mcc cc2schach avrmax avrmaxg feagv11 berlinpl berl32t8p; do
    FIRST_MOVE=b1a3 qemu-riscv32 "$work/check/bench" "$set" < "$FEMTOCHESS_ROMS/$set.zip"
done
```

AVR8 shares the [protected code storage](sram.md) with the other
translators. Before compression, the JIT image measured 15,667,568 bytes
out of 16,646,144 available. The corresponding interpreter image measured
15,291,248 bytes with memory protection enabled.

```sh
for set in atm18mcc cc2schach berlinpl fdes2325 berl32t8p lond32t8 feagv10 feagv11 feagv5; do
    python3 tools/esp-emu/run.py --scenario game --no-radio --na3 \
        --vintage "$FEMTOCHESS_ROMS/$set.zip" --seconds 600 --out "$work/$set"
done
```

## Elite Avant Garde V11 on the CoreP4X

The [RV32 campaign](v11.csv) uses the same 398 sets and two openings as
the previous run at `86ed1ef`. All 796 replies matched. The V11 still
uses the 68040 model for the 72 MHz 68060. Its clock and search settings
are unchanged.

| V11 phase | Previous M/s | New M/s |
| --- | ---: | ---: |
| Boot | 50.3 | 64.1 |
| Input after 1.Na3 | 343.6 | 215.1 |
| Reply to 1.Na3 | 493.7 | 351.7 |
| Input after 1.g4 | 148.5 | 124.4 |
| Reply to 1.g4 | 32.9 | 34.3 |

The translator spends more time at startup compiling frequently visited
ROM pages. The longest V11 search on this bench now fits a 360 M/s budget.
At that rate 397 sets fit all six windows. At the conservative 320 M/s
budget 396 fit, with V11 and the dual-CPU V5 above the limit.

### Changes to the 68k translator

* The cycle-only 68040 path reserves the clocks of a straight-line block
  before entering it. A failed check refunds the unexecuted suffix. An
  instruction-counting caller retains exact step accounting.
* A guarded A5 frees a register for a data page. A6 has a checked frame
  pointer that is recomputed whenever the guest changes A6. Direct byte
  and word accesses can also use the 1 MiB transposition table. Missing,
  mirrored or misaligned mappings go through the normal bus.
* One result register supplies the zero and sign tests. Bit operations
  preserve the previous sign separately. When a later instruction
  overwrites flags, a side exit can reconstruct them from the earlier
  result. The freed register holds the RAM bound.
* The board keeps the 32 KiB SRAM reservation. The linked V11 engine
  and four ROM pages occupy 1,020,260 bytes of PSRAM in the game scenario.
  The earlier `vintage-jit` image occupied 15,674,400 of 16,646,144
  bytes. See the [protected configuration](sram.md) for current sizes.

### Firmware game

[Full firmware timings](../../../docs/measurements/vintage-rv32/v11-esp-emu.csv) use esp-emu 1.6.0 with radio
disabled. The player starts with 1.Na3, plays 2.d4, takes it back and
plays 2.Nf3. The timings cover the search. Cache and PSRAM latency on
physical hardware remain unmeasured.

| V11 position | Reply | Guest seconds | Simulated seconds | Previous speed | New speed |
| --- | --- | ---: | ---: | ---: | ---: |
| 1.Na3 | e6 | 7.200 | 6.294 | 0.82× | 1.14× |
| 2.d4 | Nf6 | 8.200 | 7.174 | 0.81× | 1.14× |
| 2.Nf3 | Nf6 | 7.200 | 6.275 | 0.82× | 1.15× |

V10's slowest search improved from 1.97× to 2.69×. The shared call
interface now checks the secondary bank length and alignment. The
ATmega88 and H8 controls slowed slightly, with minimum speeds of 3.14×
and 2.58× respectively. The Diamond II reference is from the
[H8 campaign](../../../docs/measurements/vintage-rv32/h8-esp-emu.csv). Other firmware references come from the
[AVR and 68k campaign](../../../docs/measurements/vintage-rv32/avr-68k-esp-emu.csv).

### Reproduction

The 7.5-second run after 1.Na3 matched the interpreter across 345,450,001
translated instructions in 245,641 region calls. The opcode sweep ran
33,277 distinct first words natively. Additional cases exercise all
32 input flag combinations across consecutive bit tests, rejected bank
accesses, frame changes and cycle refunds.

The call interface changed, so build the reference with its own copy
of the harness. Run from the repository root with `FEMTOCHESS_ROMS` set.

```sh
tools=tools/vintage/rv32
work=$(mktemp -d)
mkdir "$work/base"
mapfile -t sets < <(tail -n +2 "$tools/v11.csv" | cut -d, -f1 | sort -u)
git archive 86ed1ef Cargo.toml crates/retro crates/engines crates/m68k tools/vintage/rv32 |
    tar -C "$work/base" -xf -
BENCH_FEATURES=avr bash "$work/base/$tools/build.sh" "$work/before" "$work/base"
BENCH_FEATURES=avr bash "$tools/build.sh" "$work/after"
for variant in before after; do
    for move in b1a3 g2g4; do
        python3 "$tools/run.py" "$work/$variant" "$FEMTOCHESS_ROMS" "${sets[@]}" \
            --first-move "$move" > "$work/$variant/$move.csv"
    done
done
python3 "$tools/compare.py" "$work/before" "$work/after" > "$work/v11.csv"
BENCH_FEATURES=na3,jit-check bash "$tools/build.sh" "$work/check"
JIT_OPCODES=1 qemu-riscv32 "$work/check/bench"
NA3_MS=7500 qemu-riscv32 "$work/check/bench" feagv11 < "$FEMTOCHESS_ROMS/feagv11.zip"
for set in feagv11 feagv10 berl32t8p berlinpl fdes2325 atm18mcc diamond2; do
    python3 tools/esp-emu/run.py --scenario game --no-radio --na3 \
        --vintage "$FEMTOCHESS_ROMS/$set.zip" --seconds 600 --out "$work/$set"
done
```
