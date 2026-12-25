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
chessboard. [Getting started](docs/book/user/simulator.md)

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
  full strength; and **494 [vintage chess computers](docs/book/user/vintage.md)**, counting different
  program versions. Two are built in; the other 492 need your own ROMs, which FemtoChess does not
  distribute.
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
