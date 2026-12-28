FemtoChess desktop simulator

Extract the ZIP, then open FemtoChess.exe on Windows or FemtoChess.app on Mac.
The packages have no publisher signature or Apple notarization. Your system
may warn you or prevent launch. Check the source of the download.

To open a CoreP4X on your private network, enable Settings > FemtoChess Web
on the device, then choose "Open my FemtoChess" in the startup window.
If several devices answer, select the address on the device and click the
button again. Check the address in your browser before entering the PIN.
If discovery fails, open the address shown on the device in your browser.

Choose "Play on the virtual board" to try the touchscreen and a second window
with the pieces. Click a piece and then its destination. Play the computer's
reply on the board too. You can play offline with Maia-3 5M (INT8), Gaia (P4-B),
Turochamp and MicroChess, and solve the 399,729 puzzles. Both downloads include
opening names and ECO codes,
the Varied opening book and ten voices (six English, one French, three German).
Choose the screen language, then select a speaker in Settings > Voice.
On launch the simulator installs missing files into its default virtual SD
card. Existing files are kept.

To use your own board, plug it in with a USB data cable, choose Refresh, then
select its port and Connect USB board. Only choose your board's port. Generic
USB adapters also appear. Try Automatic first, or select the protocol for
your board (including Saitek OSA for an OSA cable). Chessnut uses USB HID.
Close other apps using the board. If your adapter needs a driver, use the
manufacturer's driver. Restart FemtoChess to switch boards.

Tabutronic Bauerino
In Settings > Board, set Input to v1. Open eBoard and disconnect any
Bluetooth app. Select the board's USB port and choose Automatic or Certabo.
Set up the starting position with White nearest you. Wait for it to appear
in FemtoChess before playing. Use eBoard for classic lights. eBoard Pro
uses the extended protocol.

Saitek OSA Link
Choose "Saitek OSA", then select the speed set on the Saitek (1200, 2400,
4800 or 9600 baud) before connecting. The default is 1200. To play Black
from the starting position, open "Set up a position" in the game's "..."
menu, tap "Flip board", leave White to move and press "Start". Copy the engine's opening move
onto the Saitek, then play your reply. For a custom position, Flip board
turns the display only.

Troubleshooting a USB board
The simulator saves connection events and errors locally. For a detailed trace,
check "Log USB traffic" before "Connect USB board". Wait at least 20 seconds,
quit, reopen FemtoChess and click "Open logs folder". Look for the newest
FemtoChess-*.log. The simulator keeps five logs of up to 2 MiB each.
Windows   %LOCALAPPDATA%\femtochess\logs
macOS     ~/Library/Application Support/femtochess/logs
USB tracing is off by default. It records all bytes exchanged with the selected
device, including possible identifiers and moves. Review the log before sharing
it. Nothing is uploaded automatically. Only share the individual log file.

Additional opening books, voices and your own vintage ROMs go on
the virtual SD card. The simulator creates this folder on first use.
Windows   %LOCALAPPDATA%\femtochess\sd
macOS     ~/Library/Application Support/femtochess/sd

Prepare the folder at https://jromang.github.io/femtochess/
The included Maia-3 network is from CSSLab, University of Toronto.
The Gaia network is from gaiachess. The opening names
and the puzzles come from Lichess (CC0).
The Varied book and voices come from PicoChess and its contributors. Versions
and checksums are listed in tools/installer/sd-pack.json in the source tree.
Keep the parent folder private. It can contain your account credentials.

Source and credits at https://github.com/jromang/femtochess
The simulator is distributed under AGPL-3.0-or-later. See AGPL.txt and GPL.txt.
THIRD_PARTY.md says what comes from elsewhere; LICENSES holds each licence.
