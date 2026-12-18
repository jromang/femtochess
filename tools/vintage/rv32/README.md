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
and uses the firmware's size optimization and fat LTO. The P4 uses RV32IMAFC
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
