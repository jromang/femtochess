# PC DOS chess programs

The [DOS chess collection](https://www.chess.lumn.eu/dos-echecs/confort.html)
contains 97 PC programs supported by FemtoChess. Copy the original
ZIPs to `engines/retro/` on the SD card, or import them with the installer.
The [manifest](../../catalogue/roms.toml) identifies the files by content.

For Virtua Chess 1.04 use the collection's DOSBox-X starting position.
Run `python3 tools/vintage/virtua.py /path/to/vchess.sav /path/to/CD vchess.zip`
with the directory containing `VCHESS.XXX` and `VARIANTE.ECO`. The importer
checks the edition, extracts only the required application pages and
sets the empty transposition table to 768 KiB. It leaves the CD files
and save intact. Install the resulting ZIP as above.

| Archive | Program | Level |
|---|---|---|
| `bftc.zip` | Bobby Fischer Teaches Chess | BFTC Trainer, playing module |
| `bluebush.zip` | Bluebush Chess 1.30 | Novice |
| `cyrus.zip` | Cyrus 3D Chess | Level 1, books on |
| `diep140.zip` | Diep 1.40 | Permanent Brain off, M after 10 s |
| `gandalf21.zip` | Gandalf 2.1 | Supplied settings and games database, Space after 6 s |
| `kstalker.zip` | KnightStalker (Fritz 1) | Space after 5 s |
| `mephadv.zip` | Mephisto Advantage | Two seconds per move |
| `mirage174.zip` | Mirage 17.40 | Three minutes for 40 moves, Ctrl-X after 7 s |
| `patzer.zip` | Patzer 2.99zp | Two seconds per move |
| `spoc.zip` | SPOC the Chess Master | Level 1, colour display, printer off |
| `vchess.zip` | Virtua Chess 1.04 | DOSBox-X starting position |
| `ccs.zip` | Complete Chess System | Default |
| `centaur3.zip` | Centaur 3.0 | Level 1 |
| `chess88.zip` | Chess88 2.0 | Look-ahead level 1 |
| `colossus.zip` | Colossus X | EGA version, background search off |
| `comet.zip` | Comet B62 | Depth 2, pondering off |
| `cstal.zip` | Chess System Tal | Standard CHESS.EXE, supplied settings |
| `diogenes501.zip` | Diogenes 5.01 | Default |
| `fritz2.zip` | Fritz 2 | /X, space to end a long search |
| `edchess202.zip`, `edchess230.zip`, `edchess3.zip` | EdChess 2.02, 2.30 and 3.XX | Five seconds on average, Think Ahead off, library on |
| `fritz3.zip` | Fritz 3 | /X, default search |
| `genius1.zip` | Chess Genius 1 | Default |
| `genius2.zip` | Chess Genius 2 | Default |
| `genius3.zip` | Chess Genius 3 | Default |
| `genius4.zip` | Chess Genius 4 | Default |
| `genius5.zip` | Chess Genius 5 | Default |
| `gideon.zip` | Gideon 1.0 | Default, F2 to end a long search |
| `hiarcs1.zip` | HIARCS 1 | Instant |
| `hiarcs2.zip` | HIARCS 2.1 | Instant |
| `hiarcs3.zip` | HIARCS 3 | Instant |
| `hiarcs4.zip` | HIARCS 4.0 | Instant |
| `hiarcs6.zip` | HIARCS 6 | Instant |
| `hiarcs71.zip` | HIARCS 7.1 | Instant |
| `isichess25.zip` | IsiChess 2.5 | Default, without the optional OpenBook |
| `kallisto2.zip` | Kallisto II | N startup option |
| `kchess12.zip`, `kchess15.zip`, `kchess20.zip`, `kchess22.zip` | K-Chess 1.20, 1.50, 2.0 and 2.2 | One second per move, Think ahead off, no book |
| `mchess171.zip` | MChess 1.71 | Level 1 |
| `mcp4.zip` | MChess Pro 4 | Default, M to end a long search |
| `mcp5.zip` | MChess Pro 5 | Default, M to end a long search |
| `mcp6.zip` | MChess Pro 6 | Supplied settings and opening book |
| `mcp7.zip` | MChess Pro 7 | Installed edition with MCP71.EXE |
| `mcp8.zip` | MChess Pro 8 | Installed edition, 5 s/move or fixed depth |
| `chessfiz14.zip`, `chessfiz16.zip` | ChessFiz 0.14 and 0.16 | Two plies, opening books off |
| `mychess.zip` | MyChess 1.2 | IBM PC high-resolution version, skill 1 |
| `nova100.zip`, `nova111.zip`, `nova112.zip` | Nova Chess 1.00, 1.11 and 1.12 | Two plies, sound off |
| `now100.zip` | NOW 0.100 | Two plies, opening book off |
| `nero53.zip` | Nero 5.3 | Default |
| `nimzo35.zip` | Nimzo 3.5 | Default |
| `phil1360.zip`, `phil1420.zip`, `phil1502.zip` | Philidor B1360, B1420 and B1502 | Blitz, one second per move, thinking on the opponent’s time and sound off |
| `power53.zip` | PowerChess 5.3 | Ten seconds per move, opening books on |
| `power60.zip` | PowerChess 6.0 | Beginners, opening books on |
| `psion213.zip` | Psion Chess 2.13 | Default |
| `rebel7.zip` | Rebel 7 | Two seconds per move, requires the MVS book |
| `rebel8.zip` | Rebel 8 | Two seconds per move, without the optional MVS book |
| `rebel9.zip` | Rebel 9 | Two seconds per move, without the optional MVS book |
| `rebel10.zip` | Rebel 10 | Two seconds per move, MVS book switched off in the Books menu |
| `decade3.zip` | Rebel Decade 3.0 | Two seconds per move, without the MVS book |
| `century12.zip` | Rebel Century 1.2 | Two seconds per move, without the MVS book |
| `rebel12.zip` | Rebel 12 | Two seconds per move, without the optional MVS book |
| `quest31.zip` | Quest 3.1 | One second on average, pondering and opening book off |
| `rex230.zip` | RexChess 2.30 | Fixed depth, 1 to 4 plies |
| `battle.zip` | Battle Chess | Level 1, 2D board |
| `battle4000.zip` | Battle Chess 4000 | Strong, 5 seconds on average, pondering off |
| `kgambit.zip` | Kasparov’s Gambit | Supplied settings and opening book |
| `cm3000.zip` | The Chessmaster 3000 (1.0.5) | Fixed time, 5 s/move |
| `cm2000.zip` | The Chessmaster 2000 | Level 1, 60 moves in 5 min |
| `cc2175.zip` | Chess Champion 2175 (1.06) | Tournament, 00:20 |
| `gmchess.zip` | Grandmaster Chess | 15 min/game |
| `cp2150.zip` | Chess Player 2150 | Average, background search off |
| `cm2100.zip` | The Fidelity Chessmaster 2100 | 5 s |
| `sargon3.zip` | Sargon III | Level 1, background search off |
| `sargon4.zip` | Sargon 4 | 5 s |
| `sargon5.zip` | Sargon V | Default |
| `siberian106.zip`, `siberian201.zip`, `siberian215.zip` | Siberian Chess 1.06, 2.01 and 2.15 | 60 moves in 5 minutes, Easy mode, random play off, Space after 5 s |
| `socrates95.zip` | Socrates Aegon 95 | Alt-M to end a long search |
| `tascbase.zip` | TascBase with The King 2.55 | Default |
| `tiger10.zip` | Chess Tiger 10 | Five-minute game |
| `wappler.zip` | Wappler 1.24a | German edition, Escape after 2 s |
| `wcc87.zip` | World Class Chess | Default skill, opening book on |
| `wchess105.zip` | WChess 1.05 | 1 MiB hash table |
| `ychess108.zip`, `ychess109.zip`, `ychess110.zip` | YChess 1.08, 1.09 and 1.10 | Three plies, Easy mode, random play and opening book off |
| `zarkov304.zip` | Zarkov 3.04 | As set in the supplied ZARKOV.CFG |
| `zeus31.zip` | Zeus 3.1 | Default |

All programs can play either colour. Underpromotion by the player is
unsupported. The electronic chessboard and FemtoChess screen handle play.
There is no DOS desktop or PC video display.
RexChess and MChess Pro 8 offer a choice of depths. The other drivers each use a single
startup setting. For programs without an explicit time control, the menu
uses a nominal ten seconds per move, or one second for HIARCS Instant.
The guest still controls its search time.

For Bobby Fischer Teaches Chess, use BFTCE.EXE and BFTCF.EXE together.
The catalogue entry plays a game against the trainer. The lessons and
videos belong to the desktop application. Keep the original COM launchers
with SPOC and Cyrus. Cyrus also needs the TSK files, book and overlays.
For Gandalf use the supplied LASTPOS from the distribution. A saved
position from another game has a different checksum.

EdChess needs EDCHESS.EXE and EDCHESS.LIB from the same release.
Keep EDCHESS.DOC with the two text editions. The graphical preview
identifies itself as 3.XX and needs PIECE.BGI. Its title screen
prohibits distribution. Use a private copy.

Philidor needs CHESS.COM, B1DAT.ROM, the eight .BN books and all .OLY
overlays from the same edition. Use a private copy. The manual prohibits
redistribution. The [FreeDOS notes](dos-candidates.md#philidor-b1360-b1420-and-b1502)
give the menu sequence.

MChess Pro 6 and 7 need the matching PRBOOK directory. For version 7,
keep the installed M_CHESS7.PRO with MCP71.EXE. The driver uses the date
from C.BAT inside the virtual PC. The device clock stays unchanged.

MChess Pro 8 uses the installed DOS files in the original ZIP, including
the opening book and six three-piece endgame files. No CD image is needed
for this edition. The driver reproduces the launcher's calendar inside the
guest. The default level keeps the supplied opening book. Selecting two
or four plies switches off the program and user books through the DOS menus.

The [DOS reference PCs](pcbench/README.md) run the same two openings on
three emulated Intel processors. See the [86Box results](pcbench/results.csv)
for response times and the [FemtoChess replies](rv32/dos-openings.csv)
for independent checks of the drivers.

## What runs on the P4

The [PC](../../crates/retro-cpu/src/i86/pc.rs) relocates MZ executables in
640 KiB of conventional memory. Sargon III uses a flat COM image loaded
at offset 100h in the program segment. Its clock callback relies on the
BIOS timer interrupt to save AX and DS. Seven programs run on the V20
interpreter. The others use the [386 core](../../crates/retro-cpu/src/i86/pc/wide.rs).
RexChess selects a CGA adapter to match its two graphics files.
On the CoreP4X, its [RV32 translator](rv32/i386.md) compiles frequently
executed code and the interpreter handles the rest.
The virtual clock runs at 8 MHz. The 386 charges eight
ticks per instruction or string iteration. A second on the guest's clock
can take several seconds on the board, especially during startup.
The PC supplies just the BIOS and DOS services
these versions use, with read access limited to files of the verified set.
Logs are discarded. No external computer or DOS installation is required.

Battle Chess 4000 and Kasparov’s Gambit use a banked VESA display and
[expanded memory](../../crates/retro-cpu/src/i86/pc/ems.rs). They share a
1.5 MiB EMS configuration. The emulator allocates backing pages as the
guest writes them. The card reader streams large files into the verified
set so the ZIP and its 12 MB graphics file need not coexist in RAM.
Battle Chess 4000 uses the supplied launcher’s three returns, then selects
Strong and Average. The driver uses Move now when a search exceeds five
guest seconds. Gambit uses the DOS mouse callback to drag pieces and the
W and F commands to start as White.

Programs that hook the keyboard interrupt receive key presses and releases
on port 60h. Complete Chess System uses Alt-S to switch sides and reads
algebraic moves. Its driver follows the figurine notation in the live
score and waits for the opening book window to release the keyboard.
Chess Player 2150 uses the English resources, the 2D EGA pieces and
Alt-M to swap sides. Its driver reads the board after the search and
display loops return to the keyboard prompt.
Psion loads its own overlays using byte reads through DOS file
control blocks. Centaur keeps independent handles for its overlays and book.

MChess 1.71 starts the resident helper from its archive before loading the main
program into a second DOS memory block. MChess Pro 8 inspects DOS memory
allocation headers and uses the processor's single-step interrupt during
start-up. Its driver reads the display board at a keyboard poll because the
engine continues to explore variations during the player's turn.
Tiger uses DOS EXEC to relocate its
overlays. Comet, Nimzo, Socrates, TascBase, WChess and Zeus use a loader for
two-object LE images. Chess System Tal uses four LE objects, including
a 16-bit data segment. Its driver clicks the board via the DOS mouse
handler and checks both coordinates and ply number in the move list.
The Paris, Black and White executables have different layouts. The
profile recognises only the standard executable used in the PC trials.
Gideon and Rebel use X-32VM. These loaders run the
32-bit program directly and provide the subset of extender services used
by the supported versions. The x87 subset uses binary64 arithmetic.
Guest RAM ranges up to 12 MiB. Snapshots share identical pages and reuse
one contiguous allocation for execution. The driver keeps the last six
plies in memory, or three for Zeus. An earlier takeback can take longer
because the program must play through the moves again from its initial
position.

On the CoreP4X, the programs marked i386 need the memory
normally used for local analysis by Gaia and Maia. The tutor can still
report opening statistics from the tree. Move evaluations and hints need
a configured remote computer during these games. The desktop simulator
can run the local analysis engines alongside these programs.

The [driver](../../crates/retro/src/machines/dos.rs) enters moves through
the guest keyboard or mouse and checks the board against legal replies.
Each program has its own memory layout and input loop. Reading the board
during search can mistake a variation for a reply.

## DOS boot snapshots

The application verifies the archive on each load. For slow starts it also
looks for `engines/retro/snapshots/<set>.bin` on the card. On a miss it
runs the normal start-up sequence and saves the state before setting the
level or making a move. A fresh game in the same engine already reuses that
state in memory. The disk cache helps when reopening a program or powering
the board back on.

The [boot references](../../crates/retro/src/machines/dos/cache.rs) fix the
expanded size and SHA-256 digest for each supported image. The digest covers
the format version, set, catalogue file hashes and expanded guest state.
The loader checks it before decoding registers, memory pages and open file
cursors. It remounts the verified files and starts with an empty JIT cache.
Keep snapshots private with the original programs. They contain guest code.

When changing boot behaviour or the image format, update the affected
references from a verified cold boot and run the ignored `boot_images` test.
It cancels a second cold boot and compares the replies to 1.e4. Check for
`boot cache hit` on the P4 as well. A legal reply alone can hide a cache miss.

### CoreP4X timings with the boot cache

One pair per set on the same board with the 386 JIT and a 20 MHz SPI
microSD card. The benchmark supplied the archive over USB and used the
real card for the snapshots. Timing starts **after ZIP verification**.
Cold includes replacing an incompatible image. Warm uses a new engine
and reads the LZ4 snapshot. Reply times include boot, input and search
after 1.e4. Both runs reached the same guest clock and played the same move.

| Set | Bytes on card | Cold boot (s) | Warm boot (s) | Cold reply (s) | Warm reply (s) | Reply |
|---|---:|---:|---:|---:|---:|---|
| `rebel12` | 709,395 | 11.39 | 0.64 | 12.98 | 3.03 | `d7d5` |
| `comet` | 253,374 | 4.06 | 0.27 | 4.29 | 0.82 | `e7e5` |
| `rebel10` | 536,459 | 16.99 | 0.49 | 17.89 | 2.12 | `e7e6` |
| `centaur3` | 186,855 | 9.25 | 0.22 | 10.25 | 1.23 | `e7e6` |
| `battle4000` | 265,966 | 17.78 | 0.36 | 22.44 | 5.26 | `b7b6` |
| `zarkov304` | 232,139 | 14.31 | 0.24 | 16.41 | 2.35 | `e7e5` |
| `century12` | 532,793 | 12.61 | 0.49 | 14.34 | 2.89 | `c7c5` |
| `rebel9` | 416,797 | 12.63 | 0.40 | 13.45 | 1.85 | `e7e5` |
| `rebel7` | 357,218 | 12.16 | 0.35 | 14.99 | 3.70 | `c7c5` |
| `mephadv` | 212,705 | 12.10 | 0.24 | 15.62 | 4.15 | `e7e5` |
| `rebel8` | 379,201 | 10.68 | 0.37 | 13.32 | 3.56 | `e7e5` |
| `decade3` | 507,570 | 9.96 | 0.47 | 11.12 | 2.23 | `d7d5` |
| `tiger10` | 180,542 | 7.36 | 0.22 | 9.17 | 2.34 | `e7e5` |
| `nimzo35` | 592,976 | 7.21 | 0.51 | 8.30 | 2.02 | `e7e5` |
| `tascbase` | 471,517 | 7.57 | 0.42 | 10.21 | 3.58 | `d7d5` |
| `zeus31` | 270,596 | 6.63 | 0.30 | 7.59 | 1.62 | `e7e5` |

Across the 16 sets the median boot took 11.035 s cold and 0.365 s warm.
Median time through the first reply went from 13.15 s to 2.35 s.
Compressing the shared pages in 64 KiB blocks reduced storage from
14,517,385 to 6,106,103 bytes and median warm boot from 0.559 s to 0.365 s.

## First reply on the CoreP4X with the interpreters

The board diagnostic received each archive over USB into RAM. It started
a fresh game for each of `1.e4` and `1.Na3`. All 42 replies matched the
[firmware test cases](../esp-emu/harness/vintage.py). The times below
include DOS startup, entering the move and search. They exclude archive
transfer and extraction. They measure the engine alone, without the UI.

| Program | After 1.e4 | After 1.Na3 |
|---|---:|---:|
| Psion Chess 2.13 | 1.0 s | 1.9 s |
| Comet B62 | 32.5 s | 34.0 s |
| Nimzo 3.5 | 38.9 s | 37.6 s |
| Chess Tiger 10 | 45.3 s | 73.9 s |
| Zeus 3.1 | 63.4 s | 63.4 s |
| Rebel 12 | 151.4 s | 154.3 s |

Rebel spent about 133 seconds starting up in each game. Its two-second
level uses the DOS timer. It does not impose a two-second wall-clock limit.

## PC reference for driver development

The [Confort page](https://www.chess.lumn.eu/dos-echecs/confort.html) contains
the program-specific keyboard and mouse sequences and recognises positions
from DOSBox video. The firmware observes board data in guest RAM.

The [driver investigations](dos-candidates.md) include a GNU Chess 3.1
reference game, the Quest board layout and outstanding loader checks.

For comparison on a workstation, install QEMU (`qemu-system-i386`), mtools
and Python 3. Extract `FD14LITE.img` from the
[FreeDOS 1.4 LiteUSB archive](https://www.ibiblio.org/pub/micro/pc-stuff/freedos/files/distributions/1.4/).
Use only a trusted boot image and program archive.

```sh
python3 tools/vintage/dos_reference.py FD14LITE.img rom/psion213.zip
```

The script copies the boot image, installs the files at the root of C,
and runs the DOS commands from the archive's DOSBox configuration inside
the guest. Closing QEMU discards the copy. With `--headless`, use the QEMU
monitor to send keys and save screenshots to an absolute path, then `quit`.
Starting an archive here does not establish firmware compatibility.

## Checking a driver

With the original ZIPs directly in `$FEMTOCHESS_ROMS`, run the `dos::` ignored
integration tests in `femtochess-retro`. They play both colours for 40 plies
or until the end of the game, and exercise takebacks and castling.
To compare selected golden games use, for example,
`FEMTOCHESS_SET=comet,rebel12 cargo test -p femtochess-retro --test it -- golden::games_ --ignored`.
The [firmware harness](../esp-emu/) accepts
`--scenario game --no-radio --vintage PATH/TO/SET.zip` and optionally
`--na3` for the alternative opening. It uses a virtual board and SD card.
