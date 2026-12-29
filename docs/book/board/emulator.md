# In Espressif's emulator (esp-emu, #190)

Before the board, the whole firmware runs in Espressif's emulator, esp-emu (Apache-2.0,
github.com/espressif/esp-emulator, v1.7.0): the release build's merged image, ROM and bootloader
included, on an emulated ESP32-P4 with 32 MB of PSRAM, and an emulated ESP32-C6 for the radio.
`tools/esp-emu/run.py` runs it headless, plays the user, and sums the [bring-up checklist](bring-up.md) up.

From the repository root, with the [firmware build tools](https://github.com/jromang/femtochess/blob/main/boards/corep4x/README.md#building):

```sh
uv sync --locked --only-group firmware --python 3.12
. .venv/bin/activate
tools/esp-emu/install-esp-emu.sh     # esp-emu 1.7.0, checked against its hash, once
rustup target add wasm32-unknown-unknown
tools/esp-emu/run.py --esp-emu ~/.local/share/femtochess/esp-emu/esp-emu [--pie-check] [--no-radio] \
    [--scenario tutor|game|short|crash|ethernet|update|release] [--release DIR] [--no-int8]
```

It builds the firmware with its `emu` feature (below; with `pie-check` too for `--pie-check`),
the parts, the e-board and the C6's firmware, makes the card image, starts everything, and leaves
in `target/esp-emu/run/`: `summary.txt` (each step of the checklist, then the checks below, `ok` or
`NO`: **a check that fails, or a scenario that does not finish, makes the command fail**),
`p4.log` (the firmware's console), `c6.log`, `ble.log`, `eboard.log`, `frames/` (the screen),
`sound.wav` and `sound-heard.wav` (its non-silent parts), `games/` (the PGN files the firmware
saved on the card), `tutor-frames/` (the tutor's screens, picked by the summary), `card.img`. Its
scenario: `tutor` by default (below), `game` (Play, Start, a game against Maia with a takeback
by hand, the kings in the centre), `short` (Play, Start, one move, its screen and the engine's
answer, on a card without any engine: a minute or two after the builds; CI runs it each week, with
`--no-radio`), `update` (the board's own updates, below: "The updates'
run"), or `release` (a real release installed before it is published, below: "The release's
run"); `--no-int8` leaves Maia's int8 file off the card. A run takes
some 8 to 15 minutes with the builds. Needs, besides the firmware's toolchain: mtools and
`mkfs.vfat`, uv (Bumble, from PyPI), git (Espressif's co-simulation tools, cloned at v1.7.0 into
`~/.cache/femtochess/esp-emu`), and some 300 MB of disk.

What `tools/esp-emu/` holds:

| File | What |
|---|---|
| `run.py` | the command, and what each scenario does |
| `harness/` | the run: two emulators, the parts, the devices on the co-simulation socket, the e-board, the phone, the script, the summary; a module by topic (`processes`, `emulators`, `builds`, `user`, `game`, `tutor`, `play`, `update_run` and `updates`, `release_run` and `release`, `network`, `checks` and the `*_checks` of each scenario, tested by `uv run pytest`, `command`) |
| `make-card.py` | the SD card image: FAT32, 128 MiB (sparse, some 71 MB used): Maia in int8 and in f32 (`--no-int8`: f32 only), Gaia's network, the opening tree (40 MB), the English voice, the default book and `books.ini`, the openings' names, preferences with Maia answering at once (`--tutor`: and the tutor at "Mistakes and players", 10 s a move); the files pinned and checked by SHA-256; `--update PACK.json`: a small card for the updates' scenario instead (the book, the openings' names, PACK.json's files and its record `femtochess/pack.json`, no clock at rest) |
| `parts/` | the board's I2C chips as esp-emu's virtual parts, in Rust (Espressif's `esp-part`, built to WebAssembly): `corep4x-chips` (the M5IOE1 with its revision and its pins' state, the M5PM1 at 5 V, the RX8130CE keeping the time from the PC's, the ES8311's identity, the ES7210, the IMU) and `cst3530`, the touch panel, which `run.py` taps (`part touch input tap:X,Y` on the control channel, in the chip's coordinates: the window's pixel plus one) |
| `frames.py` | the MIPI-DSI panel on the co-simulation socket (Espressif's `dsi-view`), a PNG for each frame that changed |
| `compare.py` | a captured frame against the PC's drawing of the same screen, pixel by pixel in RGB565 |
| `pegasus_central.py` | Bumble's virtual Bluetooth controller for the C6, and a phone on the same link that does what the phone apps do first |
| `build-c6.sh` | the C6's firmware: ESP-Hosted's slave (`network_adapter`) from the `esp_hosted` the firmware builds with (2.13.1), with the firmware's ESP-IDF |
| `install-esp-emu.sh` | esp-emu 1.7.0, checked against the release archive's SHA-256 |

The P4 runs the firmware's USB host stack on port 0. For the game, short and tutor
scenarios, `--usb-device cdc-acm:tcp:127.0.0.1:PORT` connects a full-speed virtual device
with the native e-board's vendor and product IDs. The harness checks enumeration, the
CDC-ACM line settings and the application connection separately. The simulator's
`femtochess-eboard` answers the firmware over that socket. Its pieces move by commands
such as `move e2e4`, `back` and `setup FEN`. With `--real /dev/ttyACM0` it can relay a
physical board's serial bytes. The emulated USB descriptors still belong to the virtual device.

**The `emu` feature** (`src/emu.rs`) is for emulator builds only.
Once online it makes one HTTPS request to a
neutral site (example.com) and one mDNS query. It also checks Web pairing alongside
the Wi-Fi setup and Lichess sign-in pages. The [Ethernet scenario](drivers-network.md#ethernet-223)
repeats these checks after switching to Wi-Fi. For update and release tests, the preferred P4 Ethernet link uses
`10.0.2.0/24` and the C6 uses `10.0.3.0/24`. The P4 reaches the test server on the host at
`http://10.0.2.1:8649` even before Wi-Fi connects. The emulator verifies the manifest using the
release key or the test key. `emu::Mirror` maps the versioned GitHub application URL to that
server so the signed image can be installed before publication. Card assets still use their
real URLs. For the updates' runs, its version is given at build time
(`FEMTOCHESS_EMU_VERSION`) and it can be built to fail at every start (`FEMTOCHESS_EMU_PANIC`). The application's log has a line for each move,
takeback, hint and end of game (`game: …`) and for what the tutor finds (`tutor: …`), which the
script reads to play the engine's moves on the e-board and to know when to move or tap.

**Saving during the card inventory.** With esp-emu 1.7.0, use the production build and
`--scenario game --no-radio --no-build` on a fresh card without a pack record. The daily
check needs a signed manifest. Keep the emulator running until the log reports the time
spent hashing the card. The production build omits the `emu` thread reclamation probe,
so that check has no result. Check the PGN on the card as well as the order of the log lines.

On 29 December 2026 the interval from the last engine move on the board to the saved PGN
was 36.39 s with the application and update tasks at equal priority. With the application
at higher priority it was 0.23 s in both runs. In the longer run the PGN was saved at
23.855 s after boot and the inventory finished at 60.085 s. Hashing took 44.10 s
(44.13 s at equal priority). These are emulated times including the scenario's final
board change. Repeat on the CoreP4X with a populated card, checking that the screen
responds, the PGN can be reopened and the update check finishes.

**The bring-up checklist under esp-emu** (2026-12-17 with `--pie-check`, step 16 retested
on 2026-12-29 with esp-emu 1.7.0).

| Step | Under esp-emu | What stands in for the board | Still for the board |
|---|---|---|---|
| 1, 5, 10. I2C bus | passes: 0x18 0x32 0x40 0x58 0x6A 0x6E 0x6F | the parts (alone on the port: the emulator's own EEPROM at 0x50 then does not answer; without parts it does, and the M5IOE1's driver, which tries 0x50 last, gives up there) | the real chips, the pull-ups, the rails' timing |
| 2, 3. M5IOE1 | passes: UID, firmware `'A'`; every setting read back | `corep4x-chips` | its firmware's real revision |
| 4, 6, 8. M5PM1 | passes: 5 V input 5000 mV, woken by the 5 V input | `corep4x-chips` (its values preloaded) | the supply's real voltages, the battery, the button, the power-off |
| Optional Base Dual 16340 | add `"A179": 1` to the chips part's pins to include the INA226 at 0x45 | 3900 mV and −180 mA with USB-C connected | switch position, current direction and charge termination |
| 7, 9. Rails, resets | passes | `corep4x-chips` records the pins (`part chips state`) | the rails themselves |
| 11. SD card | passes: SPI, CS 50, detected, mounted | `--sd card.img,cs=50` | the card's speed (#48), a real card |
| 12. Clock | passes: the system's time set from it | `corep4x-chips`'s clock, from the PC's time | the chip, its backup supply |
| 13, 15. LCD, backlight | passes: the DSI bus, the DPI panel, the first frame shown | `frames.py`: the frames as the firmware draws them | the panel lit (its initialisation sequence is sent, not obeyed), the pixel clock, underruns |
| 14. Touch | passes: its interrupt works; taps reach the screen (Play, Start; in the tutor's run Home's set-up, Set up a position, Start, Take back, Hint, New game, Gaia, White) | `cst3530` | the real controller's report format and coordinates |
| 16. USB host | enumerates a full-speed device and opens its CDC-ACM port | a virtual USB device backed by TCP | physical boards, cables and power (#47) |
| 17. Sound | passes: ES8311, I2S 0 at 24 kHz; the cues and Maia's moves said, recorded (`--i2s-wav`) | `corep4x-chips`'s ES8311 identity | the codec's analog side, the amplifier, the loudspeaker |
| 18. C6, Wi-Fi | passes: the link up 1.8 s after the reset, 2.13.1 on both sides, a scan; Improv on the USB console joins the emulator's network, DHCP, SNTP sets the clock, HTTPS 200 with the certificate bundle, mDNS | a second esp-emu with ESP-Hosted's slave (`--hosted`, `--hosted-reset-gpio 42`), its access point and user-mode network | the module's own firmware (#50), the antenna, real networks |
| 19. Bluetooth LE | passes: NimBLE in sync with the module's controller, advertising as `PCS-REVII-081500`; a phone connects, subscribes, unlocks the board with the developer key and reads its trademark and pieces | Bumble's controller (`--ble-hci`) and a Bumble central | the C6's real controller and radio, phone apps (#51) |

**USB game, 2026-12-29.** With the `emu` build and `--no-radio`, `--scenario short` passed
39 checks and `--scenario game` passed 42. The host read back 9600 8N1 with DTR and RTS on.
The reader received the trademark and the starting position. After a takeback of 2. d4,
the player played 2. Nf3 and declared a draw by placing the kings in the centre. The PGN
on the virtual card contained `1. e4 e6 2. Nf3 d5 1/2-1/2` and recorded the undo.
With the C6 enabled, the game passed all 52 checks, including Wi-Fi and the phone
reading the board over Bluetooth LE.

The published 0.3.1 image also saved a draw after a takeback, with the C6 disabled.
On the test card without a pack record, the firmware finished checking the installed
files at 59.985 s of emulated time and logged the saved PGN at 60.005 s. Allow for
this scan when timing a run. Only the `emu` build logs the 40-thread memory check.

**Application measurements, 2026-12-17.** The application started in 9 s of emulated time
with Maia's int8 file read (6 s), the PIE's kernels installed before. With `--pie-check`: `PIE
check: all equal (1123 cases, 347926 values)`, both positions' 4355 logits equal, `PIE check:
passed: Maia in int8 runs the board's kernels (installed)`.

**The tutor's run** (`--scenario tutor`, the default; #155, #90; run of 2026-12-17 with
`--pie-check`, 7 minutes with the builds, 150 s of emulated time), **Maia in int8 and Gaia in
memory together**, the tutor at "Mistakes and players", 10 s a move:
- the Ruy Lopez of the tutor's mock-up set up from the screen (Home's "or set up the pieces", "Set
  up a position", Start); `analysis: Gaia built in 3.1s, beside Maia 1500`, the judge's lines to
  depth 10 9 s of emulated time later (`tutor: the judge's lines before 1., depth 10: O-O +0.2,
  d3 +0.1, Nc3 +0.1`; depth 14 some 30 s after that, in another run);
- Bb5?? (`tutor: 1. Bb5: <0.1% of players at 1500 play it (from Maia)`; `tutor: 1. Bb5 ??: +0.2 →
  −4.8 at depth 10, LosesPiece; it stops the game on the tutor's screen`), the tutor's screen, Take
  back, the board set back; O-O, its share in the game's news (`51% of players at 1400–1599 play
  it (from the opening tree)`);
- a hint against Maia (`game: the hint, …`), played: Maia read once in the whole game, never put
  away nor read again;
- New game, Strong, Start: `engine: Gaia, in 53ms` (its network kept), `tutor: its Maia built in
  11.6s, beside Gaia` (11 to 38 s, Gaia working on the same core); 1. e3, 2. Ke2, 3. Ke1, each
  judged by Gaia, the last one's share from the tutor's Maia, played once it is built (`3. Ke1: 18%
  of players at 1500 play it (from Maia)`; after 1. e4 e5 2. Ke2 Nf6, the opening tree has 3. Ke1,
  its share the tree's); the kings in the centre, both games saved with the tutor's marks;
- the PSRAM's lowest free since the boot 5,817 KB, its largest block 3,968 KB at the smallest; the
  internal RAM's lowest 139 KB ([The engines: memory, stacks and load times](memory.md#the-engines-memory-stacks-and-load-times)).

`tutor-frames/` has the tutor's screen, the share in the game's news, the hint and the share from
Maia against Gaia, as the summary finds them after their log lines. With `--no-int8` (the `game`
scenario, without the radio), Maia's f32 file is quantized while it is read: `Maia: no int8 file,
so /sdcard/engines/maia3/maia3-5m.safetensors is quantized to int8 while it is read`, then
`Maia's network in int8 (…)`, Maia built in 19 s of emulated time instead of 6 (its 20.9 MB read
instead of 5.4), and the same PSRAM after it as from the int8 file (24,404 KB free, 24,100 KB at
the lowest while it was read).

**The screen.** The frame buffers are captured as the firmware fills them, turned by 180° for the
panel mounted upside down. The original start screen (`sample::start_of_game`) is the
PC's drawing pixel for pixel, both turned (`cargo run --release -p femtochess-ui --example
start_screen FILE.ppm --turned`) and upright then turned (`compare.py FRAME.png FILE.ppm --turn`):
0 pixels differ either way.

**With ESP-IDF v6.1.1** (#193), the same run gives the same results: every step of the checklist,
the game, the PIE's check (all equal, the kernels' best cycle counts the same), Wi-Fi, SNTP, HTTPS,
mDNS and Bluetooth LE, the same warnings in the log; esp-emu 1.6.0 runs v6.1.1's C, built with the
bit-manipulation instructions, and the C6's slave, rebuilt with v6.1.1. The frames are the same
pixels wherever they show the same thing: Home's bar shows the time, and Maia draws its moves
(temperature 1), so that the game's frames follow its choice. What else differs: emulated time (the
application up in 8.8 s, Maia's file read in 5.8 s, some 0.2 s sooner each), the frame buffers'
addresses in PSRAM (v6.1.1's DPI driver allocates them aligned for the 2D DMA, and what is allocated
before them changed), and both sides' Wi-Fi capabilities, which have WPA3 OWE for a station since
v6.1.1.

**With Zba, Zbb and Zbs in the Rust** (#195; run of 2026-12-18, `--pie-check`, the tutor's
scenario, 7 minutes with the builds), esp-emu 1.6.0 executing them throughout: every step of the
checklist and every check `ok`. The PIE's check all equal (1123 cases, 347926 values), both
positions' 4355 logits equal, `passed`, the PIE's cycle counts the same; the tutor's run the same
(the judge's lines before 1. at depth 10 the same, Bb5's verdict, O-O's share, the hint, Gaia the
opponent, the tutor's Maia and its share, both games saved), Wi-Fi, SNTP, HTTPS, mDNS and
Bluetooth LE. In emulated time, about one cycle an instruction: the judge's depth 10 came 9.3 s
after Gaia was built (9.5 to 9.6 s in three runs before); Maia's pass with the PIE's kernels
291 ms (293), with Rust's 3,467 ms (3,363; [Zba, Zbb and Zbs in the Rust](sizes.md#zba-zbb-and-zbs-in-the-rust-195)); the PSRAM's lowest
free 5,818 KB, its smallest largest block 4,032 KB, the internal RAM's lowest 139 KB.

**With Gaia's P4-B kernels on the PIE** (#83; two runs of 2026-12-18, `--pie-check`, the
tutor's scenario, gaiachess `979ff6dd`, merged unchanged as `555306b2`, some 10 minutes with
the builds):
every step of the checklist and every check `ok`, the new ones too: `Gaia's P4-B kernels on the
PIE installed (#83)`; Gaia's kernels all equal (1570 cases, 95920 values), the rows beyond P4-B's
reach saturated as the TRM says (38 of 16,384 sums); all 9,928 evaluations equal, four searches
to depth 8 the same (56,829 nodes, their best moves), `passed`; Maia's check unchanged (all equal,
4355 logits, 291 ms against 3,467). In emulated time: an evaluation 5,801 cycles with the PIE's
kernels against 66,900 with Rust's (11.5×), a node 6,825 against 32,911 (4.8×); **the judge's
depth 10 came 1.85 and 1.90 s after Gaia was built**, 9.3 s before (Gaia built in 38 ms: the
check had read its network). The tutor's run as before, with a judge that searches deeper in the
same time: its lines before 1. at depth 10 the same (Nc3 +0.2, Nc3 +0.2, d3 +0.1), Bb5's verdict
at depth 10 (−4.9 and −4.7, −4.7 before: the table filled by deeper searches meanwhile), O-O's
share, the hint (Nxe5, Bb3 before), Gaia the opponent, the tutor's Maia built beside it in 7.4 and
7.9 s (10.7 to 12.4 before), its share, the judge at depth 14 before 1. of the game against Gaia
4.7 to 5.6 s after its depth 10, a verdict at depth 14 (10 before); the PSRAM's lowest free 5,707
and 5,708 KB, its smallest largest block 3,968 and 3,776 KB (the check's Gaia reads the network,
which stays, before the application's engines; 5,818 and 4,032 before), the internal RAM's lowest
139 KB.

**The crashes' run** (`--scenario crash`, #278; run of 2026-12-25, some 8 minutes on a busy PC,
without the builds): three boards switched on without the radio, each with a card whose
`emu-fault.txt` makes the `emu` build fail (`src/fault.rs`), left alone until a start has run
for 30 s. `p4-FAULT.log`, `frames-FAULT/`, `card-files-FAULT/logs/crash.txt`:
- **`panic`**: the interface's thread panics 8 s after its first screen. The next start logs the
  message, its line and its thread 2.3 s in, writes them to the card, and Home shows them.
- **`content`**: the application panics while it reads the ROMs, at the first two starts. The third
  leaves the card's content out, in the language of the starts before it, and holds; no firmware is
  put back.
- **`freeze`**: the interface's thread sleeps for ever. The task watchdog restarts the board 45 s
  later, and the next start says that the device had stopped answering.

It cannot show that the real low-power memory keeps its bytes across each kind of reset.

**The updates' run** (`--scenario update`, #58; run of 2026-12-18, some 35 minutes with the
builds): v1 (0.1.0), v2 (0.1.1) and v3 (0.1.2, which panics at every start), each built with `emu`
and `pie-check`, served from the PC as releases signed by the test key, each with a new version of
a card file (`books/emu-card.txt`). In `target/esp-emu/update-run/`: `summary.txt`, `p4.log` (the
sessions' consoles one after the other; `p4-sN.log` each), `frames-sN/`, `boot-after-cut.log`,
the flash below the factory partition at each point of no return and at the next start's first
line (`flash-below-factory-NN.bin`), the factory partition after each install (`factory-*.bin`).
- **Session 1**: v1 finds 0.1.1 by itself, Settings › Updates, Download, Restart to install. Its
  image was saved without our bootloader (espflash's own then gives the chip revisions up to
  v1.99): the install mode refuses it before writing (`the bootloader would not start this image
  on this chip (its chip revisions, error 266): refused`), the board starts v1 again, and the
  application says so. The running image was kept first (`update/previous.bin`, 17.3 s).
- **Session 2**: the right 0.1.1, Check now, Download, Restart to install. The install mode:
  `update/previous.bin` already the running image (1.6 s to check), the image read into PSRAM
  (11.7 s), its manifest (signed by the test key, the board, the size, the SHA-256), an
  application image this chip's bootloader takes (1.4 s), the screen, ready 14.8 s after the
  install mode's start; the flasher: 218 blocks written in 1.7 s and read back in 2.2 s, SHA-256
  equal, 245 frames sent to the panel while it wrote (the bar moves in `frames-s2/`). v2 says
  "Updated from 0.1.0 to 0.1.1" and confirms; the card's file is the release's.
- **Session 3**: 0.1.2 installed the same way (126 blocks), the running 0.1.1 kept first. It
  panics at each start: `last reset Crash(Error), 1`, then `2` (the card's content left out from
  then on, #278), then `3 failed start(s) in a row`; at the third, the rescue: `update/previous.bin` read, checked against its record, written. v2 starts,
  says "0.1.2 failed to start 3 times in a row: back to 0.1.1", and confirms after 30 s.
- **Sessions 4 and 5** (#312, run of 2026-12-26, over Ethernet with `--no-radio`): 0.1.2 downloaded
  once more, and the board switched off as soon as its install is asked for. On the card, release
  0.1.0 then takes its place, signed by the same key. v2 starts, refuses it before it writes anything
  (`the card has firmware 0.1.0 …, not 0.1.2 … that was asked for`), starts again and says so.
- **Session 6**: 0.1.2 once more, and the power cut (`reset` on the control channel) after 16 of
  its 126 blocks (193 in the last run): the factory partition holds v3's first 1,048,576 bytes (16 blocks), then v2's. The
  bootloader, at each start: `Segment 1 0xfffff060-0xfffff0c0 invalid: bad load address range`,
  `Factory app partition is not bootable`, `No bootable app partitions in the partition table`,
  and again (in the same emulator, then in a new one, `boot-after-cut.log`). **The board no longer
  starts: only a reflash over USB, with the web installer, brings it back**, as accepted.
- **Untouched**: the flash below 0x20000 (the bootloader, the table, the NVS, `otadata`,
  `phy_init`, `nvs_keys`) the same at each start's first line as at the point of no return before
  it, the bootloader and the table as flashed throughout; the factory partition, after each
  install, the image installed byte for byte.
- **Measures**: the PSRAM, 31.8 MB free at the install mode's start, 17.7 MB with the 14.3 MB
  image in it, 16.8 MB at the point of no return (the screen's two frames); the update thread's
  stack (32 KB, in PSRAM): at most 12.9 KB used, over HTTP (over HTTPS: the release's run,
  below). The
  emulated times above are not the board's: esp-emu writes its flash at once, where the board's
  flash erases and writes 14 MB in about a minute (to measure on the board, #58).

**The release's run** (`--scenario release --release DIR`, #58; run of 2026-12-18, some 7 minutes
with v1 built, 3.5 minutes of emulated time): a release as `tools/release.sh` leaves it, before it
is published, installed by v1 (0.1.0, `emu` and `pie-check`). The server on the PC serves DIR; the
`emu` build's mirror gives it the release's firmware URL on GitHub. The card holds two of the
release's items with older files (Gaia's network and the French voice's index), in a record of
0.1.0. In `target/esp-emu/run/` by default: `summary.txt`, `p4.log`, `frames-s1/`, the flash
below the factory partition at the point of no return and at the new firmware's first line, the
factory partition after the install, `card-files/`.
- v1 finds 0.2.0 by itself (the signature checked: the release key, or the test key for a dry
  run, which the summary then marks: the command fails), Settings › Updates, Download 17.9 MB: Gaia's network
  (3.2 MB) and the French voice's pack from Hugging Face's CDN over HTTPS (`https: 302 from
  huggingface.co: on to us.aws.cdn.hf.co`), the voice's index through Hugging Face's cache (`https:
  307 from huggingface.co: on to huggingface.co`, the relative redirect ESP-IDF's client refused),
  the firmware from the server on the PC; each file's SHA-256 the manifest's.
- Restart to install: the manifest checked again, the image an application this chip's bootloader
  takes, ready 30 s after the install mode's start; the flasher writes 218 blocks, SHA-256 equal.
- 0.2.0, the plain build (no `emu` line after its start, the USB host at step 16), starts, says
  "Updated from 0.1.0 to 0.2.0" and confirms after 30 s. The factory partition is the release's
  image byte for byte, the bootloader and the table as flashed; the card's files are the
  release's, its record says 0.2.0.
- **The update thread's stack over HTTPS** (32 KB in PSRAM): at most 12.8 KB used, as over plain
  HTTP (mbedTLS keeps its buffers on the heap): no change. The internal RAM's lowest 133 KB, while
  Gaia's network came over HTTPS.
- What it cannot show: the board's own network, radio and flash (esp-emu's user-mode network
  reaches Hugging Face from this PC; its flash writes at once), and the dataset itself, before it
  is published: the board's first release on the board ([Releases](updates.md#releases-how-a-board-finds-them-how-one-is-made-58)) does.

**The SHA accelerator** (#203; the update's and the release's runs of 2026-12-18, the release
folder signed by the test key, as a dry run). [Espressif documents SHA-512 on the P4](https://github.com/espressif/esp-emulator/issues/106#issuecomment-8185434856)
in 1.7.0. The runs used 1.6.0. At each v1 start, all 12 known
answers right on the accelerator (SHA-256 and SHA-512, by blocks and by DMA from PSRAM, and the
test key's signature), so the runs used it for both; every check of both summaries passed (but the
release's "signed by the release key", a dry run's). Emulated times, against `sha2` in the same
build (esp-emu computes the accelerator's hashes at once: its times are not the board's):
- **SHA-256 of 4 MiB in PSRAM**: `sha2` 412 ms (10.2 MB/s), the accelerator 6.4 ms by 64 KiB, 8.3
  ms by 16 KiB, the same digest.
- **The install mode's image** (14.3 MB): read and hashed in 10.31 s, 21.9 ms of it the hash, where
  it took 11.68 s before (`sha2`'s 1.4 s); ready to write 10.7 s after the install mode's start,
  where it was 14.8 s (the running image's check from the flash and the image's appended SHA-256 on
  the accelerator too).
- **A download's hashing**: 50 ms for the 14.3 MB image (`sha2`: some 1.4 s), 6.5 ms for Gaia's
  network (3.2 MB) over HTTPS, beside TLS on the AES accelerator, which shares its lock.
- **One Ed25519 check**: 8.0 ms with either SHA-512 for the 62-byte message (the curve's
  arithmetic is the rest); of a manifest's 20 KB, 12.6 ms with `sha2`'s, 8.0 ms with the
  accelerator's. The release's real manifest (30 KB), with the release key tried before the test
  key: 16 to 20 ms.
- The update thread's stack: at most 14.4 KB of its 32 KB used (12.9 KB before).

**What esp-emu does not tell.** Emulated time is not the board's: esp-emu counts about one cycle an
instruction, without the caches' and the PSRAM's latencies (the GEMM line, a `board-bench` build's, reads 0.10
multiply-adds a cycle; Maia's pass 0.29 s with the PIE, 3.4 s without; Wi-Fi's link 1.8 s after the
reset): none of these is a measure of the board. Physical checks cover USB power and timing, the analog parts (power,
the 5 V rails' current, the loudspeaker), the radio, or the panel's own behaviour.

**What esp-emu lacks for us** (worth a request to Espressif):
- [USB host limitations](https://github.com/espressif/esp-emulator/issues/104#issuecomment-8185305611)
  include hubs, isochronous transfers, operation without DMA and direct USB passthrough.
  The CDC-ACM scenario leaves CP210x, CH34x, FTDI and HID devices untested.
- **Wi-Fi while a Bluetooth central is active on the C6's virtual controller**: with Bumble's phone
  scanning while the station joins, the station joins (WPA3-SAE) but DHCP never answers (`wifi:
  joined`, then no address, `left … (reason 8)` after the firmware's 25 s); with the phone connected
  (12.5 ms interval) while it joins, the join fails (`reason 36`). With no central, or one that
  scans and connects once the station has its address, Wi-Fi works throughout. `run.py` sequences
  them so.
- **Standard input to USB-Serial-JTAG with UART0's output**: with ESP-IDF's default console (UART0,
  USB-Serial-JTAG secondary), `--console auto` sends the standard input to UART0, so Improv on
  USB-Serial-JTAG gets it only with `--console usb-jtag`, which drops UART0's output (the ROM's and
  the bootloader's lines).
- **Wi-Fi's DHCP early after the boot**: built without `--pie-check`, whose check holds the boot
  up some 15 s, the firmware brings the C6 module's link up 4 s after the boot instead of 19; the
  station then joins (WPA3-SAE) but DHCP never answers (three runs of 2026-12-17, the station
  joining 16 or 37 s after the boot, the engines at work or not; `wifi: left … (reason 8)` after
  the firmware's 25 s). With the check, it works throughout. The tutor's run is therefore made
  with `--pie-check`; on the board, the module's own firmware and a real network (#50).
- **The default EEPROM at 0x50** answers on every HP I2C port without parts; a driver that probes
  0x50 (M5Stack's M5IOE1) takes it for a device. A way to leave it out would help register-file
  boards (`--i2c-dev`).
- **The C6 module across a P4 restart** (#58's runs): the P4's reset pulse on GPIO 42
  (`--hosted-reset-gpio 42`) did not restart the C6's emulator, whose ESP-Hosted slave then keeps
  its old session, and the restarted P4's link fails ("Failed to get ESP_Hosted slave transport
  up"); a reset of the C6 on its own control channel brings the link and Bluetooth back, but the
  station, joined, never gets DHCP's answer again. The updates' scenario therefore needs the
  network only in the first start of each emulator pair, and powers the board on again between
  its phases (the flash kept with `--save-state`).
- (Bumble's, not esp-emu's: its link carries no scan response, so the board's name, in the scan
  response, is not seen; and it routes a controller's data by its random address.)
