FemtoChess desktop simulator

Extract the ZIP, then open FemtoChess.exe on Windows or FemtoChess.app on Mac.
The packages have no publisher signature or Apple notarization. Your system
may warn you or prevent launch. Check the source of the download.

Choose "Play on the virtual board" to try the touchscreen and a second window
with the pieces. Click a piece and then its destination. Play the computer's
reply on the board too. You can play offline with Maia-3 5M (INT8), Gaia (P4-B),
Turochamp and MicroChess. Both downloads include opening names and ECO codes,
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

Additional opening books, voices and your own vintage ROMs go on
the virtual SD card. The simulator creates this folder on first use.
Windows   %LOCALAPPDATA%\femtochess\sd
macOS     ~/Library/Application Support/femtochess/sd

Prepare the folder at https://jromang.github.io/femtochess/
The included Maia-3 network is from CSSLab, University of Toronto.
The Gaia network is from gaiachess. The opening names come from Lichess (CC0).
The Varied book and voices come from PicoChess and its contributors. Versions
and checksums are listed in tools/installer/sd-pack.json in the source tree.
Keep the parent folder private. It can contain your account credentials.

Source and credits at https://github.com/jromang/femtochess
The simulator is distributed under AGPL-3.0-or-later. See AGPL.txt and GPL.txt.
