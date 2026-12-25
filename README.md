<p align="center">
  <a href="https://shop.m5stack.com/products/m5stack-corep4x-dev-kit-with-2-64-inch-display-esp32-p4">
    <img src="docs/hardware/corep4x.jpg" width="48%" alt="M5Stack CoreP4X showing the factory demo on its square touchscreen">
  </a>
  &nbsp;
  <a href="https://www.youtube.com/shorts/fAQnfTDdm6k">
    <img src="docs/hardware/femtochess-demo.jpg" width="27%" alt="Watch FemtoChess running on the CoreP4X on YouTube">
  </a><br>
  <em>CoreP4X photo © M5Stack</em>
  &nbsp;
  <a href="https://www.youtube.com/shorts/fAQnfTDdm6k"><strong>▶&nbsp;Watch&nbsp;the&nbsp;demo&nbsp;on&nbsp;YouTube</strong></a>
</p>

# FemtoChess

[![CI](https://github.com/jromang/femtochess/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/jromang/femtochess/actions/workflows/ci.yml?query=branch%3Amain)

<p align="center">
  <a href="https://jromang.github.io/femtochess/"><img src="docs/buttons/install.svg" alt="Install FemtoChess"></a>
  &nbsp;
  <a href="https://femtochess.discourse.group/"><img src="docs/buttons/forum.svg" alt="Forum"></a>
</p>

**A pocket-sized chess computer for your electronic chessboard.** Set up the pieces, play
your first move and listen for the reply. FemtoChess runs on an ESP32-P4 microcontroller.
You can play an entire game with the Wi-Fi off and your phone in another room.

**Try FemtoChess without any hardware.** Download the desktop simulator for
[Windows (64-bit)](https://github.com/jromang/femtochess/releases/latest/download/FemtoChess-Windows-x64.zip)
or [macOS (Apple silicon and Intel)](https://github.com/jromang/femtochess/releases/latest/download/FemtoChess-macOS-universal.zip).
Extract the ZIP, open FemtoChess and choose **Play on the virtual board**. You can try
the same touchscreen interface with a mouse, play offline or plug in a compatible USB
chessboard. [Getting started](#try-it-on-a-pc)

<p align="center">
  <img src="docs/screenshots/home.png" width="31%" alt="Home screen with Play, Analyse, Games, Online and Settings">
  <img src="docs/screenshots/reply.png" width="31%" alt="Maia replies to e4 with d5 and shows which pawn to move">
  <img src="docs/screenshots/analysis.png" width="31%" alt="Gaia's candidate lines and opening statistics by player rating">
</p>

*Screenshots from the PC simulator, rendered at the CoreP4X's native 480 × 480 resolution.*

[Try the simulator](#try-it-on-a-pc) · [Chessboards](#electronic-chessboards) ·
[Shopping list](#what-to-buy) · [Installation](#install-on-the-corep4x) ·
[Roadmap](#roadmap) · [Development](#development)

> **It works on real hardware!** I've already played chess on the CoreP4X.
> There's still plenty to test, especially across different electronic boards and
> phone apps. Feedback from simulator users is welcome too.

**Use a phone or tablet on your local network.** Open **Settings → FemtoChess Web**
on the device or simulator, enable the service and scan its QR code. Follow play,
share a spectator clock, replay PGNs, back up games and repertoires, or import
your vintage ROMs.
Use only a trusted LAN. [Pairing, features and limits](crates/web/README.md).

## A little brother for PicoChess

Hello everyone,

When I started [PicoChess](https://github.com/JohanSjoblom/picochess) thirteen years ago,
I had no idea how far it would go. I've been away for quite a while. Family and work have
a way of taking over sometimes. Coming back, I've been amazed by what you've built and
by the community of chess enthusiasts that has grown around it.

I still have the electronic board DGT gave me to develop PicoChess. I'm using it again
for FemtoChess. Thank you, DGT!

I've always had a soft spot for the dedicated chess computers of the 1970s and 80s.
You switched one on, sat down and played. That's what I wanted to build from the start.
Today a small, affordable microcontroller can run a neural chess engine, drive a touchscreen
and speak its moves. It starts straight from flash, with no operating system for the player
to install or maintain.

So here is PicoChess's little brother. After *pico* comes *femto*.

## Choose your opponent

<p align="center">
  <img src="docs/screenshots/maia.png" width="31%" alt="Choosing Maia's rating, colour and time control">
  <img src="docs/screenshots/gaia.png" width="31%" alt="Gaia selected as the full-strength opponent">
  <img src="docs/screenshots/vintage.png" width="31%" alt="Vintage chess computers sorted by playing strength">
</p>

### Maia-3 · Human-like

Want to practise against someone around your own strength? Choose **Human-like** and
set Maia's rating anywhere from **600 to 2600 Elo**.

[Maia-3](https://github.com/CSSLab/maia3) learned from games between human players.
It considers both players' ratings and estimates how likely a person is to play each
move. It then picks from those possibilities, right from the opening. Play the same
line twice and you may get a different reply, including the occasional very human
mistake.

Your games also give **your own rating**. It moves after each game that counts, keeps a
question mark for the first ten or so, and Maia can follow it from one game to the next.
Games with a hint or a takeback don't count, nor do a guest's: turn on **A guest plays**
in the game's menu.

### Gaia · Strong

Choose **Strong** to play [Gaia](https://github.com/jromang/gaiachess) at full strength.
David Rabel and I wrote Gaia, and I've adapted it to run directly on the ESP32-P4.
It searches ahead and evaluates positions with **GaiaNet P4-B**, a 3.2 MB neural
network (NNUE) small enough to run alongside Maia-3.

Gaia is also the engine behind the tutor, hints and position analysis. If you think
a sacrifice works, set up the position and let Gaia defend it. Afterwards, open
**Analyse** to see which replies it considered.

### Vintage · Classic chess computers

Remember waiting for a Mephisto to make its move? Choose **Vintage** to play the
original programs on emulated hardware. Browse by manufacturer or playing strength,
pick a version and select one of the machine's original levels. The menu shows the
typical thinking time, time control or fixed search depth for each level.

[Explore the Vintage Collection](https://jromang.github.io/femtochess/vintage/) to compare
machines, browse their history, filter by Elo and check the SHA-256 of each required file.

There are **494 opponents** to explore, counting different program versions.
Alan Turing and David Champernowne's *Turochamp* (1948) and Peter Jennings's
*MicroChess* (1976) come built in. With your own ROMs you can play **492 more**,
including the Mephisto MM V, Fidelity Chess Challenger, Novag Super Constellation
and machines from SciSys and Saitek. Star your favourites to find them again.

**To respect the copyrights of the original authors and publishers, FemtoChess
does not distribute vintage ROMs.** Use the [installer](tools/installer/README.md#the-users-roms)
to import your own copies of ROMs you have permission to use.

#### Can a microcontroller keep up with a vintage chess computer?

One of the hardest parts of FemtoChess has been getting the timing right. If a
machine spends 30 seconds looking for a move, I want you to wait 30 seconds too.
In that time the ESP32-P4 has to run the original program, keep its timers and
interrupts in sync and reproduce the electronics that scan the board and drive
the display. The Fidelity Elite Avant Garde V5 even has **two Motorola 68000s**
that need to stay in step.

For many machines, interpreting the original instructions one at a time is fast
enough. For the more demanding ones, FemtoChess uses **just-in-time compilation
(JIT)**. As the game runs, it translates blocks of the original program into
native RISC-V code and caches them. When the chess program returns to the same
search loop thousands of times, the P4 can jump straight from one translated
block to the next.

How close are we? In the [23 December 2026 test on a physical CoreP4X](tools/vintage/rv32/corep4x/README.md#vintage),
**all 492 ROM profiles** kept pace with the original machines while searching
for a reply to both 1.Na3 and 1.g4. All 984 replies matched the reference moves.
Even counting startup and move entry, 490 profiles kept pace at every stage.
Genius v4.00 at 66 MHz and MM IV TurboKit fell slightly behind at startup.

For example, after **1.Na3** the P4 took **3.78 seconds** to emulate 7.70 seconds
of the [Fidelity V5](https://jromang.github.io/femtochess/vintage/#feagv5) thinking.
The [catalogue](https://jromang.github.io/femtochess/vintage/) shows both searches
for each machine. These opening moves tell us little about the speed of a full game.

## At the board

Set up the starting position with White facing you to play White. Turn the position
around to play Black. To start from a diagram in a book, put the pieces on the board,
select the side to move and set castling rights on the touchscreen.

- **Clocks** cover sudden death, Fischer increment, tournament stages and fixed time
  per move. Set your own of each kind with **Custom**, or have a time per move kept on
  average: more for the hard moves, less for the easy ones. You can also limit an engine by search depth or node count. In Brain mode
  the engine thinks on your time too.
- **Board controls** let you change settings with extra queens, just as in PicoChess.
  For example, add a black queen on a3 through h3 to choose among the first eight books.
  On boards with LEDs, the lights guide replies, hints and corrections.
- **Six languages** are available for both the interface and spoken moves. Choose
  Dutch, English, French, German, Italian or Spanish. PicoChess contributors recorded
  the voices. Listen to both
  sides, just your opponent, or play in silence.
- **Move now** hurries an opponent that thinks for too long: it plays the best move it has
  found. **Switch sides**, in the game's **…** menu, gives it your side of the position and
  you the other. The pieces stay where they are and each colour keeps its clock. Vintage
  machines do both with their own keys, when they have them.
- **Interrupted games** can resume after a power cut. If a board disconnects during
  local play, the clock pauses. The screen shows which pieces need putting back.
  Games are saved as PGN on the microSD card, with opening names and ECO codes.
- **Between games** the display doubles as a clock. Choose the time zone, how soon
  the clock appears and when the backlight turns off.

## Study a position or your own game

<p align="center">
  <img src="docs/screenshots/position.png" width="31%" alt="Setting up a Ruy Lopez position with White to move">
  <img src="docs/screenshots/blunder.png" width="31%" alt="The tutor flags Bb5 because the a6 pawn can take the bishop">
  <img src="docs/screenshots/take-back.png" width="31%" alt="Takeback instructions showing the bishop's return from b5 to a4">
</p>

In this Ruy Lopez position, White has just retreated the bishop to a4. What if you
put it back on b5? The **tutor** pauses the game and shows why that's a blunder.
Black can simply play …axb5. Tap **Take back** and the board guides the bishop home,
or **Keep it** and try to save the game.

Turn on **Settings › Tutor** to see how an evaluation changes and how often players
at your rating choose the same move. The saved PGN includes annotations and better
lines to replay later. In **Observe** mode the tutor can coach both players.

<p align="center">
  <img src="docs/screenshots/game.png" width="31%" alt="A saved game stepped through on the screen, with the tutor's comment on 5.Nxe5">
  <img src="docs/screenshots/replay.png" width="31%" alt="The same game replayed on the board: the knight on c6 takes on e5">
  <img src="docs/screenshots/puzzle.png" width="31%" alt="A puzzle on the board: Black to move, White has just taken on g7 with the queen">
</p>

**Games** opens the games saved on the card, newest first, and any PGN file you copy into its
`games/` folder. Step through a game on the screen with the tutor's comments, or tap
**Replay** and the board guides every move of both sides. Tap **Take over from here** to
play on against your opponent, or **Analyse** to ask Gaia about the position on the screen
without touching the pieces.

- **Analysis, Kibitz and Ponder** follow the position as you move the pieces. Explore
  candidate moves and evaluations locally, or consult Lichess cloud analysis when online.
- **Openings** include 40 PicoChess books and an offline explorer built from 13.5 million
  Lichess games. Compare the engine's choice with what people in your rating range play.
- **Endgames** use optional three-, four- and five-piece Syzygy tables in
  `tablebases/syzygy/` on the card. Gaia can play the exact move in covered positions.
- **Repertoire training** asks you for your own openings on the board, line by line. Copy PGN
  files with variations (an exported Lichess study, for example) into the card's `repertoires/`
  folder, or take one of the opening books. Lines you miss come back first, and the next line
  starts where it leaves the one you just played, so there are few pieces to move.
- **Puzzles** come from Lichess, 400,000 of them on the card, by theme and level, with a rating
  of your own. Set up the position, find the move and play it on the board. The reply appears
  for you to play. The next puzzle is chosen close to the pieces already standing there, so
  there are around eight to move instead of twenty.

## Connect to Lichess, a phone or a PC

**Ethernet and Wi-Fi.** Plug a network cable into the CoreP4X or scan the QR code in
**Settings › Wi-Fi** with your phone to join a wireless network. The board prefers
Ethernet once it has an address and keeps Wi-Fi connected as a backup. You can see
the wired address in **Settings › Wi-Fi**. [Ethernet tests](boards/corep4x/README.md#ethernet-223)
have run in Espressif’s emulator. Physical port checks are tracked in [#223](https://github.com/jromang/femtochess/issues/223).

**Lichess.** Connect your phone to the same local network to authorise FemtoChess
on Lichess. Put the phone away. You can
seek a casual or rated game, accept a challenge or play the Lichess AI. The screen
shows both clocks and your opponent's moves. Engine hints and coaching are disabled
during online games.

**Bluetooth LE for phone apps.** FemtoChess can present your board to a compatible
app as a DGT Pegasus. This lets you use a wired board with apps such as DGT Chess,
White Pawn or Chess.com on Android. The app controls the game in this mode.

**A chess engine on your PC.** You can use Stockfish or another UCI engine in
Gaia's place for the **Strong** opponent, hints and analysis. Run
[FemtoChess Bridge](#using-a-uci-engine-on-another-computer) on a PC on your local
network, select it under **Settings › Computer engine** and compare the pairing codes.
If the PC goes offline, Gaia takes over when installed.

## Electronic chessboards

| Board or interface | Connection | Notes |
| --- | --- | --- |
| DGT e-Board | USB | Native USB and FTDI FT232 (`0403:6001`) boards use 9600 baud. A Bluetooth e-Board also works via its USB cable. Classic Bluetooth is unsupported. |
| Certabo | USB | Set up the starting position for the first calibration. Extra queens go on d3 and d6. |
| Tabutronic Sentio and compatible occupancy boards | USB | FemtoChess infers moves from occupied squares and legal moves. Promotions default to queens. |
| Millennium ChessLink | USB | Connect the ChessLink module by cable. |
| Saitek Renaissance (experimental) | USB via FTDI OSA Link | Tested in emulation with an Analyst D module. Hardware testing is in progress. |
| Chessnut | USB or Bluetooth LE | For wireless play, leave the USB host port free and disconnect the board from its app. |

For the **Saitek Renaissance**, set up the starting position, start a new game on
the Saitek and plug the OSA Link cable into the CoreP4X USB-A port. The standard
firmware checks for a DGT on FT232 adapters, tries ChessLink and Certabo, then
listens for the Saitek greeting at 1200, 9600, 4800 and 2400 baud. Allow about
15 seconds for discovery. Play White
for the first test. Move the black pieces on the board as FemtoChess replies.
The position comes from the Saitek computer, so FemtoChess cannot check that you
have physically moved each piece into place.

## What to buy

The CoreP4X and C6 cost **US$66** together, or **US$75.95** with the optional
battery base, before shipping and taxes. The chessboard, cables and microSD card are separate.

| Part | Price | What it provides |
| --- | ---: | --- |
| [M5Stack CoreP4X Dev Kit · C157](https://shop.m5stack.com/products/m5stack-corep4x-dev-kit-with-2-64-inch-display-esp32-p4) | $59 | ESP32-P4, 2.64-inch 480 × 480 touchscreen, 1 W speaker, two microphones, USB host, 10/100 Ethernet and microSD slot |
| [Stamp-AddOn C6 for P4 · A172](https://shop.m5stack.com/products/stamp-addon-c6-for-p4-module) | $7 | 2.4 GHz Wi-Fi 6 and Bluetooth LE. The P4 has no built-in radio. |
| [M5Stack Base Dual 16340 · A179](https://shop.m5stack.com/products/base-dual-16340-1400-mah) **(optional)** | $9.95 | Includes two rechargeable 700 mAh cells (1,400 mAh total). [FemtoChess support is planned](https://github.com/jromang/femtochess/issues/227). |

You'll also need a **FAT32 or exFAT microSD card** and a reader, a **USB-C data cable**
for installation and power, and the USB cable for your chessboard. My DGT board uses
a USB-A to Mini-USB cable. The [CoreP4X](https://docs.m5stack.com/en/core/CoreP4X) also has a
3.7 V battery input (MX1.25-2P).
The speaker handles move announcements. Voice commands through the microphones are planned.

### Why this particular board?

The ESP32-P4 has two main RISC-V cores, 16 MB of flash and 32 MB of PSRAM. That gives
the chess engine room to think while the touchscreen responds to you. Its vector
instructions accelerate the arithmetic in both Gaia's NNUE and the 8-bit version of
Maia-3. Both networks fit in memory together, so Gaia can coach you while you play Maia.

I'd like everyone building FemtoChess to be able to follow the same instructions and
share fixes. I plan to support one hardware configuration for as long as M5Stack sells
it, and to choose a successor when it goes out of production. I hope that's many years away.

## Try it on a PC

Download [FemtoChess for Windows x64](https://github.com/jromang/femtochess/releases/latest/download/FemtoChess-Windows-x64.zip)
or [FemtoChess for macOS](https://github.com/jromang/femtochess/releases/latest/download/FemtoChess-macOS-universal.zip)
(Intel and Apple silicon).
Extract the archive and open **FemtoChess.exe** or **FemtoChess.app**. No Rust toolchain,
external engine or board is needed. The downloads have no publisher signature or Apple
notarization, so your system may warn you or block launch.

Both desktop downloads include **Maia-3 5M INT8** and **GaiaNet P4-B** for offline play,
analysis and hints, plus the 399,729 puzzles, opening names and ECO codes, the Varied opening
book and ten voices (six English, one French and three German). On launch the simulator copies
missing files to its default virtual SD card (35.5 MB in total). It keeps existing files.
The CoreP4X still reads these files from its own SD card.

Choose **Play on the virtual board** or connect your chessboard by USB, click **Refresh**,
select its port and click **Connect USB board**. Generic USB adapters also appear, so only
select the port that belongs to your chessboard. Leave the protocol on **Automatic** for
a known board or choose it manually, for example **Saitek OSA** for an OSA cable.
Chessnut uses HID. A serial adapter may need its manufacturer's driver.
Restart to change boards. Bluetooth phone emulation needs Linux.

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

### Troubleshooting a USB board

The simulator keeps a local connection log for each interactive session, including
the simulator version, USB vendor and product IDs, serial settings, baud changes
and connection errors. To diagnose a failed handshake, check **Log USB traffic**
before clicking **Connect USB board**. Wait at least 20 seconds, quit, reopen
FemtoChess and click **Open logs folder**. Opening the picker alone creates no log.
Review the newest `FemtoChess-*.log` before sharing it. USB tracing includes all
bytes sent to and received from the selected device, which can include identifiers
and moves. It is off by default. Nothing is uploaded automatically.

The last five logs are kept, up to 2 MiB each. Filenames use UTC. Each line starts
with elapsed milliseconds. In a trace, `TX` goes to the board and `RX` comes from
it. Non-printable bytes are escaped (for example `\r` and `\x17`).

- Windows uses `%LOCALAPPDATA%\femtochess\logs`.
- macOS uses `~/Library/Application Support/femtochess/logs`.
- Linux uses `$XDG_DATA_HOME/femtochess/logs` or `~/.local/share/femtochess/logs`.

From the command line, use `--chooser` to open the picker or add `--trace-board`
to a real board command such as `femtochess-sim --port /dev/ttyUSB0 --board osa --trace-board`.

### Desktop builds

The [Desktop simulator workflow](.github/workflows/desktop.yml) also produces both ZIPs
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

## Install on the CoreP4X

1. Open the **[web installer](https://jromang.github.io/femtochess/)** in Chrome or Edge on a computer.
   It shows the version and commit of the [latest stable release](https://github.com/jromang/femtochess/releases/latest).
2. Connect the CoreP4X’s **USB-C debug** port with a data cable. Select **Install FemtoChess**
   and choose the serial port. A fresh installation erases the board’s settings.
3. Prepare the microSD card in the PC's reader. Choose the engines, books and voices
   you want. If you have vintage ROMs you’re authorised to use, you can import them here.
4. Insert the card, plug the chessboard into the **USB-A host** port and power up.
   For later releases, **Settings › Updates** checks for signed firmware and card
   updates over Ethernet or Wi-Fi. You choose whether to install them.

**Upgrading from a development build older than 0.2.1?** Install once by USB to switch to
GitHub updates. From 0.2.1 onward, the board checks the signature and downloads the application
from GitHub Releases. Only the web installer uses the full flash image.

To build your own firmware, see the [build prerequisites](boards/corep4x/README.md#building)
and [local installer instructions](tools/installer/README.md#use-it).

## Roadmap

I'm currently working on [getting the most demanding vintage machines up to speed](https://github.com/jromang/femtochess/issues/130)
and [measuring them on the CoreP4X](https://github.com/jromang/femtochess/issues/107). The other big job is testing the hardware
in everyday play, from [touchscreen reliability](https://github.com/jromang/femtochess/issues/228) to [phone app compatibility](https://github.com/jromang/femtochess/issues/99).

### What I'd like to add

- **New ways to play.** Try [Chess960](https://github.com/jromang/femtochess/issues/102) or [Hand and Brain](https://github.com/jromang/femtochess/issues/103), where Gaia
  names a piece and you decide where it goes.
- **More personal opponents.** For vintage machines, [adjust the emulation speed](https://github.com/jromang/femtochess/issues/221) and use the original
  [display and keypad](https://github.com/jromang/femtochess/issues/216) on the touchscreen.
- **Share a game.** [Download PGNs over your home network](https://github.com/jromang/femtochess/issues/92), [send a finished
  game to Lichess](https://github.com/jromang/femtochess/issues/215) or [broadcast it live](https://github.com/jromang/femtochess/issues/218). A [browser opponent](https://github.com/jromang/femtochess/issues/106)
  could play from anywhere while you move the pieces on your board.
- **Hardware and setup.** Test the [web installer](https://github.com/jromang/femtochess/issues/200) on hardware,
  add [voice commands](https://github.com/jromang/femtochess/issues/104), drive a [DGT 3000 clock](https://github.com/jromang/femtochess/issues/105) and test
  [Saitek OSA boards](https://github.com/jromang/femtochess/issues/126) and the [M5Stack battery base](https://github.com/jromang/femtochess/issues/227).

### Experiments

Could a [camera above an ordinary chessboard](https://github.com/jromang/femtochess/issues/161) follow the game well enough to
play without an electronic board? Would [running Gaia on both cores](https://github.com/jromang/femtochess/issues/224) improve
its search while keeping the touchscreen responsive? Both ideas need testing.

These are directions for the project, with no fixed release dates. Follow the
[open issues](https://github.com/jromang/femtochess/issues) for progress and discussion.

## Development

The [CoreP4X notes](boards/corep4x/README.md) cover drivers, hardware checks and
emulation results. The sections below cover the simulator and the shared chess code.

[ARCHITECTURE.md](ARCHITECTURE.md) says where things are, [CONTRIBUTING.md](CONTRIBUTING.md) how a change is
checked, [SECURITY.md](SECURITY.md) what the device defends against.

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

### Electronic boards

In the emulated e-board's window, click a piece to lift it and a square to put it down; the
start position starts a new game (turned round: you play Black). Unplug pulls its cable out, as
a board that drops: the game's clock waits until it is plugged back in, and the game goes on from
what the board then shows (a move made meanwhile is played). A real board unplugged is looked
for again every second.

Besides the USB e-board, FemtoChess reads Certabo's boards (and the occupancy-only boards that
speak their protocol, such as Tabutronic's Sentio), Millennium's ChessLink module and Chessnut's
boards. Their protocols are ported from PicoChess (`crates/eboard-proto`: `certabo`, `chesslink`,
`chessnut`), each behind one interface: the application gets the same whole positions from all,
and asks for the same lights. A board is recognised by its USB IDs (`crates/platform/src/usb.rs`);
when they are a USB-serial chip's own (Silicon Labs' CP210x, FTDI's, WCH's CH34x), the reader
checks the board's responses. On an FT232 it first requests a DGT position at 9600 baud.
If no complete position arrives within a second, it switches to 38400 baud to listen for a
Certabo and ask a ChessLink for its version, then tries Saitek OSA.

A Certabo first learns its pieces' RFID chips on the starting position (its lights show where the pieces go; extra queens on d3 and d6 if you have
them), then reports positions once the starting position is seen. A board that senses occupancy
only has its game followed from the occupied squares and the legal moves, as PicoChess does (its
pawns promote to a queen). The boards' lights show the engine's move to play, the squares of a
board shown wrong, the hint, and, with the Pegasus emulation, what the phone app asks to light.

In the simulator, `--port` opens a serial port at the line its USB IDs call for (a port of unknown
IDs is taken for an e-board at 9600 baud), and `--board KIND` names the board instead; `--board`
alone opens the first one plugged in. A Chessnut is a HID device: on Linux its `/dev/hidrawN`,
readable by the user (Chessnut's EasyLinkSDK gives a udev rule in `fix_permissions_linux`).
For a Bauerino, specify the port explicitly. Its USB ID (`303a:1001`) is shared
with other ESP32 devices. FemtoChess listens at 38400 baud with DTR asserted,
then tries 9600 with DTR still asserted if no v1 report arrives.

### Application and display

The application itself is one crate for the boards and the simulator, `crates/app`: the e-board's
events and the screen's touches given to the game's session, the engines and their books, the
endgame tables, the voices and sounds, the preferences, the games saved and the game in progress
kept, Lichess, Ethernet, Wi-Fi and the computers of the network. It knows the hardware only through the
traits of `crates/platform`, and does without what a board declares it lacks (no e-board link:
the board is lost; no network: no Lichess); the screens grey what needs it, saying why, and the
preferences that need it (the computer of the network, the strong opponent it plays) are kept as
they are, for another device or for when it comes back (Wi-Fi up late starts its services). The
simulator is one more board: its own parts are the PC's (folders for the SD card, the NVS and the
secrets, the sound card, BlueZ, serial ports and the emulated e-board, the windows), its command
line and its scripted runs.

The device's screen is one crate for the boards and the simulator, `crates/ui`: its Slint UI, the
model's views drawn on it, its touches turned into commands, and the drawing into memory with
Slint's software renderer. Its glyphs are rendered when it is built, from the fonts it bundles
(`crates/ui/ui/fonts/`, made by `uv run tools/fonts/subset.py`): every character of the text
fonts, as signed distance fields, so that nothing is rasterised at run time, on the board or on
the PC. The simulator's scripted runs (`--snapshots`, `--lichess-demo`, `--vintage-demo`,
`--capabilities-demo`, `--time-demo`, `--screens-demo`, `--tutor-demo`, `--replay-demo`,
`--puzzle-demo`, `--opening-demo`, `--switch-demo`, `--clock-demo`, `--update-demo`) draw with no window, at 480 × 480 into a
16-bit RGB565 buffer like the board's: their snapshots are the board's pixels. They leave the card
as they found it.
`cargo run --release -p femtochess-ui --example start_screen` draws the board's boot screen and
prints its time and checksum.

### Games, clocks and preferences

Every game is saved as PGN in `games/` of the folder that stands for the SD card
(`~/.local/share/femtochess/sd`, or `--sd DIR`): when it ends, when a new game replaces it, and
when the simulator closes. Its file name and its `Date` are the local date and time in the time
zone of the settings (Settings › Date and time, Europe/Paris by default), with the standard
`UTCDate` and `UTCTime` tags; the board's clock keeps UTC. The zones are a table of common cities,
each with its POSIX rule, read in Rust (`femtochess_core::zones`), never from the host's zone.

The device starts on Home, its root whenever no game is in progress: after a game, and when the
clock at rest wakes. Its Play card opens New game (the opponent and the clock it would start are
written on it), its tiles Gaia's analysis (for once: back on Home, the mode is as it was; the
board's white queen on c5 and Settings › Mode choose it for good), the recorded games, Lichess, the puzzles, the openings
and the settings, each greyed with the reason when the device lacks what it needs. The board
stays the main command: the starting position set up starts a game, a move played shows it, the
board's settings apply from Home too. Home's top bar shows the time and the date ("--:--" until the clock is set: by the
network's time on the board, or by hand in the settings). Out of a game, after 2 minutes without a
touch or a piece moved (1, 2, 5 minutes or never in the settings), the clock at rest shows the time
in large type. Touch it to return to Home or move a piece to play.

After 10 minutes of inactivity the CoreP4X turns off its backlight. The simulator shows a black
screen. The first touch only wakes the screen. A move on the board wakes it and is played normally.
Settings › Date and time › Turn screen off sets the delay independently of the clock at rest.
Both timers start at the last interaction. Choose Never to leave the screen on, or set
`screen_off` under `[device]` in `settings.toml` to 1–60 minutes or `"never"`.
Games in progress, active analysis and updates keep the display on.

The simulator's clock is the PC's, or an offset over
it once set by hand (`--clock unset` starts without a time).

The game in progress is also kept after each move where a power cut cannot lose it (the board's
NVS; on the PC, `~/.local/share/femtochess/state/`). Switched on again, the game goes on if the
board shows it; otherwise the screen offers to resume it (the pieces to put back are then shown)
or to start a new game.

Games lists the card's `games/` (`crates/ui-model/src/games.rs`): the games the board saved, then
the other PGN files, one of several games opening its own list. A file is read a game at a time
(`femtochess_core::record`), twelve rows at once, so that neither hundreds of files nor a large
one is read whole. Variations are left out, and a game stops before a move that is not legal
(Chess960 is not read). Replayed on the board, a game runs in the same session as the others, both
sides' moves shown as the engine's are, without a clock: another move is wrong, an earlier
position takes moves back. Taken over, it becomes a new game in which the player has the side
facing them, on new clocks. A replay is never saved, nor kept across a power cut; a game taken
over or analysed is once it has a move of its own.

"Move now" raises a flag the engine's search looks at: Gaia, Maia and a computer's engine stop
and give the move they have. A vintage machine has its own key pressed, the one that makes it play
the side to move, or another one on a few (CL then ENT on the 68000 Mephisto modules). The change
of sides is that same key, on the player's turn. Whether a machine takes it was found by playing
all of them on their ROMs, and is kept with the programs (`femtochess_core::vintage::keys`); the
others show neither button, nor do the machines with a cartridge, which were not tried:

    cargo run --release -p femtochess-retro --features key-survey --example keys -- ROMS

Once the sides have changed, the screen's board still shows the side at the bottom of the real
one, and the saved game says where the change was.

Puzzles reads `puzzles/lichess.puzzles` (`crates/puzzles`), which the installer puts on the card
([jromanghf/femtochess-puzzles](https://huggingface.co/datasets/jromanghf/femtochess-puzzles)), a
selection of the
[Lichess puzzle database](https://database.lichess.org/#puzzles) (CC0) that `femtochess-puzzles`
makes: the 1,000 best puzzles of each of 35 themes in every 100 points of rating, 399,729 in
17 MB.

    zstdcat lichess_db_puzzle.csv.zst |
        cargo run --release -p femtochess-sim --bin femtochess-puzzles -- lichess.puzzles

Setting up a position taken at random takes some 20 pieces. The next puzzle is the closest to the
board among up to 2,000 within 50 points of the level asked, or as many as 400 KB of the card
hold (some 0.3 s): 4 to 13 pieces with most themes (`cargo run -p femtochess-puzzles --example picks --
FILE`). While a puzzle is on the board the game session is suspended, and
`femtochess_core::puzzle` follows the pieces: another move counts once it has stood a second, a
hint or the solution counts as a failure, and any mate is right. The rating is Glicko-2's
(`femtochess_core::rating`), kept with the last 1,000 puzzles in `config/puzzles.toml`.

Openings trains a repertoire (`femtochess_core::repertoire`): a PGN file of the card's
`repertoires/`, all its games and variations merged into one tree (2 MB of text and 20,000 moves
at most; games from another position are left out), or a book of `books/engine/`. A line is a
branch up to the player's last move in it. Any move the file has for the player in a position is
right, transpositions included; another one than the line's leads to a line that has it. Lines
are asked for in this order: missed, never seen, then the oldest. No date is used, the time not
being always known. A line is known when all its moves were found, without help nor mistake, the
last time; `config/repertoires.toml` keeps that by line, so that the file can change. A book's
lines are drawn as they are played, by the moves' weights, ten moves of the player's at most;
nothing is kept of them. Puzzles and openings share `femtochess_core::exercise`, which follows
the pieces.

The New game button opens the choices (opponent, Elo, colour, time control); they are kept in
`config/settings.toml` on the card, which can also be edited by hand (a wrong value falls back to
its default).

A time control of the player's own (`crates/ui-model/src/custom.rs`) is kept for each kind, in
`custom_times`; `time` takes the same forms: `"25+10"`, `"40/75/15+30"`, `"45s"`, `"~45s"`,
`"depth 12"`, `"nodes 5000"`. A time a move on average (`~`) gives the engine a clock of ten moves'
time, and what it saved or overdrew until then: its own time management does the rest, Maia's
human-like one too. Neither side can lose on time.

Maia plays its own openings. The other engines play theirs from a Polyglot book in
`books/engine/` of the card, where the installer puts PicoChess's 40 books and their list,
`books.ini`. The default is `h-varied.bin`, as in PicoChess. The book is chosen in the settings
(Opening book, in the list's order), or on the board as in PicoChess: the starting position with
an extra black queen on a3 … h3 picks one of the first eight books, on a4 … h4 one of the next
eight. `--book FILE.bin` forces one until another is chosen.
`cargo run -p femtochess-engines --example book -- FILE.bin e2e4` lists a book's moves.

### Using a UCI engine on another computer

A computer of the local network can lend its engine, for deep analysis and a stronger opponent:
`femtochess-bridge` serves a UCI engine installed there (Gaia, Stockfish…) and announces itself
over mDNS (`_femtochess-uci._tcp`). It has no chess of its own, only a small window (egui): what
it serves and to whom, the boards asking to pair, the engine's program and options, the paired
boards. About 7 MB as handed out (`--profile bridge`).

    cargo build --profile bridge -p femtochess-bridge
    target/bridge/femtochess-bridge --engine /usr/bin/stockfish --option Threads=8 --option Hash=1024

The options are the computer owner's: a board sets only MultiPV and the like, never a file's
path. On the board, Settings › Computer engine lists the computers found. The first time, the
board shows a six-digit code and the bridge's window asks to accept it if it shows the same; the
board then keeps a token (in its encrypted secrets) and, on each connection, proves it holds it
(an HMAC of the bridge's nonce): the token never travels again. The computer's engine plays in
Gaia's place (strong opponent, analysis, hints, Brain); Gaia on the card takes over when the
computer does not answer, and the computer is tried again 30 s later. Never in an online game.
Without a display, or with `--no-gui`, the bridge asks in its terminal. `--boards` lists the
paired boards and `--forget ID` unpairs one; its configuration is
`~/.config/femtochess/bridge.toml`.
`cargo run -p femtochess-remote --example ask -- HOST PORT BOARD_ID TOKEN` asks a bridge's engine.

### Bluetooth and Wi-Fi

`--ble` makes the simulator a Pegasus board over Bluetooth LE (Linux, BlueZ): a phone app
(DGT Chess for Lichess, Chess.com on Android, White Pawn…) then plays with the e-board, and the
moves the app shows with the board's lights are drawn on the screen. `--ble-name NAME` changes the
advertised name.

Wi-Fi is set up from a phone, never typed on the screen (Settings › Wi-Fi). The board opens its
own network and shows a QR code that the phone's camera joins; a page then opens on the phone,
lists the networks the board sees and takes the password (`crates/wifi`). A PC opens no network
of its own, so the simulator pretends: its set-up page is at the PC's address on port 8646, for a
phone on the same network, and any password of 8 characters or more joins.

### Opening explorer

The game screen and the PGN name the opening (ECO code and name), from the CC0 list of
lichess-org/chess-openings: `tools/installer/fill-card.py ~/.local/share/femtochess/sd openings` puts
it on the card as `books/openings.tsv`.

In analysis, the moves players of your rating band played most from the position, and their
share, come from the card's opening tree, `books/tree/lichess.otree` (else from Lichess's
explorer when signed in). `femtochess-otree` builds it from PGN games, such as the Lichess
database (CC0): rapid and classical games by default, their first 24 plies, the moves played 10
times or more, each with its wins, draws and losses by rating band and its players' mean rating.
Lichess's monthly files are also on Hugging Face as parquet (`Lichess/standard-chess-games`),
which `tools/otree/parquet_to_pgn.py` turns into small PGN files of the games the tree keeps:

    uv run tools/otree/parquet_to_pgn.py games/ data/year=2025/month=09/*.parquet
    cargo run --release -p femtochess-sim --bin femtochess-otree -- games/*.pgn

Files (`.pgn`, or `.pgn.zst` through `zstd`) are read twice and every count is exact: the first
pass sketches how often each move was played in 2 GB (`--sketch-mb`), the second counts in full
the moves that may be kept. The standard input (`zstdcat FILE.pgn.zst | femtochess-otree -`) is
read once in bounded room (`--max-entries`); past it, the rarest moves are dropped and the tool
says how short their counts may be. About 120,000 games a second; `--plies`, `--min-games`,
`--speeds blitz,rapid,classical`, `--source`, `--out FILE` or `--sd DIR` change the rest.

### Sounds and voices

Sounds are synthesised in code (`crates/audio`).

The moves are said aloud by the voices of [PicoChess](https://github.com/JohanSjoblom/picochess),
recorded by its contributors in Dutch, English, German, Spanish, French and Italian.
`tools/voices/convert.py` makes them into packs (`voices/nl-dirkjan.opus` and its index, about
800 KB a voice: see [tools/voices](tools/voices/README.md)) and `tools/voices/import.sh PACKS
~/.local/share/femtochess/sd` copies them to the card; each sentence decodes only its clips
(pure-Rust `opus-pure`). Settings › Voice lists the card's voices of the screens' language by
their names, and the voice follows the language; `--voice nl-dirkjan` picks one (an older `en-m`
or `fr-f` becomes the card's first voice of that language and gender), and
`cargo run -p femtochess-sim --bin femtochess-sounds -- --say nl-dirkjan` lets you hear it. By default only what needs attention is heard
(the engine's move, check, a wrong board, the end of the game); `--sounds all` adds every move,
`--sounds off` silences them. `cargo run -p femtochess-sim --bin femtochess-sounds -- --play`
plays each sound in turn.

### Strong opponent

The New game screen's *Strong* opponent is Gaia, Jean-François Romang and David Rabel's engine
([gaiachess](https://github.com/jromang/gaiachess), GPL-3.0-or-later), at full strength, in the
same process as the rest (`crates/gaia`), built as for the board (its `embedded` option: tables
sized for the ESP32-P4, its protocol lines handed to FemtoChess) and with the board's network,
GaiaNet P4-B (its `nnue-p4` option: 16 mirrored king buckets of 768 inputs, a first layer 256 wide
in 8-bit weights, 3.2 MB; its plain-Rust kernels, the P4's, on the PC too). Its openings vary with
the Polyglot book chosen for the engines. It needs its network on the card, in the simulator as on
the board: `engines/gaia/gaianet-p4b-n3200.bin` (3.2 MB, trained for 3,200 superbatches; it
replaced n800, the first network trained for the board); without it, or with a file that is not a
P4-B network, the button stays greyed. `--engine gaia` starts with it. The CoreP4X uses the P4's vector instructions for NNUE evaluation (#83).

Gaia uses an 8 MiB transposition table in the simulator. The CoreP4X release reserves
[PSRAM for compressed resources](boards/corep4x/README.md#compressed-resources) and uses
4 MiB for Gaia's table alongside the 2 MiB vintage JIT arena. Gaia also needs about
4.5 MiB of histories and search data, a 3.1 MiB network and its stack. Maia uses about
21 MiB in f32 or 6 MiB in int8, the board's format (#155, `crates/maia3/README.md`). A
board says whether they fit together (`Capabilities::maia_and_gaia`): the PC and the CoreP4X do,
the CoreP4X since its Maia is in int8; Maia then stays beside the analysing Gaia (a hint, the
analysis modes, Home's Analyse, the tutor's judge), and a Maia of the tutor's own beside a Gaia
opponent. Gaia is built and searches on a thread of its own (`gaia`), whose stack the board sizes
and places in PSRAM: Gaia builds its search's data on the stack (375 KB) and searches deep (up to
320 KB measured). On a board where they would not fit, **one big engine at a time**: the
analysing Gaia takes Maia's place during a game against Maia, Maia dropped before Gaia is built
and read again from the card once Gaia is done (the hint given, the engine no longer watching) or
when it must play, Gaia dropped first. A change of opponent drops the old engine before it builds
the new one, and one Gaia is never built beside another. A Gaia opponent is its own analyst; the
vintage machines and the provisional engine are small and stay. On the PC Maia reads in 4 to 8 ms
and Gaia builds in 1 to 6 ms; on the board the card's SPI link makes it seconds
(`boards/corep4x/README.md`, "The engines: memory, stacks and load times").

### The tutor

Settings › Tutor (off by default, as PicoChess's tutor) watches the player's moves and judges them
as PicoChess's PicoTutor does: a move far worse than the best is a mistake (`?`, more than 1.5
pawns lost) or a blunder (`??`, more than 2.5), and stops the game on the tutor's screen: the
evaluation before and after, a small board with the threat or the better move, why the move is
bad ("loses a piece", "allows mate"…), how many players of your rating play it, and *Take back*
(the game's takeback, the board then set back) or *Keep it*. The voice says it with PicoChess's
tutor clips. A dubious move (`?!`) is only said and shown in the game's news; the good marks
(`!!`, `!`, `!?`) only go into the saved game. Its second level adds, after each of your moves,
the share of players of your rating who play it, in the game's news. Every saved game gets the
marks as NAGs and short comments (the evaluation, the better move, the players' share) with the
better line as a variation, which Lichess's import reads. Never in an online game, nor while a
phone app uses the board, nor while Gaia shows its own view (the analysis, kibitz and ponder
modes); in Observe it judges both players.

The judge is Gaia (or the computer of the network in its place): it analyses your position while
you think (three lines, to depth 14), never while the opponent searches, and judges a move among
its lines at once; one outside them by the score after it, from the opponent's own search when
Gaia plays, else from a short search of its own once the opponent has answered. The players'
share comes from the card's opening tree (your rating's band) while it knows the position, else
from Maia (its probabilities for your rating against your opponent's). The PC and the CoreP4X
hold Maia and Gaia together (Maia in int8 on the board), so the tutor is whole on both. On a board
where they would not fit, there is no verdict against Maia (but a computer of the network's), and
against the others the share comes from the tree only: Settings › Tutor says what is missing.
`--tutor-demo DIR` plays a game with a blunder taken back and a mistake kept, and writes its PGN.

### Updates

When online and out of a game, FemtoChess looks for a new release once a day; Settings › Updates
looks at once, and shows the firmware's version. A release is a signed manifest (`crates/sdpack`),
compared with the card's record (`femtochess/pack.json`, which the web installer writes). Nothing
is downloaded or installed without the player's yes (`crates/update`): the firmware's image goes
to `update/femtochess.bin`; the card's new and changed files take their places once every one of
them is checked; the items new in a release are offered, never imposed; the player's own files
(games, settings, ROMs, endgame tables) are never touched. The card's files are used from the
next start, and the firmware is installed as the board restarts. The simulator pretends the install: it logs it, and its next run has the new version.
`--update-base URL --update-test-key` takes releases from a test server, and `--update-demo DIR`
runs a whole update against a server of its own, on a scratch card.

### Vintage opponents

The *Vintage* menu lists **494 opponents** including versions. Turochamp (1948) and
MicroChess (1976) are built in. The other 492 use **your own ROMs**.

The [installer catalogue](tools/installer/roms.json) recognises **787 distinct ROM images**
across **488 sets**, including [25 optional cartridges](tools/vintage/modules.md).
In *New game → Vintage*, tap the module button below the level to cycle through
compatible cartridges installed on the card or play with an empty slot.
The MM IV and MM V still use their HG 440 and HG 550 automatically when available.

Each of the four Tasc R30 archives also enables its R40 version. The same program
runs at 30 MHz with 512 KiB on the R30 and at 40 MHz with 1 MiB on the R40.
The Saitek Maestro and Analyst modules share seven archives. For revisions
C1–C3, D1, D+ and D++, install the Maestro archive. For D2, install the
Analyst archive. Each enables both modules in the picker.

The [Tasc Final ChessCard](tools/vintage/rv32/corep4x/chesscard.md) uses just the
32 KiB program on the card. The installer recognises versions 1.0, 1.5, 2.0 and
3.6 in PC and Commodore 64 archives. Each offers fixed depths of 1–4 plies.

For the [Novag Star Sapphire V1.01](tools/vintage/h8s.md#star-sapphire-touchscreen),
install `ssapphire.zip`. FemtoChess runs the H8S program and models the
touchscreen controller. Only the main flash image is needed.

For the [Fidelity Elite Avant Garde 2265](tools/vintage/rv32/corep4x/elite2265.md),
install `feagv4b.zip` for the V2 (128 KiB) or `feagv4a.zip` for the V3 (512 KiB).
Each also enables the corresponding 1 MiB version.

For the [Fidelity Elite Avant Garde 2325](tools/vintage/rv32/corep4x/elite2325.md),
`feagv7b.zip` enables the V6 at 20 and 25 MHz alongside the 1 MiB V7.
Install `feagv7a.zip` or `feagv7c.zip` for the two V7 programs that
offer both 20 and 28 MHz.

For the [Elite Avant Garde V9](tools/vintage/rv32/corep4x/elitev9.md),
use `feagv7.zip`, `feagv7a.zip`, `feagv7b.zip` or `feagv7c.zip` for
revisions 1 through 4 respectively. Each also enables the 68030 at
32 MHz and the accelerated 40 MHz setting.

The [Mephisto Genius 68030](tools/vintage/rv32/corep4x/genius66.md)
offers 33 and 66 MHz profiles for each program. Install `gen32.zip`
for v4.01, `gen32a.zip` for v4.00 or `gen32l.zip` for London.
Each archive enables both clock speeds.

The [Mephisto 32 Bit modules](tools/vintage/rv32/corep4x/modular24.md)
have six 24 MHz versions. Each needs its own modified program.
The three Portorose revisions use `port32_oc.zip`, `port32a_oc.zip`
and `port32b_oc.zip`. For Lyon, Vancouver and London install
`lyon32_oc.zip`, `van32_oc.zip` and `lond32_oc.zip` respectively.

The [Mephisto Berlin 68000](tools/vintage/rv32/corep4x/berlin24.md)
has three 24 MHz profiles. For v0.03 and v0.02, install the modified
programs `berl16_oc.zip` and `berl16a_oc.zip` respectively. The London
program `berl16l.zip` enables both clock speeds.

The [Fidelity Chess Challenger 1](tools/vintage/rv32/corep4x/cc1.md)
has two versions. The original (`cc1.zip`) numbers files and labels
ranks with letters. The modified ROM (`cc1x.zip`) uses standard chess
coordinates on its display.

The [Conic Computer Chess 7012](tools/vintage/rv32/corep4x/conic.md)
accepts the original program (`cncchess2.zip`) and the modified CB-Emu
version (`cncchess2x.zip`) as separate opponents.

The [Saitek Corona II and Turbo King II](tools/vintage/rv32/corep4x/saitek-dpp.md)
also have modified D++ versions in CB-Emu. Install `coronax.zip` or
`tkingx.zip` to select them alongside the original programs.

The [Mephisto Milano and Nigel Short](tools/vintage/rv32/corep4x/milano.md)
families include CB-Emu's accelerated versions. Each needs its own archive
(`milano10.zip`, `milanoa10.zip`, `nshort10.zip` or `nshort20.zip`).

The [Conchess Plymate Amsterdam](tools/vintage/rv32/corep4x/conchess.md)
profiles use separate ROMs for 4, 5.5 and 8 MHz. The A2/8 profile follows
CB-Emu's `concams8` configuration.

A card opens the picker: *Recent* (the last
machines and the starred ones), *Strength* (− and + around an Elo, the nearest machines first)
and *Maker*; one row per program, its versions a level down. − and + choose the level, shown with
its pace on the original machine ("Level 3 · 30 s a move"), and the clocks follow that pace, as
on the machine. `--engine` with a MAME set (`mm5`, `supercon`, `fexcelp`…) starts with it;
`--vintage-demo DIR` walks through the picker.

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
  [7013 Korchnoi](tools/vintage/rv32/korchnoi.md) (level 1 with a simulated controller), the GDR's
  Chess-Master, SC 2, both SLC 1 programs and the [LC 80 and Poly-Computer 880](tools/vintage/rv32/u880.md),
  the Soviet Elektronika IM-01 to IM-05 and Debut-M, Elektor's AVR-Max,
  and more. `preferences::VINTAGE` lists them all; `femtochess_core::vintage` gives each one's
  maker, author, year and Elo (Randy's catalogue for PicoChess).
- **Your ROMs**: MAME's sets in `engines/retro/` on the card. The web installer and
  `cargo run -p femtochess-sim --bin femtochess-roms -- FILE|FOLDER|URL [--sd DIR]` put them
  there from whatever you have (a set, a collection, zips within zips); only the files FemtoChess
  knows are kept, each checked by its SHA-256 ([`tools/installer/roms.json`](tools/installer/roms.json)).
  For Sensor Chess, import the base ROM with the Strong Play, Classical Style Super Strong or
  Hyper Modern Super Strong cartridge. The SC6 and Challenger Advanced Chess cartridges each
  work on their own. Importing the Turbo 16K and Conquistador ROMs also installs the 8 MHz
  Companion III and Team-Mate respectively. One CXG Sphinx Royal chip supplies the Royal,
  Supra and Granada sets. The Sphinx Junior needs its own ROM. For the [Saitek OSA
  modules](tools/vintage/README.md#saitek-osa), import Galileo together with Maestro A through D++,
  Analyst C through D++, Brute Force or either [Kasparov SPARC](tools/vintage/sparclite.md)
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
- **The emulation** follows MAME's drivers (BSD-3-Clause) and plays each machine as Sandro
  Ronco's `mame-chessengine` interfaces do (BSD-3-Clause): pieces lifted and put down or squares
  pressed on the emulated board, keys typed, the machine's move read on its LEDs or display, a
  snapshot of the machine at each ply for takebacks. The CPU cores, in `crates/retro/src/cpu/`,
  follow MAME's: 6502 family (NMOS, M6504, G65SC02, R65C02, W65C02S), RCA COSMAC, Fairchild F8,
  Intel MCS-48, 8080 and 8086/V20, Zilog Z8 and Z80, Hitachi HD6301/6303, HMCS40 and HMCS400,
  DEC T-11, Atmel AVR and Fujitsu SPARClite. The 68000 family runs on `rc-m68k`
  (GPL-3.0-or-later). Every CoreP4X firmware build includes the
  [RV32 JIT](tools/vintage/rv32/sram.md) for the 68000 family, H8, H8S, AVR8, SPARClite
  and [ARM2/ARM60](tools/vintage/rv32/arm.md).
  The CPU cores are written for the
  ESP32-P4's RV32IMAFC (no allocation, no 64-bit division or double-precision arithmetic per
  instruction); `femtochess_retro::machines` builds any machine from its set.
- **Levels** are Randy's catalogue for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), measured
  on the emulator where it has none.
- **Tests**: `cargo test --release -p femtochess-retro` plays games with every machine whose ROMs
  are on the card (`$FEMTOCHESS_ROMS` points elsewhere): both sides, every level, takebacks,
  and promotions. `--test machines` checks the reply to 1. e4 for every set. For the SC6, Challenger
  Advanced Chess, the three Sensor Chess cartridges, Companion III and Team-Mate it also checks
  both castlings, en passant and promotions. Only the last two accept a player's choice of rook,
  bishop or knight here. The other five adapters stop following the game on an underpromotion.
  The four [HMCS400 Sphinx machines](tools/vintage/README.md#hmcs400) promote to queens.
  Their tests cover castling, en passant and promotion on the keypad and pressure board.
- **Turochamp 1948** is a port of PyTuroChamp's reconstruction (public domain) that plays the same
  moves (`crates/retro/tests/it/turochamp.tsv`, made by `tools/turochamp/golden.py`); **MicroChess
  1976** is Peter Jennings's original KIM-1 binary (MIT licence, Copyright 1976 Peter Jennings,
  benlo.com) on an emulated KIM-1.

Names and brands (Mephisto, Fidelity, Novag, Saitek, SciSys, CXG and the others) belong to their
owners; FemtoChess is not affiliated with them.

### Maia-3 weights

The human-like engine needs Maia-3 weights, converted to safetensors. The web installer
(`tools/installer/`) puts them on the card (`engines/maia3/`) with the voices and the opening
names, from [jromanghf/femtochess-maia3](https://huggingface.co/jromanghf/femtochess-maia3). To
convert them yourself (Python tooling managed by [uv](https://docs.astral.sh/uv/)):

```sh
cd tools/maia3
uv run python convert.py --model maia3-5m --out ~/.cache/femtochess/maia3-5m.safetensors
```

The simulator looks for them on its card, then in `~/.cache/femtochess` (or
`$FEMTOCHESS_MAIA3_DIR`, where the golden tests look); without them it plays a provisional engine.
`cargo run -p femtochess-sim -- --engine maia3-5m --elo 1100` chooses the engine and its level.

Maia also runs in int8 (#155), for the ESP32-P4's PIE: a quarter of the memory (5.1 MiB of weights
instead of 19.9), matching the human moves as well as in f32. `femtochess-maia3 quantize` makes its
weights file (5.4 MB) from the f32 one; `--engine maia3-5m-int8` plays it (that file, else the f32
one quantized at load). The f32 network stays the default for unbundled builds and custom cards. Its arithmetic, accuracy, memory and
speed: [crates/maia3/README.md](crates/maia3/README.md).

## License

FemtoChess is free software under the GNU General Public License, version 3 or (at your option)
any later version, like PicoChess: see [LICENSE](LICENSE).

The Maia-3 port (`crates/maia3`) follows its reference implementation, CSSLab/maia3, under the
GNU Affero General Public License 3.0 or later ([its LICENSE](crates/maia3/LICENSE)). The
programs that include it, the simulator and the firmware, are therefore distributed under the
AGPL's terms as a whole, which section 13 of both licences allows.

### Third-party credits and licences

| What | From | Terms |
|---|---|---|
| Maia-3 weights | CSSLab, University of Toronto | as published by the authors |
| Slint (the screens) | SixtyFPS GmbH | GPL-3.0 |
| The translations' engine (`crates/i18n`): `fluent-bundle`, `fluent-syntax`, `fluent-langneg`, `intl-memoizer`, `intl_pluralrules` (CLDR's plural rules), `unic-langid` | Project Fluent (Mozilla), Zibi Braniecki and contributors | Apache-2.0 OR MIT |
| Screen fonts (`crates/ui/ui/fonts/`) | Noto (Google Fonts), DejaVu | SIL OFL 1.1; Bitstream Vera licence |
| Voices (`tools/voices` makes them into packs) | PicoChess, recorded by its contributors (Alan Cooper, Christina ten Thij-Mucciaccio, Jan-Niclas Hartl, Luigi Vogliobene, Santiago Torres, DirkJan Dekker and others) | as distributed by PicoChess |
| Opening names | lichess-org/chess-openings | CC0 |
| Opening books | PicoChess | as distributed by PicoChess |
| The CoreP4X's power management and I/O expander drivers (`boards/corep4x/components/m5stack_chips/`), I2C bus tools and clock driver (`boards/corep4x/components/m5stack_tools/`), its bring-up sequence (`boards/corep4x/src/board.rs`), its LCD's and touch panel's set-up (`boards/corep4x/components/m5stack_display/femtochess_display/shim.c`), its sound's set-up (`boards/corep4x/components/femtochess_audio/shim.c`, from the factory firmware's audio tools), and its C6 module's reset (`boards/corep4x/components/femtochess_net/shim.c`) | M5Stack: M5PM1, M5IOE1, the board's factory firmware (M5CoreP4X-UserDemo) | MIT |
| The I2C bus component the CoreP4X's tools use (fetched at build time) | Espressif: esp-iot-solution's `i2c_bus` | Apache-2.0 |
| The CoreP4X's LCD and touch panel drivers (`boards/corep4x/components/m5stack_display/`: `esp_lcd_st7102` with the panel's initialisation sequence, `esp_lcd_touch_cst3xx`) | M5Stack, the board's factory firmware (M5CoreP4X-UserDemo), from Espressif's ST7102 driver and Waveshare's CST3xx driver | Apache-2.0 |
| The touch panel component those drivers use (fetched at build time) | Espressif: esp-bsp's `esp_lcd_touch` | Apache-2.0 |
| The CoreP4X's USB host library and its class and chip drivers (fetched at build time) | Espressif: esp-usb's `usb`, `usb_host_cdc_acm`, `usb_host_cp210x_vcp`, `usb_host_ch34x_vcp`, `usb_host_ftdi_vcp`, `usb_host_hid` | Apache-2.0 |
| The CoreP4X's audio codec driver (the ES8311's, and its I2C and I2S interfaces; fetched at build time) | Espressif: esp-adf's `esp_codec_dev` | Apache-2.0 |
| The CoreP4X Ethernet PHY driver, the link to the C6 module, its Wi-Fi API and mDNS (fetched at build time) | Espressif: `ip101`, `esp_hosted` (esp-hosted-mcu), `esp_wifi_remote` with `wifi_remote_over_eppp`, `eppp_link` and `esp_serial_slave_link`, `mdns` | Apache-2.0 |
| The CoreP4X's Bluetooth LE host (built with ESP-IDF: its `bt` component, host only, over `esp_hosted`'s HCI transport) | Apache Mynewt NimBLE, as Espressif maintains it in ESP-IDF | Apache-2.0 (with parts under the 3-clause BSD licence, its `NOTICE`) |
| The Chessnut boards' Bluetooth name and characteristics (`crates/eboard-proto`'s `chessnut`), and how a board is found, connected and subscribed to (`boards/corep4x/components/femtochess_ble/shim.c`) | PicoChess (`eboard/chessnut/protocol.py`, `eboard/ble_transport.py`); Chessnut's description of its boards' Bluetooth interface (Chessnut_eBoards) | GPL-3.0; the maker's documentation |
| The e-boards' USB IDs and serial settings (`crates/platform/src/usb.rs`) | PicoChess; Chessnut's EasyLinkSDK; cer2nut | GPL-3.0; MIT; GPL-3.0 |
| The Certabo, ChessLink and Chessnut protocols (`crates/eboard-proto`), the move debouncer and the occupancy-only boards' game (`crates/core`: `debounce`, `sentio`), and their tests' recordings | PicoChess (`eboard/`), itself partly from Dominik Schlösser's python-mchess; checked against Chessnut's EasyLinkSDK and the ChessLink protocol's description by Dave Woodfield (python-mchess's `magic-board.md`) | GPL-3.0; MIT; MIT |
