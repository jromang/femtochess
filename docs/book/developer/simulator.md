# The simulator

The [CoreP4X notes](../board/architecture.md) cover drivers, hardware checks and
emulation results. The pages of this part cover the simulator and the shared chess code.

[ARCHITECTURE.md](https://github.com/jromang/femtochess/blob/main/ARCHITECTURE.md) says where things are, [CONTRIBUTING.md](https://github.com/jromang/femtochess/blob/main/CONTRIBUTING.md) how a change is
checked, [SECURITY.md](https://github.com/jromang/femtochess/blob/main/SECURITY.md) what the device defends against.

Run the commands below from the repository root.

Everything except the hardware drivers builds and runs on a PC.

```sh
cargo xtask test                                    # the tests (CONTRIBUTING.md)
cargo run -p femtochess-sim                         # the device's screen and an emulated e-board
cargo run -p femtochess-sim -- --port /dev/ttyACM0  # with a real board on a serial port
cargo run -p femtochess-sim -- --port /dev/ttyUSB0  # auto-detect an FTDI OSA Link cable
cargo run -p femtochess-sim -- --board osa          # force OSA at 1200 baud
cargo run -p femtochess-sim -- --board osa --baud 9600  # match a faster OSA Link
cargo run -p femtochess-sim -- --board certabo      # the first Certabo plugged in (eboard, certabo, chesslink, chessnut)
cargo run -p femtochess-sim -- --snapshots DIR      # a scripted game, screens saved as PPM
cargo run -p femtochess-sim -- --vintage-demo DIR   # the vintage opponents' picker, walked through
cargo run -p femtochess-sim -- --capabilities-demo DIR --without wifi,audio  # a device without them
cargo run -p femtochess-sim -- --time-demo DIR      # the time: unknown, set by hand, at rest, its settings
cargo run -p femtochess-sim -- --screens-demo DIR   # the rarer screens: the board's link, the game's buttons, pairing, Lichess's failures
cargo run -p femtochess-sim -- --tutor-demo DIR     # the tutor: a blunder taken back, a mistake kept, the game's PGN with its comments
cargo run -p femtochess-sim -- --replay-demo DIR    # the recorded games: listed, stepped through, replayed on the board, taken over
cargo run -p femtochess-sim -- --puzzle-demo DIR    # the puzzles of the card: set up, hinted, failed, solved one after the other
cargo run -p femtochess-sim -- --opening-demo DIR   # an opening repertoire of the card: a line with a mistake, the next one, the moves shown, played on
cargo run -p femtochess-sim -- --switch-demo DIR    # a game against the card's opponent: its menu, the sides switched, "move now"
cargo run -p femtochess-sim -- --clock-demo DIR     # a time control of one's own, for each kind; a short game at three seconds a move on average
cargo run -p femtochess-sim -- --update-demo DIR    # an update found, downloaded and installed, from a server on this PC
```

`--without wifi,ble,audio,eboard,card` gives the simulator a device that lacks these parts, and
`--failed …` one that has them but whose drivers did not start: the screens grey what needs them,
with the reason ("No Wi-Fi on this device", "The radio module did not start"), as on a board.

## Desktop builds

The [Desktop simulator workflow](https://github.com/jromang/femtochess/blob/main/.github/workflows/desktop.yml) also produces both ZIPs
for manual runs and relevant pull requests. It attaches them to published releases after
both packages pass engine, voice, opening and rendering tests. To reproduce the bundled build, run
`python3 tools/desktop/assets.py` and add `--features desktop-bundle` to the simulator
build. The script checks the size and SHA-256 of each file against the installer manifest.

To build from source with Rust and Cargo, run this from the repository root for a first game
with a built-in opponent. No hardware, network weights or ROMs are needed.

```sh
cargo run -p femtochess-sim -- --engine turochamp
```

One window shows the touchscreen, the other your board. Click a piece to lift it
and a square to put it down. Try **1. e4**. When the computer replies, move its piece
on the board too.

For an ordinary source build or a separate virtual card, use the [installer](https://jromang.github.io/femtochess/) to prepare a
folder as a virtual card. Include the optional **Maia-3 f32** weights for the simulator.
Pass the folder with `--sd` or use the virtual card folder created on first launch:

- Windows: `%LOCALAPPDATA%\femtochess\sd`
- macOS: `~/Library/Application Support/femtochess/sd`
- Linux: `~/.local/share/femtochess/sd` (or under `$XDG_DATA_HOME`)

```sh
cargo run -p femtochess-sim -- --sd /path/to/card --engine maia3-5m --elo 1500
cargo run -p femtochess-sim -- --board eboard
cargo run -p femtochess-bridge
```
