# ChessMachine, cartridges and tapes on the CoreP4X

Tests for [#369](https://github.com/jromang/femtochess/issues/369) on
28 December 2026, based on `b52b4c72`. A physical CoreP4X v3.2 at 400 MHz
with 256 KiB of L2 ran the release benchmark in Fast mode. The diagnostic
build received each ZIP over USB and checked it before timing.

## What the numbers measure

The [initial run](p4-369-before.csv) used automatic page discovery on the
20 new ChessMachine images. The [second run](p4-369-after.csv) used the
[ARM profiles](../../chessmachine.md#compiling-the-first-search) and the
corrected GGM exchange. Each run started after a reset.

Each of the 39 new programs and the controls (`chessm31`, `morphy`, `sandy`)
answered 1.Na3 and 1.g4 in separate games at the power-on level. In a third
game each played six replies without a reset. White used the
[reference player](../../../../crates/retro/tests/it/support/keyed.rs).
ChessMachine searched at depth three. The other programs used their own
power-on settings.

In the CSV, `start` identifies an independent opening and a number gives
Black's turn in continuous play. Times are in microseconds. The ratio for
each phase divides emulated time by elapsed time on the P4. The 1.2×
target applies to search, from the end of move entry to the reply.
`go_us` times the full opening call, including startup, move entry and
diagnostic overhead. Blank fields denote phases outside that trial.

## Results

All 366 replies in the second run matched an independent run of the
interpreter on the PC. The emulated durations matched to the reported
microsecond in every phase. This includes 312 searches on the new
programs, 30 with GGM modules and 24 on the three controls.

| Family | Searches | Slowest search |
|---|---:|---:|
| ChessMachine, 20 additional images | 160 | 1.736× |
| Philips C7010 | 8 | 5.354× |
| VIC-20 Sargon II | 8 | 9.889× |
| Atari 800, both cartridges | 16 | 7.177× |
| Channel F Schach | 8 | 24.649× |
| Aquarius Chess | 8 | 6.902× |
| ZX81, 13 tapes | 104 | 7.084× |
| GGM, five modules on each host | 30 | 6.591× |
| Controls | 24 | 4.240× |

The two diagnostic application images occupied 14,471,008 and 14,471,600
bytes. Both reported minima of 109 KiB of free internal RAM and 75 KiB
of free DMA-capable memory. Free PSRAM reached 16,152 KiB in the first
run and 16,118 KiB in the second.

## ChessMachine

The same ARM images played the same moves in both runs. Preparing the
translation once at startup reduced the time to the first reply in all
40 independent openings.

| Metric across the 20 new images | Initial | Profiled |
|---|---:|---:|
| Median startup, 40 openings | 96.5 ms | 279.1 ms |
| Median search, 40 openings | 558.9 ms | 83.0 ms |
| Median full call, 40 openings | 802.8 ms | 480.9 ms |
| Slowest search, 40 openings | 0.416× | 3.397× |
| Slowest search, 120 replies in continuous play | 0.457× | 1.736× |
| Searches below 1.2× | 61 | 0 |

The slowest profiled search was Rebel 0.20 (`cmmrisc0`) after 4.Nc3.
It took 347.3 ms for 603.1 ms of emulated time. These measurements cover
the positions and levels tested. They do not predict the worst case for
other positions or concurrent use of the tutor.

## GGM cartridges

Each host used all five modules in separate games with White playing
1.e4, 2.a3 and 3.h3. The first run lost both Morphy replies after
1.e4 c5 2.a3 with Gruenfeld and Gruenfeld-S. The two missing replies
and the two following turns account for four absent rows. The saved
position already contains White's last move. Leaving COLOUR alone after
the exchange lets Morphy finish its reply.

For Capablanca the initial run left the main program in place throughout.
In the second run the test harness forced the exchange before White's
second move so the last two replies exercised the endgame program.
Those replies can differ between runs. Normal play switches at eight
pieces or fewer. The test checks the exchange and subsequent search
without playing down to that material threshold.

## Console and home computer cartridges

The [eight-cartridge run](p4-369-consoles.csv) on 28 December 2026 used
the same board, Fast mode and opening protocol, based on `cc3665b8`.
The 64 replies matched the PC run move for move. The emulated durations
of each phase agreed to within one microsecond. Search took 43.5 seconds
on the P4 for 324.2 emulated seconds, an aggregate 7.45×. The slowest
individual search ran at 5.76× on the MSX after 5.Qf3.

| Set | Minimum speed | Median speed | Longest search on the P4 |
|---|---:|---:|---:|
| `spechess` | 7.25× | 7.64× | 0.696 s |
| `m5chess` | 7.62× | 8.11× | 0.509 s |
| `msxchess` | 5.76× | 5.79× | 1.091 s |
| `segachss` | 6.20× | 6.23× | 0.815 s |
| `comchess` | 8.16× | 8.28× | 0.710 s |
| `videochs` | 7.80× | 7.85× | 1.195 s |
| `videochse` | 7.81× | 7.84× | 1.316 s |
| `videochse1` | 7.81× | 7.83× | 1.324 s |

These are eight samples per set at the default level. The input phase
includes joystick travel and waiting for Sega Chess to finish announcing
the previous move. Search includes the cartridge's own work until the
driver can identify a legal reply. The two independent openings also
report the complete request time in `go_us`.

The diagnostic image grew from 14,471,600 bytes in the GGM run to
14,604,912 bytes with the new drivers and catalogue. These images include
the USB benchmark harness and different lists of sets.
