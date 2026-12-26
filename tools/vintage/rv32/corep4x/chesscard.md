# Tasc The Final ChessCard on CoreP4X

## Programs and installation

The [historical account of the card](https://schaakcomputers.nl/computerschaak/Tasc/Tasc.pdf)
credits Mark Derksen. The [ISA](https://github.com/mamedev/mame/blob/e26608f19f9c8bf268453f40ec58982c82cb5cdc/src/devices/bus/isa/finalchs.cpp)
and [Commodore 64](https://github.com/mamedev/mame/blob/e26608f19f9c8bf268453f40ec58982c82cb5cdc/src/devices/bus/c64/fcc.cpp)
drivers in MAME describe the same card CPU, a G65SC02 running at 5 MHz,
with 8 KiB of RAM and 32 KiB of program ROM.

The installer identifies the card program by its digest. Import the original
archive with the installer, or put each single-image ZIP in
`engines/retro/` on the SD card. The English and German C64 archives
contain identical card programs for each revision. The host software and
the disk images are unnecessary.

| Program | File in `isa_finalchs.zip` | C64 archives | SD archive and opening results |
|---|---|---|---|
| 1.0 (1989) | `fcc_v10.bin` | `fcce0910`, `fccg0910` | `fcc10.zip` · [moves](../fcc10-openings.csv) |
| 1.5 (1990) | `fcc_v15.bin` | `fcce1315`, `fccg1315` | `fcc15.zip` · [moves](../fcc15-openings.csv) |
| 2.0 (1989) | `fcc_v20.bin` | `fcce0920`, `fccg0920` | `fcc20.zip` · [moves](../fcc20-openings.csv) |
| 3.6 (1990) | `fcc_v36.bin` | `fcce1336`, `fccg1336` | `fcc36.zip` · [moves](../fcc36-openings.csv) |

## Host interface

The [driver](../../../../crates/retro/src/machines/tasc/chesscard.rs) takes the place of
the host. It operates through the two byte latches at `$7F00–$7FFF`.
Each write by the host raises NMI. The host waits for a new card write
before sending another byte. Versions 1.5 and 3.6 alternate bit 7 on
replies. Earlier programs use all eight data bits.

The following sequences were checked with the four programs. Bytes
are hexadecimal unless specified otherwise.

| Operation | Host bytes | Result |
|---|---|---|
| Start | `01 00 80` | Enter the engine at `$8000` |
| Configure and reset | `13 40`, then `0C` | New game with pondering disabled |
| Enter move | `0A to from` | Message 08, nonzero status on acceptance |
| Search on 1.0 and 2.0 | `10 00 depth 02`, then `0D` | Fixed depth |
| Search on 1.5 and 3.6 | `0D 00 00 80 depth 00 00` | Fixed depth |
| Poll | `FE` | Low six bits identify the pending message |

Send the message number, then the payload indices in descending order.
Index zero acknowledges the message. Message 06 gives an interim line.
For the final move (07), index 03 gives the destination, 02 the source
and 01 the status. The driver accepts only a legal move in the current
position.

Squares use a ten-wide mailbox with a1 at decimal 22 and h8 at 99.
Castling uses the king's destination. On 1.0 and 2.0, a rook promotion
sets bit 7 of the destination, a bishop sets it on the source, and a
knight sets both. On 1.5 and 3.6 the destination rank shifts one, two
or three squares toward the centre respectively. A queen needs no change.

The Vintage menu offers depths 1 through 4 in plies. Actual thinking time
depends on the position. The driver uses the card's fixed-depth mode.
Timed host play, the PC and C64 user interfaces and persistent card RAM
are outside this implementation.

## CoreP4X measurements, 2026-12-22

For each program, the physical CoreP4X ran twenty fresh games at depth 3,
one per legal first move. All 80 [board replies](p4-229-chesscard.csv)
matched the [RV32 references](../chesscard.csv) and the native host.
Guest durations agreed to within one microsecond in all 240 phases.

Each ratio divides emulated time at 5 MHz by wall time for that phase.
The second column identifies the opening with the lowest search ratio.
The measurements cover first replies only. A complete game can have a
different mix of instructions.

| Program | Slowest first move | Min search | Median search | Max search | Min boot | Min input |
|---|---|---:|---:|---:|---:|---:|
| 1.0 | b2b4 | 2.705× | 2.725× | 2.736× | 2.685× | 2.422× |
| 1.5 | e2e4 | 2.706× | 2.720× | 2.726× | 2.701× | 2.386× |
| 2.0 | g1h3 | 2.704× | 2.719× | 2.724× | 2.749× | 2.429× |
| 3.6 | f2f3 | 2.742× | 2.751× | 2.761× | 2.693× | 2.269× |

## Checking the results

On the host, two fresh instances played each other at every depth for
up to 100 plies per game. We stopped at game end or on the third occurrence
of a position. All 1,498 plies were legal. The table shows the number of
plies played and any early finish. These runs check continued play and
do not estimate playing strength.

| Program | Depth 1 | Depth 2 | Depth 3 | Depth 4 |
|---|---:|---:|---:|---:|
| 1.0 | 100 | 96 (mate) | 100 | 94 (repetition) |
| 1.5 | 100 | 100 | 100 | 100 |
| 2.0 | 100 | 36 (repetition) | 100 | 100 |
| 3.6 | 100 | 72 (mate) | 100 | 100 |

With your own ZIPs in `rom/`, run these checks from the repository root.

```sh
export FEMTOCHESS_ROMS="$PWD/rom"
cargo test -p femtochess-retro --lib --test machines -- chesscard
cargo test -p femtochess-app --lib -- final_chesscard_menu_levels
BENCH_FEATURES=arm bash tools/vintage/rv32/build.sh target/card-rv32
python3 tools/vintage/rv32/run.py target/card-rv32 rom fcc20 fcc36 fcc10 fcc15 \
  --references --openings 'b1a3 g2g4 e2e4 d2d4 g2g3 a2a4 g1h3 c2c3 h2h3 h2h4 a2a3 b2b3 d2d3 e2e3 f2f3 b2b4 c2c4 f2f4 b1c3 g1f3'
for set in fcc20 fcc36 fcc10 fcc15
do
  ARM_GAME=1 qemu-riscv32 target/card-rv32/bench "$set" < "rom/$set.zip"
done
python3 -B -m unittest discover -s tools/vintage/rv32
```

The RV32 build enables the existing game test with the `arm` feature.
It plays 1.Na3, tests 2.d4, then takes it back and plays 2.Nf3.
All four programs answered both continuations.
