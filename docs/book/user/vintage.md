# Vintage opponents

## Play a DOS program

Import your original ZIP file with the installer or copy it to `engines/retro/` on
the microSD card. You can play either colour on your electronic board. FemtoChess
runs the program and handles its keyboard or mouse input. You do not need a DOS
installation. You can choose a search depth for RexChess and MChess Pro 8.
MChess Pro 8 uses its opening book at the default level and switches it off
at fixed depths. Other programs start with a fixed setting. A pawn can
promote only to a queen when you enter a move.

For the slower DOS programs, the first start saves a snapshot on the microSD
card in `engines/retro/snapshots/`. Later starts load it just before the first
move. Keep the original ZIP on the card. You can delete the snapshots to
reclaim space. FemtoChess recreates them as needed, and the programs still
work if the card is read-only.

On the CoreP4X, some 32-bit programs use the memory normally available to the
tutor. Opening statistics are still available. Configure a remote computer for
hints and move evaluations during those games. See the
[supported programs and settings](https://github.com/jromang/femtochess/blob/main/tools/vintage/dos.md).

## Try the machine's keys

During your turn in a local game, open **… → Machine panel** on the device or **Play →
Machine panel** in a paired browser. The Primo, Beluga, Supremo and Super Nova show four
segmented digits. The Diablo and Scorpio show two lines of text. Other machines keep
their guided controls.

The clock pauses. The panel runs a separate copy of the machine at the current position.
Hold a key to keep pressing it, or use **More keys** to reach the next group. **Level**
opens the machine's own level selection. The numbered shortcuts follow the machine's
level squares from a1 to a8, then b1 to b8 and so on. The speed label shows the guided
game setting. The sound key changes the machine's sound setting on the copy.

Both screens show the same display. Only one key can be down. An interrupted press
expires after four seconds. Reset requires confirmation and only affects the copy.
Closing the browser leaves the panel open on the device. Select **Guided play** to
discard the copy, including level changes, and return to the game. If pieces have
moved, follow the board corrections before playing on.

## Find a program

The [public catalogue](https://jromang.github.io/femtochess/vintage/) lists each opponent and its
versions. Select your firmware version to see the programs in the stable installer.
**In development** marks programs available on `main` ahead of a release. Turochamp (1948)
and MicroChess (1976) are built in. The others use **your own ROMs**.

The [development manifest](https://github.com/jromang/femtochess/blob/main/tools/installer/roms.json)
lists the supported sets, including [optional cartridges](https://github.com/jromang/femtochess/blob/main/tools/vintage/modules.md).
Use **All cartridges** in the catalogue to select a ZIP file and see which machines accept it.
Open a profile to check the archive name, file sizes and checksums for that version.
In *New game → Vintage*, tap the module button below the level to cycle through
compatible cartridges installed on the card or play with an empty slot.
The MM IV and MM V still use their HG 440 and HG 550 automatically when available.

For **Tasc ChessMachine DR**, select your original 1.44 MB version 3.1 floppy
image (`chessm31.img`) or its ZIP in the installer or in *Vintage → Import*
on FemtoChess Web. The browser extracts the two ARM programs into `chessm31.zip`.
The King 2.2 runs without DOS or the PC opening book. Levels 1–4 select a
fixed search depth, starting at level 3.

Each of the four Tasc R30 archives also enables its R40 version. The same program
runs at 30 MHz with 512 KiB on the R30 and at 40 MHz with 1 MiB on the R40.
The Saitek Maestro and Analyst modules share seven archives. For revisions
C1–C3, D1, D+ and D++, install the Maestro archive. For D2, install the
Analyst archive. Each enables both modules in the picker.

The [Tasc Final ChessCard](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/chesscard.md) uses just the
32 KiB program on the card. The installer recognises versions 1.0, 1.5, 2.0 and
3.6 in PC and Commodore 64 archives. Each offers fixed depths of 1–4 plies.

For the [Novag Star Sapphire V1.01](https://github.com/jromang/femtochess/blob/main/tools/vintage/h8s.md#star-sapphire-touchscreen),
install `ssapphire.zip`. FemtoChess runs the H8S program and models the
touchscreen controller. Only the main flash image is needed.

For the [Fidelity Elite Avant Garde 2265](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/elite2265.md),
install `feagv4b.zip` for the V2 (128 KiB) or `feagv4a.zip` for the V3 (512 KiB).
Each also enables the corresponding 1 MiB version.

For the [Fidelity Elite Avant Garde 2325](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/elite2325.md),
`feagv7b.zip` enables the V6 at 20 and 25 MHz alongside the 1 MiB V7.
Install `feagv7a.zip` or `feagv7c.zip` for the two V7 programs that
offer both 20 and 28 MHz.

For the [Elite Avant Garde V9](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/elitev9.md),
use `feagv7.zip`, `feagv7a.zip`, `feagv7b.zip` or `feagv7c.zip` for
revisions 1 through 4 respectively. Each also enables the 68030 at
32 MHz and the accelerated 40 MHz setting.

The [Mephisto Genius 68030](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/genius66.md)
offers 33 and 66 MHz profiles for each program. Install `gen32.zip`
for v4.01, `gen32a.zip` for v4.00 or `gen32l.zip` for London.
Each archive enables both clock speeds.

The [Mephisto 32 Bit modules](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/modular24.md)
have eight 24 MHz versions. Each needs its own modified program.
The two Almeria editions from CB-Emu and MessChess can both be called
`alm32_oc.zip`. Select both in the installer. It checks the contents and
creates `alm32_oc.zip` and `alm32_oc_alt.zip` respectively.
The three Portorose revisions use `port32_oc.zip`, `port32a_oc.zip`
and `port32b_oc.zip`. For Lyon, Vancouver and London install
`lyon32_oc.zip`, `van32_oc.zip` and `lond32_oc.zip` respectively.

Almeria also comes in 16-bit versions 0.13 (`alm16`) and 0.121 (`alm16a`)
and a 32-bit version 0.12 (`alm32`). To prevent a `VECT ERROR` during
search, FemtoChess reserves space on the emulated stack as version 0.13
does. This adjustment affects only the in-memory copy of version 0.121
and the three 32-bit programs. Your files stay intact.

The Milton Bradley Grand Master, Fidelity Phantom and Chesster Phantom,
and Excalibur Mirage play at their power-on level. Their motors take time
to find the starting position and carry each piece. Promotions are limited
to queens. For the Novag Chess Teacher, open
[Puzzle collections](web-study.md#puzzle-collections-and-sessions) in the web interface.

The [Mephisto Berlin 68000](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/berlin24.md)
has three 24 MHz profiles. For v0.03 and v0.02, install the modified
programs `berl16_oc.zip` and `berl16a_oc.zip` respectively. The London
program `berl16l.zip` enables both clock speeds.

The [Fidelity Chess Challenger 1](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/cc1.md)
has two versions. The original (`cc1.zip`) numbers files and labels
ranks with letters. The modified ROM (`cc1x.zip`) uses standard chess
coordinates on its display.

The [Conic Computer Chess 7012](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/conic.md)
accepts the original program (`cncchess2.zip`) and the modified CB-Emu
version (`cncchess2x.zip`) as separate opponents.

The [Saitek Corona II and Turbo King II](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/saitek-dpp.md)
also have modified D++ versions in CB-Emu. Install `coronax.zip` or
`tkingx.zip` to select them alongside the original programs.

The [Mephisto Milano and Nigel Short](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/milano.md)
families include CB-Emu's accelerated versions. Each needs its own archive
(`milano10.zip`, `milanoa10.zip`, `nshort10.zip` or `nshort20.zip`).

The [Conchess Plymate Amsterdam](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/conchess.md)
profiles use separate ROMs for 4, 5.5 and 8 MHz. The A2/8 profile follows
CB-Emu's `concams8` configuration.

A card opens the picker: *Recent* (the last
machines and the starred ones), *Strength* (− and + around an Elo, the nearest machines first)
and *Maker*; one row per program, its versions a level down. − and + choose the level, shown with
its pace on the original machine ("Level 3 · 30 s a move"), and the clocks follow that pace, as
on the machine. `--engine` with a MAME set (`mm5`, `supercon`, `fexcelp`…) starts with it.

- **The machines**: Mephisto (Hegener + Glaser: the first Mephistos, MM I to MM V, B&P, Rebel,
  Mondial, Polgar, Academy, Milano, Monte Carlo, Europa, Lang's Amsterdam to London on the
  modular boards, Berlin, Genius and the tournament machines), Fidelity (Chess Challenger 1 to
  10, both Mini Sensory versions, Advanced Chess and Book Openings on the Z8,
  Sensory 6 and 8 to 12, Champion, Prestige, Elite, Excellence, Par Excellence, Designer, Elegance,
  Excel 68000, Elite Avant Garde up to the V11, Chesster), Novag (Super Sensor IV,
  Constellations, Super Expert and Forte, Savant, Primo, VIP, Diablo, Scorpio, the Robot
  Adversary), SciSys and Saitek (Boris Master's Delta-1, Chess Traveler, Mark V and VI, Super
  System, Superstar, Turbostar, Leonardo, Galileo, Renaissance, Stratos, Turbo King, Simultano,
  Corona), CXG and Newcrest (Sphinx, Galaxy, Dominator, Commander, Chess 2001), Applied
  Concepts' Boris and Prodigy, AVE's ARB with Sargon 2.5 to 4.0, Conchess, Conic's 7012 and
  [7013 Korchnoi](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/korchnoi.md) (level 1 with a simulated controller), the GDR's
  Chess-Master, SC 2, both SLC 1 programs and the [LC 80 and Poly-Computer 880](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/u880.md),
  the Soviet Elektronika IM-01 to IM-05 and Debut-M, Elektor's AVR-Max,
  and more. The [manifest](https://github.com/jromang/femtochess/blob/main/catalogue/machines.toml)
  lists them all, with each one's maker, author, year and Elo (Randy's catalogue for PicoChess).
- **Your ROMs**: MAME's sets in `engines/retro/` on the card. The web installer and
  `cargo run -p femtochess-tools --bin femtochess-roms -- FILE|FOLDER|URL [--sd DIR]` put them
  there from whatever you have (a set, a collection, zips within zips); only the files FemtoChess
  knows are kept, each checked by its SHA-256 ([`tools/installer/roms.json`](https://github.com/jromang/femtochess/blob/main/tools/installer/roms.json)).
  For Sensor Chess, import the base ROM with the Strong Play, Classical Style Super Strong or
  Hyper Modern Super Strong cartridge. The SC6 and Challenger Advanced Chess cartridges each
  work on their own. Importing the Turbo 16K and Conquistador ROMs also installs the 8 MHz
  Companion III and Team-Mate respectively. One CXG Sphinx Royal chip supplies the Royal,
  Supra and Granada sets. The Sphinx Junior needs its own ROM. For the [Saitek OSA
  modules](https://github.com/jromang/femtochess/blob/main/tools/vintage/README.md#saitek-osa), import Galileo together with Maestro A through D++,
  Analyst C through D++, Brute Force or either [Kasparov SPARC](https://github.com/jromang/femtochess/blob/main/tools/vintage/sparclite.md)
  revision (512A or 518).
  For Analyst B, import Renaissance (`renaissa.zip`) together with the module.
  To respect copyright, the project provides only identification data for these ROMs.
  Neither the repository nor the installer includes the ROM images.
- **ROM checks at startup**. The first run verifies the chips in each ZIP by SHA-256 and
  saves a small menu index in `engines/retro/femtochess.idx`. Later starts reuse a result
  while the set name, ZIP size, modification time and expected chip hashes still match.
  A machine always checks its ROMs again when you select it. If you replace a ZIP while
  preserving its size and timestamp, delete the index to force a fresh scan. The index
  contains no ROM data and is safe to remove.

Names and brands (Mephisto, Fidelity, Novag, Saitek, SciSys, CXG and the others) belong to their
owners; FemtoChess is not affiliated with them.
