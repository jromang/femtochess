# What to buy

The CoreP4X and C6 cost **US$66** together, or **US$75.95** with the optional
battery base, before shipping and taxes. The chessboard, cables and microSD card are separate.

| Part | Price | What it provides |
| --- | ---: | --- |
| [M5Stack CoreP4X Dev Kit · C157](https://shop.m5stack.com/products/m5stack-corep4x-dev-kit-with-2-64-inch-display-esp32-p4) | $59 | ESP32-P4, 2.64-inch 480 × 480 touchscreen, 1 W speaker, two microphones, USB host, 10/100 Ethernet and microSD slot |
| [Stamp-AddOn C6 for P4 · A172](https://shop.m5stack.com/products/stamp-addon-c6-for-p4-module) | $7 | 2.4 GHz Wi-Fi 6 and Bluetooth LE. The P4 has no built-in radio. |
| [M5Stack Base Dual 16340 · A179](https://shop.m5stack.com/products/base-dual-16340-1400-mah) **(optional)** | $9.95 | Includes two rechargeable 700 mAh cells (1,400 mAh total). See [Playing on battery](at-the-board.md#playing-on-battery). |

You'll also need a **FAT32 or exFAT microSD card** and a reader, a **USB-C data cable**
for installation and power, and the USB cable for your chessboard. My DGT board uses
a USB-A to Mini-USB cable. The [CoreP4X](https://docs.m5stack.com/en/core/CoreP4X) also has a
3.7 V battery input (MX1.25-2P).
The speaker handles move announcements. The microphones hear the voice commands.

The battery indicator and charging light have been tested with the A179 on
the CoreP4X. Fit both supplied cells according to the polarity markings.
Switch the base on and charge through the CoreP4X USB-C port. Shut down the
device before switching the base off for storage. Runtime depends on screen
brightness, the engine and the connected chessboard.

## Why this particular board?

The ESP32-P4 has two main RISC-V cores, 16 MB of flash and 32 MB of PSRAM. That gives
the chess engine room to think while the touchscreen responds to you. Its vector
instructions accelerate the arithmetic in both Gaia's NNUE and the 8-bit version of
Maia-3. Both networks fit in memory together, so Gaia can coach you while you play Maia.

I'd like everyone building FemtoChess to be able to follow the same instructions and
share fixes. I plan to support one hardware configuration for as long as M5Stack sells
it, and to choose a successor when it goes out of production. I hope that's many years away.
