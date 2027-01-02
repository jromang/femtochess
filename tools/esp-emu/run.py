#!/usr/bin/env python3
"""FemtoChess's CoreP4X firmware in Espressif's emulator, esp-emu, headless, from boot to a game
(#190): the bring-up checklist of `docs/book/board/bring-up.md` as far as the emulator allows.

  tools/esp-emu/run.py [--esp-emu PATH] [--out DIR] [--seconds N] [--no-radio] [--pie-check]
                       [--test-sound] [--no-build] [--emu-log LEVEL] [--wifi-auth MODE]
                       [--scenario tutor|game|short|crash|ethernet|update|release] [--release DIR]
                       [--no-int8] [--replug | --chessnut]
                       [--genius GEN32.ZIP | --vintage SET.ZIP] [--na3]

What it runs, each process's output in OUT (default: target/esp-emu/run):
- the ESP32-P4: the firmware built with its `emu` feature (`src/emu.rs`), merged as the installer
  flashes it, with 32 MB of PSRAM (`p4.log`); the SD card image on SPI, CS on GPIO 50
  (`make-card.py`, `card.img`); the board's I2C chips as virtual parts (`parts/`, `board.json`):
  the expander, the power management chip, the clock (set to the PC's time), the codec, the ADC,
  the IMU and the touch panel, which the script taps; the screen's frames from the MIPI-DSI panel
  (`frames.py`, `frames/`); the sound from I2S 0 (`sound.wav`, and `sound-heard.wav`, its
  non-silent parts); the e-board on USB (`femtochess-eboard`, `eboard.log`);
- the ESP32-C6, unless `--no-radio`: ESP-Hosted's slave firmware (`network_adapter`, esp_hosted
  2.13.1, as the firmware's host side, built by `build-c6.sh`) on the P4's SDIO slot 1, its reset
  on GPIO 42 (`c6.log`); the emulator's access point and user-mode network (10.0.2.0/24); Google
  Bumble's virtual Bluetooth controller with a phone on the Pegasus emulation
  (`pegasus_central.py`, `ble.log`).

The script plays the user: it joins Wi-Fi from Improv Serial on the USB console (as the installer
does), then plays one of two scenarios on the screen and the e-board, the engine's moves played on
the board as they are announced:
- `tutor` (the default; #155, #90): Maia in int8 and Gaia in memory together, the tutor at
  "Mistakes and players", 10 s a move (`make-card.py --tutor`). Wi-Fi's checks first (with the
  radio); then the tutor's mock-up's Ruy Lopez, on the board from the start, set up from the
  screen (Home's "or set up the pieces", "Set up a position", Start; the log counts its moves
  from 1); once the judge (Gaia beside Maia) sees the position to depth 10, Bb5??, Maia's answer
  left off the board, the tutor's screen, Take back and the board set back; O-O, its players'
  share; a hint (Gaia beside Maia, Maia never read again), played; then New game, Gaia, White, Start: a
  game against Gaia with the tutor's own Maia beside it for the shares, 1. e3, 2. Ke2 and 3. Ke1
  (out of the opening tree), each once the judge sees the position to depth 10, and 3. Ke1, whose
  share is Maia's, once the tutor's Maia is built too (or after five minutes); the result declared
  with the two kings in the centre. The summary picks the frames of the tutor's screens and sums
  the heap's lowest marks up. Some 8 minutes with the builds. With the radio, run it with
  `--pie-check`: without the check's hold at the boot, the emulated station's DHCP never answered
  (`docs/book/board/emulator.md`, "What esp-emu lacks for us").
- `game`: Play then Start, a game against Maia in int8 (a takeback by hand, the result declared
  with the two kings in the centre). With `--replug`, the CDC-ACM device disconnects after the
  first reply. The board keeps its pieces while the firmware reopens the port. The next move
  waits for the game's link to return. The USB side of the bridge writes `serial.log`.
  The ESP-IDF host can log endpoint command errors at disconnect. On the CoreP4X, check
  the port voltage under load, the dump after reconnection and repeated removals during play.
- `short`: Play then Start, one move on the e-board, the screen that shows it, the engine's answer;
  on a card with the preferences alone. The provisional engine plays without downloads.
  Adding `--pie-check` prepares a full card for Gaia and Maia, fetching missing files. With
  `--no-radio`, what CI runs: a minute or two after the builds. With `--chessnut`, a minimal
  USB HID device replays the Air's initial position and e4 from a capture. The checks include
  the real-time command and a non-empty LED command after e4. The HID descriptor is synthetic.
- `crash` (#278): three boards switched on, without the radio, each with a card that makes the `emu`
  firmware fail (`src/fault.rs`): the interface's thread panics once; the card's content
  crashes each start that reads it; the interface's thread stops once. Each is left alone until a
  start holds: the crash told and written to `logs/crash.txt`, the card's content left out at the
  third start and no firmware put back, the watchdog's reset in its period.
- `update` (#58): the board's own updates, end to end. Three firmwares are built (`emu` and
  `pie-check`): v1 (0.1.0), v2 (0.1.1) and v3 (0.1.2, failing at every start), their versions
  given at build time (`FEMTOCHESS_EMU_VERSION`, `FEMTOCHESS_EMU_PANIC`), never in the package;
  each image saved with our bootloader, as a release must be. A server on
  this PC (port 8649, which the emulated network reaches at 10.0.2.1, its gateway) serves
  releases made by `release-tool release` and signed with the test key, each with its
  firmware and a changed card file; the card is small, with that file and its record. Six
  sessions, each a power-on (both emulators started again on the flash the last one saved,
  `--save-state`: under esp-emu the C6 module's network works in the first start of its emulator
  only, `update_session`):
  1. v1 finds release 0.1.1 by itself, its image saved without our bootloader; Settings ›
     Updates opened by taps (the list swiped to its end), Download, Restart to install: the
     install mode refuses it before writing, and v1 says so;
  2. the right 0.1.1 published; Check now, Download, Restart to install: the install mode, the
     flasher; v2 says it was updated and confirms;
  3. release 0.1.2 published; Check now, Download, Restart to install: v3 fails three times, the
     rescue puts v2 back, which says so and confirms;
  4. 0.1.2 downloaded once more, and the board switched off once its install is asked for;
  5. the card given release 0.1.0 meanwhile, as well signed: refused, and v2 says so;
  6. 0.1.2 installed once more, and the power cut (`reset` on the control channel) while the
     flasher writes, after its 16th block; the session ends once the bootloader has found no
     bootable application three times; then the flash, as the cut left it, started in a new
     emulator with its console on UART0, for the bootloader's lines (`boot-after-cut.log`).
  The flash below the factory partition is read at each point of no return and at the next
  start's first line (`read-region`), and the factory partition after each install. Without the
  e-board, the phone, or Bumble.
- `release` (#58, `--release DIR`): a real release, as `tools/release.sh` leaves it in DIR (its
  manifest signed by the release key, the plain build's image), installed before it is published.
  v1 (0.1.0, `emu` and `pie-check`) is the board; the server on this PC serves DIR, and the `emu`
  build serves the releases' dataset from it (`src/emu.rs`, `Mirror`): the release's firmware URL
  on Hugging Face comes from DIR. The card has two of the release's items, Gaia's network and the
  French voice, with older files: the board downloads the release's from Hugging Face itself, over
  HTTPS (its CDN, and its cache's relative redirect). One session: v1 finds the release by itself,
  Download, Restart to install; the install mode checks the manifest (the release key), the
  flasher writes the image; the release's firmware, the plain build, starts, says it was updated,
  and confirms after 30 s. The `emu` build trusts the test key too: a folder signed by it runs (a
  dry run), and the summary then says it is not signed by the release key: that check fails.

`summary.txt` has a line for each check, `ok` or `NO`, and what was seen: each step of the bring-up,
that the scenario was played to its end, that the firmware did not crash, then the scenario's own.
**The command's status is 0 only when every check passed.** A step or a check that needs what the
options left out (the radio, `--pie-check`) is not asked for.

Once the game is over and Wi-Fi's checks are done, the phone looks for the board; at the end the
script reads the games saved on the card, and sums up the heap's lowest marks. With `--pie-check`,
the firmware is built with the `pie-check` feature too (Maia's int8 kernels and Gaia's P4-B kernels
checked at the boot, Maia's passes, Gaia's evaluations and searches after the bring-up);
with `--test-sound`, with the test sound (an A at the boot), whose pitch is measured; with
`--no-int8`, the card holds Maia's f32 file only, which the firmware quantizes while it reads it.

Needs the board's build environment (including the firmware Python group, boards/corep4x/README.md),
esp-emu 1.7.0 (`--esp-emu`, `$ESP_EMU`, or on the PATH; `install-esp-emu.sh` installs it),
Espressif's esp-emulator repository at v1.7.0 for its co-simulation tools (`--emu-tools`, cloned
into the cache otherwise), the firmware's toolchain (`boards/corep4x/README.md`), Rust's
wasm32-unknown-unknown target, mtools and mkfs.vfat, and uv (for Bumble). Every cargo build is
niced, two jobs at most. Emulated time is not the board's: no timing here is the board's.
"""

import pathlib
import sys

sys.path.append(str(pathlib.Path(__file__).resolve().parents[1]))
from harness.command import main

if __name__ == "__main__":
    sys.exit(main(__doc__))
