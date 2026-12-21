# Saitek Analyst on CoreP4X, 2026-12-21

All eight revisions use an 8 MHz R65C02 module with
16 KiB RAM. The Analyst maps an HD44780 LCD controller at $3800–$3FFF.
The emulator models the controller internally and reads moves from the
host board. Analyst B has its own U2 chip. Versions C1 through D++ share
their programs with the corresponding Maestro modules. The existing
D2 machine ID and archive name remain unchanged.

Analyst B uses the Renaissance host (`renaissa.zip`, OSA 1.5). With Galileo
it answered as Black, but pressing Play at level E1 left the LCD showing
the time control. No first move appeared within 70 emulated seconds.
Renaissance played both sides at all nine menu levels. The other seven
revisions use Galileo (`galileo.zip`, OSA 1.4).

## Physical measurements

Search speed ranged from 1.2359× to 1.3735×. All 16 searches exceeded
1.20×. The lowest startup and move entry speeds were 1.6618× and
1.2999× respectively.

The CoreP4X (ESP32-P4 v3.2 at 400 MHz, 128 KiB L2) ran the diagnostic in
one boot. Each game started from the initial position at level E1. Search
speed divides elapsed guest time by wall time from the end of move entry
until the reply. The [phase timings](p4-229-analyst.csv) also include
startup and move entry.

| Revision | Machine | Installed archive | 1.Na3 | 1.g4 |
|---|---|---|---:|---:|
| B | `osa_analystb` | `osa_analystb.zip` | 1.3735× | 1.3647× |
| C1 | `osa_analystc1` | `osa_maestroc1.zip` | 1.2479× | 1.2436× |
| C2 | `osa_analystc2` | `osa_maestroc2.zip` | 1.2471× | 1.2448× |
| C3 | `osa_analystc3` | `osa_maestroc3.zip` | 1.2473× | 1.2442× |
| D1 | `osa_analystd1` | `osa_maestro.zip` | 1.2376× | 1.2387× |
| D2 | `osa_analyst` | `osa_analyst.zip` | 1.2394× | 1.2392× |
| D+ | `osa_analystdp` | `osa_maestrodp.zip` | 1.2359× | 1.2439× |
| D++ | `osa_analystdpp` | `osa_maestrodpp.zip` | 1.2360× | 1.2428× |

All 16 replies matched the [RV32 reference](../analyst.csv). Each revision
played 1...e5 after 1.Na3 and 1...d5 after 1.g4. All 48 guest durations
matched within one microsecond. These speeds cover two opening positions
at one level. Separate host tests exercise all nine levels, castling,
the three compatible OSA hosts and snapshot replay.

## Reproduction

From the repository root, install the [RV32 tools](../README.md) and
use the combined sets listed above in `rom/`. Keep the machine IDs in
the filter even when the archive belongs to another model.

```sh
export FEMTOCHESS_BENCH_SETS="osa_analystb osa_analystc1 osa_analystc2 osa_analystc3 osa_analystd1 osa_analyst osa_analystdp osa_analystdpp"
export FEMTOCHESS_BENCH_OPENINGS="b1a3 g2g4"
BENCH_FEATURES=arm bash tools/vintage/rv32/build.sh target/analyst-rv32
python3 tools/vintage/rv32/run.py target/analyst-rv32 rom \
  $FEMTOCHESS_BENCH_SETS --references > target/analyst.csv
```

With those environment variables still set, follow the [board build
and capture instructions](README.md) and decode the complete boot.

```sh
python3 tools/vintage/rv32/board.py --sets "$FEMTOCHESS_BENCH_SETS" \
  --out target/analyst-board target/analyst-boot.log
python3 -m unittest discover -s tools/vintage/rv32
```
