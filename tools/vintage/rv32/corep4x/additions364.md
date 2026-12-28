# Eight vintage opponents and the Novag Chess Teacher

Tests for [#364](https://github.com/jromang/femtochess/issues/364), based on
`7f9b5a3f`. The catalogues identify 496 archives by the contents of 798 distinct
chips. The Chess Teacher image is checked separately in the browser.

## Initial comparison on the CoreP4X, 27 December 2026

Each opening started with a fresh engine at the power-on level. The board
ran the release benchmark with 256 KiB of L2. The test harness received
the archives over USB before starting the timer. No ROM was linked into
the firmware. Each ratio divides the machine's time by elapsed time from
the end of move entry to the reply. The capture files separate boot,
input and search, including the time spent moving the pieces.

The [first build](p4-364-before.csv) used the Portorose translation
profile. The [second build](p4-364-after.csv) included Almeria's earlier
search routines in the compiled region and returned from the stack
adjustment to the RAM copy. The two builds gave the same 20 replies.
All 16 opening replies from the new profiles matched the independent
[RV32 run in QEMU](../additions364.csv). For each reply the guest time in
each phase agreed to within one microsecond.

| Set | 1.Na3 before | 1.Na3 after | 1.g4 before | 1.g4 after |
|---|---:|---:|---:|---:|
| `alm16a` | 1.762× | 1.770× | 2.135× | 2.092× |
| `alm32` | 1.603× | 4.391× | 2.094× | 5.135× |
| `alm32_oc` | 0.839× | 2.509× | 1.944× | 3.327× |
| `alm32_oc_alt` | 0.835× | 2.502× | 1.943× | 3.320× |
| `grandmas` | 7.218× | 7.258× | 7.412× | 7.453× |
| `fphantom` | 2.336× | 2.314× | 2.237× | 2.211× |
| `cphantom` | 2.517× | 2.504× | 2.776× | 2.774× |
| `emirage` | 10.434× | 10.421× | 10.447× | 10.467× |
| `alm16` (control) | 1.760× | 1.766× | 2.135× | 2.092× |
| `port32` (control) | 4.087× | 4.094× | 4.445× | 4.444× |

The slowest startup among the eight new opponents in the second build
was 1.60× and the slowest move entry was 2.15×.
Both runs reported a minimum of 109 KiB of free internal RAM, including
75 KiB available for DMA. The minimum free PSRAM was 18,210 KiB in the
first run and 18,184 KiB in the second. The two diagnostic application
images were 13,765,376 and 13,765,888 bytes. The two openings give no
lower bound for other positions or for play with a tutor.

The standard release build, without the benchmark harness, grew from
13,659,056 bytes at `7f9b5a3f` to 13,699,552 bytes with the new profiles
and training flow. The increase was 40,496 bytes (0.30%). The application
partition has 2,946,592 bytes left.

## Final build and continuous play

The final build guards writes to the whole 32 KiB of translated code.
Almeria's 68020 search starts at `0xe3000`, so the guard needs eight
4 KiB pages. The [bank test](../../../../crates/retro-cpu/src/jit68k/region/check/banks.rs)
checks writes at both ends of each region. The catalogue uses this build's
opening times for the eight new opponents.

For these eight opponents the [final opening run](p4-364-repeat.csv)
matched all 16 RV32 replies. The CSV files also contain the separate
[ChessMachine measurements](../../chessmachine.md#corep4x-results).
The slowest startup was 1.60×, move entry 2.19× and search 1.76×.
The board then played [one continuous game per set](p4-364-games.csv).
The four motorised machines answered Nf3, g3, Bg2, O-O and d3 at their
power-on levels.
The four Almeria programs played Black at BLITZ 01 against the deterministic
player from the golden games for 16 plies apiece. All 52 replies were legal.
The aggregate divides total machine search time by total wall search time.

| Set | Replies | Slowest reply | Aggregate |
|---|---:|---:|---:|
| `alm16a` | 8 | 1.736× | 1.746× |
| `alm32` | 8 | 3.976× | 4.268× |
| `alm32_oc` | 8 | 2.351× | 2.496× |
| `alm32_oc_alt` | 8 | 2.444× | 2.542× |
| `grandmas` | 5 | 7.043× | 7.324× |
| `fphantom` | 5 | 2.831× | 3.238× |
| `cphantom` | 5 | 2.809× | 3.009× |
| `emirage` | 5 | 10.972× | 11.322× |

The longer run kept at least 109 KiB of internal RAM free, of which
75 KiB were available for DMA. Free PSRAM dipped to 5,295 KiB. These
are the low-water marks reported between machines with the tutor off.

The simulator replay used the application's `web_fixture` in practice
mode with an empty virtual card for each opponent. Chromium imported
each player's ZIP through the Vintage page and started a game as White
at the same level. For every row of the game log the virtual board sent
the player's move, waited for the computer's reply and placed the pieces
according to the recorded CoreP4X reply. The simulator accepted all 52
positions and advanced the game after each one.

## What the machines do

The Grand Master, Phantom, Chesster Phantom and Mirage move pieces with an
electromagnet. Each axis reports its encoder phases as the motor turns. The
Mirage uses the rising edge of an active-low interrupt pin. The Fidelities
also have a brake. The opponent accepts a reply when the magnet has released
its load, both axes have stopped and the resulting board agrees with a legal
move for two successive observations. This rules out stops on the way to
the capture tray. The player enters a castle by pressing both the king's and
the rook's squares. The machines play at the power-on level and promote to
queens. The picker shows a nominal 10 seconds per move for Mirage and 30
for the other three. This clock resets each turn and the ROM decides when
to move. A jam times out after at most 120 seconds of machine time.

Almeria uses IRQ3 at 600 Hz on the 68000 and 750 Hz on the 68020, matching
the crystal dividers in MAME's `hegenerglaser/modular.cpp` at `e26608f1`.
The 24.576 MHz editions double the 68020 interrupt rate to 1500 Hz. The
[module tests](../../../../crates/retro/tests/it/modular.rs) check elapsed
time on the LCD as well as level selection and play.

At BLITZ 01 the original 32-bit program could display `VECT ERROR` and stop
answering. Both early programs use eight bytes below the saved stack pointer
in a search routine. An interrupt can overwrite them. Version 0.13 reserves
the space explicitly. The loader applies that same adjustment in memory to
0.121 and the three 32-bit versions after checking the entry instructions and
unused space. The 68020 returns to the program's copy in RAM. The original
archives, the 0.13 program and the interrupt schedule stay intact.

The two modified Almeria archives can have identical file names. The installer
uses the chip digests to separate the CB-Emu and MessChess versions. Each
has its own [recorded games](../../../../crates/retro/tests/it/golden.tsv).

## Chess Teacher

The Novag's table starts at offset `0x5f30`. Of 220 diagrams, seven lack a
move to enter. The browser retains the original numbers on the other 213
and ends each line at the last decision by the player. Twelve lines also
contain a final automatic reply. Replaying all the playable lines in the web
session code checked 372 decisions. Chromium against the simulator loaded
the zipped ROM, selected the collection and scored the first solution, Rd8#.

## Tasc ChessMachine 3.1 disk

The separate 1.44 MB FAT12 disk image `chessm31.img` contains a PC installer.
Its README identifies Johan de Koning's **The King 2.2**. It lists SR cards
with 128 or 512 KiB, DR with 1 MiB and the external EC on the parallel port.
The installer groups `CHESS.GRP` and `RISC.GRP` both have an `MDS1` header.
The disk was outside the scope of these CoreP4X measurements.

The [Mephisto RISC](../../../../crates/retro/src/machines/mephisto/polgar/risc.rs)
already has an ARM2 and a four-wire link. Its G65SC02 front panel downloads
its own engine. The four boot PROMs shared with `mrisc2` do not supply the
PC program. The [ChessMachine DR host](../../chessmachine.md) loads the
two ARM programs from the disk and exchanges moves in shared memory.
