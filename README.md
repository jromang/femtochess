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
chessboard. To open a CoreP4X on the same network, enable Web on the device and
choose **Open my FemtoChess**. [Getting started](docs/book/user/simulator.md)

To play vintage computers in a UCI chess GUI, see the
[standalone vintage engine](crates/vintage-uci/README.md). MicroChess and Turochamp
are built in. Four more machines work with your own verified ROMs.

<p align="center">
  <img src="docs/screenshots/home.png" width="31%" alt="Home screen with Play, Analyse, Games, Online and Settings">
  <img src="docs/screenshots/reply.png" width="31%" alt="Maia replies to e4 with d5 and shows which pawn to move">
  <img src="docs/screenshots/analysis.png" width="31%" alt="Gaia's candidate lines and opening statistics by player rating">
</p>

*Screenshots from the PC simulator, rendered at the CoreP4X's native 480 × 480 resolution.*

[Try the simulator](docs/book/user/simulator.md) · [Chessboards](docs/book/user/boards.md) ·
[Shopping list](#what-to-buy) · [Installation](#install-on-the-corep4x) ·
[Changelog](CHANGELOG.md) · [Roadmap](docs/book/roadmap.md) · [The book](#the-book)

> **It works on real hardware!** I've already played chess on the CoreP4X.
> There's still plenty to test, especially across different electronic boards and
> phone apps. Feedback from simulator users is welcome too.

**Use a phone or tablet on your local network.** Open **Settings → FemtoChess Web**
on the device or simulator, enable the service and scan its QR code. Follow play,
share a spectator clock, replay PGNs, back up games and repertoires, or import
your vintage ROMs.
Use only a trusted LAN. [Pairing, features and limits](docs/book/user/web.md).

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

## What it does

- **[Opponents](docs/book/user/opponents.md)**: Maia-3, human-like, from 600 to 2600 Elo; Gaia at
  full strength and **597 [vintage opponents](docs/book/user/vintage.md)**, counting different
  program versions. Turochamp and MicroChess are built in. For the others you supply your own ROMs.
- **[At the board](docs/book/user/at-the-board.md)**: clocks, takebacks, spoken moves and an interface
  in six languages, games that resume after a power cut.
- **[Study](docs/book/user/study.md)**: a tutor, analysis, 400,000 puzzles, your opening repertoire,
  endgame tables, your saved games replayed on the board.
- **[Connections](docs/book/user/connect.md)**: Lichess, phone apps over Bluetooth LE, a UCI engine on
  your PC.
- **[Chessboards](docs/book/user/boards.md)**: DGT, Certabo, Tabutronic Sentio, Millennium ChessLink and
  Chessnut; Saitek Renaissance is experimental.

## What to buy

The CoreP4X and C6 cost **US$66** together, before shipping and taxes. The chessboard, cables and
microSD card are separate.

- [M5Stack CoreP4X Dev Kit · C157](https://shop.m5stack.com/products/m5stack-corep4x-dev-kit-with-2-64-inch-display-esp32-p4), $59
- [Stamp-AddOn C6 for P4 · A172](https://shop.m5stack.com/products/stamp-addon-c6-for-p4-module), $7: Wi-Fi and Bluetooth LE

You'll also need a **FAT32 or exFAT microSD card** and a reader, a **USB-C data cable**
for installation and power, and the USB cable for your chessboard.
[The details, and why this board](docs/book/user/shopping.md).

## Install on the CoreP4X

Open the **[web installer](https://jromang.github.io/femtochess/)** in Chrome or Edge on a computer,
connect the CoreP4X's **USB-C debug** port with a data cable, and select **Install FemtoChess**. The same
page prepares the microSD card. [Step by step](docs/book/user/install.md).

## The book

**[Read it online](https://jromang.github.io/femtochess/docs/)**, or here:

| | |
|---|---|
| **User's guide** | [Opponents](docs/book/user/opponents.md) · [At the board](docs/book/user/at-the-board.md) · [Study](docs/book/user/study.md) · [Lichess, phone, PC](docs/book/user/connect.md) · [FemtoChess Web](docs/book/user/web.md) · [Chessboards](docs/book/user/boards.md) · [On a PC](docs/book/user/simulator.md) · [Troubleshooting](docs/book/user/troubleshooting.md) |
| **Developer's guide** | [The simulator](docs/book/developer/simulator.md) and the shared chess code; [ARCHITECTURE.md](ARCHITECTURE.md), [CONTRIBUTING.md](CONTRIBUTING.md), [SECURITY.md](SECURITY.md) |
| **The CoreP4X** | [The crate](boards/corep4x/README.md), [the firmware's architecture](docs/book/board/architecture.md) and the notes that follow it |

[Every page](docs/SUMMARY.md). With [mdBook](https://rust-lang.github.io/mdBook/), `mdbook serve docs`
opens the book in a browser.

## License

FemtoChess is free software under the GNU General Public License, version 3 or (at your option)
any later version, like PicoChess: see [LICENSE](LICENSE).

The Maia-3 port (`crates/maia3`) follows its reference implementation, CSSLab/maia3, under the
GNU Affero General Public License 3.0 or later ([its LICENSE](crates/maia3/LICENSE)). The
programs that include it, the simulator and the firmware, are therefore distributed under the
AGPL's terms as a whole, which section 13 of both licences allows. The rest of their source is
FemtoChess's own, under the GPL.

### Third-party credits and licences

[THIRD_PARTY.md](THIRD_PARTY.md) lists the code and data that come from elsewhere, with their
revisions and licences. FemtoChess owes most to PicoChess (the e-boards' protocols, the voices, the
opening books), MAME and Sandro Ronco (the vintage machines), CSSLab at the University of Toronto
(Maia-3), Slint (the screens), and M5Stack and Espressif (the CoreP4X's drivers).
