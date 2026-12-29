# Try it on a PC

Download [FemtoChess for Windows x64](https://github.com/jromang/femtochess/releases/latest/download/FemtoChess-Windows-x64.zip)
or [FemtoChess for macOS](https://github.com/jromang/femtochess/releases/latest/download/FemtoChess-macOS-universal.zip)
(Intel and Apple silicon).
Extract the archive and open **FemtoChess.exe** or **FemtoChess.app**. No Rust toolchain,
external engine or board is needed. The downloads have no publisher signature or Apple
notarization, so your system may warn you or block launch.

Both desktop downloads include **Maia-3 5M INT8** and **GaiaNet P4-B** for offline play,
analysis and hints, plus the 399,729 puzzles, opening names and ECO codes, the Varied opening
book and ten voices (six English, one French and three German), and the voice commands in the six languages. On launch the simulator copies
missing files to its default virtual SD card (38.0 MB in total). It keeps existing files.
The CoreP4X still reads these files from its own SD card.

Choose **Play on the virtual board** or connect your chessboard by USB, click **Refresh**,
select its port and click **Connect USB board**. Generic USB adapters also appear, so only
select the port that belongs to your chessboard. Leave the protocol on **Automatic** for
a known board or choose it manually, for example **Saitek OSA** for an OSA cable.
Chessnut uses HID. A serial adapter may need its manufacturer's driver.
Restart to change boards. Bluetooth phone emulation needs Linux.

To use a CoreP4X over the network, enable **Settings → FemtoChess Web** on
the device and choose **Open my FemtoChess** in the startup window. Your
browser opens the board's own [Web interface](web.md#open-the-board-from-windows).
The startup window uses your computer's language when available.

For a **Tabutronic Bauerino**, set **Settings → Board → Input** to **v1**,
open **eBoard** and disconnect any Bluetooth app. Select the Bauerino USB
port and leave **Automatic** selected. **Certabo** works on that port too.
Set up the starting position with White nearest you and wait for FemtoChess
to show it before moving. This mode uses the classic lights and tracks moves
from occupied squares. **eBoard Pro** requires a different protocol.
See the [Bauerino manual, pages 40 and 46](https://tabutronic.com/bauerino/manual/bauerino-manual-en.pdf#page=40).

For an **OSA Link**, select **Saitek OSA** and match the speed set on the Saitek
(1200, 2400, 4800 or 9600 baud). The default is 1200. If the board is already
set to 9600, select **9600 baud** before connecting. This sets the computer's
serial port only. When connecting or taking back the first move, FemtoChess
restores White on the near side if the Saitek reports the starting position
and an empty move list. Wait for the position to appear before playing.

To play Black from the starting position, open **Set up a
position** in the game's **…** menu, choose **Flip board**, leave White to move and press **Start**.
FemtoChess sends the Saitek a new-game command to turn the sensors for this
opening. Copy the engine's first move onto the Saitek before playing your reply.
For a custom position, **Flip board** turns the display only, so the Saitek
keeps its current sensor orientation.

## Battery display

Start the simulator with `--battery charging` to see the lightning bolt and
the battery readings in Settings. Other examples are `external`, `full`,
`good`, `medium`, `low`, `critical`, `off` and `failed`. The critical example
shuts down the simulator after 30 seconds. Omit the option for a device
without a base.

Combine `--battery charging` with `--capabilities-demo DIR` to capture Home,
the settings list and the Battery page in the selected language.
