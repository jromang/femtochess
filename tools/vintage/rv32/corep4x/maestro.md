# Saitek Maestro on Galileo, 2026-12-21

All twelve Maestro revisions ran from private microSD archives on a
CoreP4X (ESP32-P4 v3.2 at 400 MHz, 128 KiB L2). The A modules ran at
6 MHz, the others at 8 MHz. Maestro D2 shares the Analyst archive and
uses the LCD-free Maestro board. The guest clocks, level E1, host
firmware and OSA synchronization intervals stayed the same throughout.

All 24 searches exceeded 1.20×. The slowest was D++ after 1.Na3,
up from 1.0641× to 1.2353×. The lowest boot and input speeds were
1.6657× and 1.2779× respectively.

## First reply

Each build ran two fresh games per revision in one boot. The baseline
includes all twelve revisions before the CPU and memory changes. Speed is
emulated search time divided by wall time, excluding startup and move
entry. The first column gives the lower of the two [baseline speeds](p4-229-maestro-before.csv).
The last column compares the slower search in each build. The [full
measurements](p4-229-maestro.csv) also include startup and move entry.

| Revision | Baseline minimum | 1.Na3 | 1.g4 | Change in minimum |
|---|---:|---:|---:|---:|
| A1 | 1.2098× | 1.4206× | 1.4159× | +17.0% |
| A2 | 1.2127× | 1.4247× | 1.4186× | +17.0% |
| B1 | 1.0742× | 1.2559× | 1.2517× | +16.5% |
| B2 | 1.0737× | 1.2550× | 1.2508× | +16.5% |
| B3 | 1.0806× | 1.2592× | 1.2570× | +16.3% |
| C1 | 1.0694× | 1.2482× | 1.2449× | +16.4% |
| C2 | 1.0703× | 1.2483× | 1.2459× | +16.4% |
| C3 | 1.0694× | 1.2494× | 1.2462× | +16.5% |
| D1 | 1.0658× | 1.2393× | 1.2394× | +16.3% |
| D2 | 1.0657× | 1.2406× | 1.2404× | +16.4% |
| D+ | 1.0644× | 1.2373× | 1.2461× | +16.2% |
| D++ | 1.0641× | 1.2353× | 1.2441× | +16.1% |

All 24 replies in each build matched the [RV32 reference](../maestro.csv).
Each revision played 1...e5 after 1.Na3 and 1...d5 after 1.g4. All 72
emulated phase durations matched to within one microsecond in each build.
These samples cover two first replies. Other positions and levels may
have different costs.

## Changes

Timer 2 of the HD6303Y runs at the E clock on Galileo. The emulator
calculates the number of ticks after any clock divider. When an instruction
ends before the next match, it adds the ticks in one step.
A counter written above the compare value wraps before the next match.
The regular timer handles each match, output transition and serial clock
edge. A test checks all 256 initial counter values with five compare values
and all four clock sources against individual ticks. The HD6303Y checks
interrupts, standby and interrupt inhibition using a single flag byte.

Both interpreters keep uncommon memory accesses out of the inlined ROM
fetch. The R65C02 keeps its registers local to a slice and commits them
when the module synchronizes. Its fixed 8 KiB RAM and the optional two
4 KiB banks have separate allocations.

Across the 24 searches the final build used 10.6% to 11.4% fewer RV32
instructions than the baseline in QEMU. An early timer change increased
the cost of Chess 3008 searches because it made a call per instruction
on divided clocks. Applying the divider before the match check removed
that regression. Both replies and all three guest durations also matched
on Analyst D2, Brute Force, Galileo, Leonardo, Renaissance, Turbo 16K
and Chess 3008 for both openings.

## Reproduction

From the repository root with the [RV32 tools](../README.md) installed,
generate the references using the local combined sets.

```sh
export FEMTOCHESS_BENCH_SETS="osa_maestroa osa_maestroa2 osa_maestrob1 osa_maestrob2 osa_maestrob3 osa_maestroc1 osa_maestroc2 osa_maestroc3 osa_maestro osa_maestrod2 osa_maestrodp osa_maestrodpp"
export FEMTOCHESS_BENCH_OPENINGS="b1a3 g2g4"
BENCH_FEATURES=arm bash tools/vintage/rv32/build.sh target/maestro-rv32
python3 tools/vintage/rv32/run.py target/maestro-rv32 rom \
  $FEMTOCHESS_BENCH_SETS --references > target/maestro.csv
```

With those environment variables still set, follow the [board build
and capture instructions](README.md) using the default configuration.
Decode each complete boot separately.

```sh
python3 tools/vintage/rv32/board.py --sets "$FEMTOCHESS_BENCH_SETS" \
  --out target/maestro-board target/maestro-boot.log
```
