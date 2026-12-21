# Saitek Kasparov SPARC

Import the Galileo OSA 1.4 host ROM (32 KiB) and four 64 KiB EPROMs
per revision. The installer builds `osa_sparc.zip` for revision 518
and `osa_sparc512a.zip` for 512A. Both appear under Kasparov SPARC.
The module reads U5, U4, U3 and U2 as the four bytes
of each big-endian word. The menu offers nine levels. The separate host
API also works with Leonardo and Renaissance.

The [Fujitsu SPARClite User’s Manual](https://ftpmirror.your.org/pub/misc/bitsavers/components/fujitsu/sparc/1993_Fujitsu_SPARClite_Users_Manual.pdf)
describes the integer unit. The [MAME board driver](https://github.com/mamedev/mame/blob/acc0aff72e78447cbdf8127002b0ba54e7608148/src/devices/bus/saitek_osa/sparc.cpp)
documents the module wiring and chip order.

## Scope and timing

The interpreter implements the MB86930 integer instructions, register
windows, delayed transfers, traps and control registers used by both revisions.
The host runs its own HD6303Y program. The parallel bus connects its data,
strobe, acknowledgement and interrupt pins to the module. Both processors
run up to each host access.

The supported configuration is 20 MHz with 1 MiB DRAM. The 4 MiB expansion
remains untested. Instruction timings approximate the costs
of memory accesses. An OSA read costs 11 clocks and a write costs 12,
calibrated against the three host handshakes. Shorter transfers could
stall Renaissance during identification. Cache misses, DRAM timing and
the on-chip timers are not fully modelled.

Takeback saves both CPU states and the bus. Snapshots share unchanged
512-byte pages of the first 256 KiB of DRAM. The upper 768 KiB hold the
transposition table and can retain more recent search entries.

## RV32 translation

The compiler uses the shared RV32 backend. It verifies the 52 KiB program
at `0x01010000` against the ROM at offset `0x28000`. A store to that range
returns to the interpreter and invalidates the check for that snapshot.
The interpreter also handles untranslated operations and deadlines
between a branch and its delay slot. The JIT links calls and branches,
rotates register windows, checks the range of global data addresses and
skips complete iterations of recognized polling loops while the host
pins are stable. The original P4 run published 708,728 bytes of code in PSRAM.

The [RV32 measurements](rv32/sparclite.csv) count host instructions per
guest second for both processors together. The final rows use the same
OSA timing for both builds. Earlier rows show development stages before
the Renaissance timing adjustment.

| First move | Reply | Interpreter M/s | JIT M/s | Reduction factor |
| --- | --- | ---: | ---: | ---: |
| 1.Na3 | e5 | 1,536.2 | 329.1 | 4.67× |
| 1.g4 | d5 | 1,400.8 | 262.0 | 5.35× |

Differential replay compares CPU state, remaining clocks, written words
and OSA pins after each native call. The two opening runs checked
347,662,273 and 286,469,694 guest instructions. A separate game with
takeback checked 557,557,562, including a repeat of the first opening.
All three runs matched the interpreter.

## Firmware game

[esp-emu 1.6.0 measurements](rv32/sparclite-esp-emu.csv) use fast mode
with radio off. Each row measures search only. The reported speed is
guest time divided by time on the emulated P4. Boot and move entry are
excluded. See the [physical CoreP4X tests](rv32/corep4x/sparc.md) for
both revisions at level E1. Longer searches remain unmeasured.

| Played | Reply | Guest seconds | P4 seconds | Speed |
| --- | --- | ---: | ---: | ---: |
| 1.Na3 | e5 | 10.00 | 8.074 | 1.24× |
| 2.d4 | Bxa3 | 8.25 | 6.868 | 1.20× |
| 2.Nf3 after takeback | e4 | 4.00 | 3.510 | 1.14× |

The firmware saved `1. Na3 e5 2. Nf3 e4 1/2-1/2` to the emulated card.
The [OSA tests](README.md#saitek-osa) also cover play with either colour,
castling, en passant, four promotion choices and snapshot replay.

## Reproduction

Use the [RV32 bench prerequisites](rv32/README.md) and set
`FEMTOCHESS_ROMS` to the installed sets. The `avr` bench enables the older
translators and leaves SPARClite interpreted. Run from the repository root.

```sh
work=$(mktemp -d)
for features in avr sparc; do
    BENCH_FEATURES="$features" bash tools/vintage/rv32/build.sh "$work/$features"
    for move in b1a3 g2g4; do
        python3 tools/vintage/rv32/run.py "$work/$features" "$FEMTOCHESS_ROMS" \
            osa_sparc osa_sparc512a --first-move "$move"
    done
done
BENCH_FEATURES=sparc-check bash tools/vintage/rv32/build.sh "$work/check"
for move in b1a3 g2g4; do
    FIRST_MOVE="$move" qemu-riscv32 "$work/check/bench" osa_sparc \
        < "$FEMTOCHESS_ROMS/osa_sparc.zip"
done
SPARC_GAME=1 qemu-riscv32 "$work/check/bench" osa_sparc \
    < "$FEMTOCHESS_ROMS/osa_sparc.zip"
python3 tools/esp-emu/run.py --scenario game --na3 \
    --vintage "$FEMTOCHESS_ROMS/osa_sparc.zip" --no-radio --seconds 600 \
    --out "$work/firmware"
```
