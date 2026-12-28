# Cartridges, tapes and ARM images

The installer identifies individual files by their content. Select all the source
files together so the installer can assemble each set under `engines/retro/`.
The [manifest](../../catalogue/roms.toml) gives the sizes and hashes. A ZIP
called `chess.zip` can belong to several different systems.

## What runs

FemtoChess runs the program on its emulated processor and presents the game on
the usual chessboard. The drivers supply the parts of the host that the program
uses during play. They do not render the original television picture or menus.

| System | Sets | Interface to the program |
|---|---|---|
| Philips Videopac C7010 | `c7010` | Both ROMs are required. The Z80 core runs the NSC800 code. The driver exchanges keys and display codes through the two latches. |
| SABA Channel F | `schach` | The F8 starts at the cartridge entry point. The driver operates the controller and reads the board in cartridge RAM. |
| Commodore VIC-20 | `vicsarg2` | Sargon II reads moves through KERNAL GETIN. Use the 8 KiB cartridge. |
| Atari 800 | `a8chess`, `a8comp` | The two 6502 programs use different joystick, keyboard and console switch interfaces. |
| Mattel Aquarius | `aqchess` | Supply both the 8 KiB S2 system ROM (`aq_s2.u2`) and the 16 KiB cartridge (`chess.bin`). The firmware scans the keyboard. |
| ZX81, 1 KiB | `zx1k`, `zx1ks` | The driver writes the position into the display file and calls the tape's search routine for either colour. This skips the preset opening. The programs have limited support for special moves. |
| ZX81, 16 KiB | `supchess`, `supchesss` | The driver calls Super Chess through the same machine-code entry points as its BASIC front end. |
| ZX81, 16 KiB | `zxchess1`, `zxchess2`, `zxchess2i`, `zxchess2im` | The Artic programs read individual characters through the ZX81 keyboard routines. |
| ZX81, 16 KiB | `zxchess`, `zxchessmg`, `zxchessmgo`, `zxchesstx`, `zxchessty` | Use the game tape, side A where supplied. The driver's print routine updates the display file for the program's loading test. BASIC then passes moves in a nine-character string. |

The ZX81 drivers accept the TZX files in the manifest. They start at the
program's machine-code entry points and need no separate ZX81 system ROM.

## Applied Concepts Great Game Machine

Morphy and Sandy each accept one optional module. With Gruenfeld
(`gruen`, `gruens`), a silence of six emulated seconds triggers a return to the
main program. With Capablanca (`capa`, `capaa`, `capas`), the driver changes
modules before entering a player's move when eight or fewer pieces remain.
These are automatic choices made by the driver. On the original machine the
player decided when to exchange cartridges. The exchange retains the game in RAM.

## Tasc ChessMachine

Select the ARM image files together with the DR monitor, `DR.BIN`. An existing
`chessm31.zip` supplies the monitor. The installer can also extract it from the
[supported ChessMachine disk](chessmachine.md). The twenty additional images
use the same host interface. The PC opening book and DOS program are outside
the emulation.

## Verification

The [reference games](../../crates/retro/tests/it/golden.tsv) exercise both
colours at the first offered level. The cartridge tests cover both GGM hosts.
The advertised move times for the home computers are estimates for the game
clock. Longer searches and special moves need separate checks.
The [CoreP4X timings](rv32/corep4x/additions369.md) separate boot, input
and search for each program.
