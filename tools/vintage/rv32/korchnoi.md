# Conic Computer Chess 7013 (Korchnoi)

This 1981 machine uses a 2 MHz 6502A with 1 KiB of RAM and two 4 KiB
program ROMs. The [MAME driver](https://github.com/mamedev/mame/blob/acc0aff72e78447cbdf8127002b0ba54e7608148/src/mame/chess/conic_cchess3.cpp)
documents the clock, memory map and missing internal ROM of the OKI
MSM5840H-41RS controller.

The installer takes both 6502 images from the user's archive and writes
`cncchess3.zip`. The unmodified 6502 program chooses every move.
Femtochess models the controller's requests and acknowledgements from
the transactions expected by that program. This supports level 1, which
can finish a search on its own. The OKI instruction stream, keypad,
LEDs, sound and timed levels remain unverified.

## Controller interface

The 6502 accesses the controller at $1000. An interrupt delivers a
four-bit value, active low. The CPU pulses a byte on the port, clears
it and reads back. A transfer exchanges two bits at a time on D7 and D6.
The model allows 500 CPU cycles between transfers for the interrupt
handler to return. Actual controller latency is unknown.

Command 3 describes the player's move. It sends up to four squares in
a1 to h8 order, the side and level, and a terminator. A capture repeats
the destination. En passant visits the captured pawn before the empty
destination. Castling supplies both rook squares. Command 12 sends the
initial board to start as White. Each returned report contains 82
nibbles, including the board, status and move. The engine acknowledges
the whole report and checks the final move against the legal moves.
Only queen promotion is supported.

With the two images installed, run the tests for both colours, takeback,
stop and timeout, castling and en passant from the repository root.

```sh
FEMTOCHESS_ROMS="$PWD/rom" cargo test --release -p femtochess-retro --test korchnoi
```

## CoreP4X measurements

The [RV32 reference](korchnoi.csv) covers all 20 legal first moves.
The [board data](../../../docs/measurements/vintage-rv32/corep4x/p4-229-korchnoi.csv) cover four of them at
level 1 in Fast mode on three separate boots. Each game starts fresh
after archive loading. Speed is emulated 6502 time divided by wall time.
Search includes receiving the move. These speeds apply to the model
above. The missing controller prevents an exact comparison with the
original machine's elapsed time.

The first three columns of figures give medians across 12 games.
All 12 replies matched RV32 and all 36 phase durations agreed to
within one microsecond. Every measured phase exceeded 1.20×.

| Program | Boot | Input | Search | Slowest search |
|---|---:|---:|---:|---:|
| Conic 7013 | 6.753× | 7.093× | 6.557× | 6.464× |

## Reproduction

The 2026-12-21 diagnostic build used ESP-IDF 6.1.1 and a CoreP4X
with an ESP32-P4 revision 3.2 at 400 MHz. The application was 11,031,952
bytes (SHA-256 `f1e47f6a794458f81756950cec44b9f79ce605c6acef404ba28180bff071c630`).

Build the [RV32 benchmark](README.md) with `BENCH_FEATURES=arm` and
use `run.measure_phases` with `openings.PHASES` and `FIRST_MOVE` set
to each move in `openings.MOVES`. The RV32 reply phase is called
`search` in the board data. Follow the [board instructions](corep4x/README.md#reproduction)
with these environment variables set before compilation.

```sh
export FEMTOCHESS_BENCH_SETS="cncchess3"
export FEMTOCHESS_BENCH_OPENINGS="b1a3 g2g4 h2h3 c2c3"
```

Keep the three complete USB logs private. Check the replies, phase
durations and performance counters from the repository root with

```sh
python3 tools/vintage/rv32/cache_trials.py --korchnoi --out "$OUT/korchnoi.csv" \
  "$OUT"/boot-{1,2,3}.log
```
