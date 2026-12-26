# Architecture of the firmware

In the pages of this part, `src/`, `components/`, `sdkconfig.defaults` and the like are in
`boards/corep4x`.

## What it does today

The whole application, `crates/app`, the very code the simulator runs, with every engine linked in
(Maia-3, Gaia, the vintage machines' registry, the provisional engine), the books, the endgame
tables, the voices, the preferences, the games saved on the card and the game in progress kept in
the NVS; and the board's first drivers ([Drivers](drivers.md)): the internal I2C bus, the power management chip and
the I/O expander (M5Stack's drivers), the rails, the SD card, the clock (the factory firmware's
tools), the LCD and the touch panel (M5Stack's drivers), the USB host and the e-boards on its USB-A
port (Espressif's drivers), the sound (the ES8311 codec through Espressif's `esp_codec_dev`, the
amplifier), the C6 module and the network (Espressif's ESP-Hosted and `esp_wifi_remote`: Wi-Fi,
HTTPS, the local network with mDNS, the network's time), Bluetooth LE through the same module
(ESP-IDF's NimBLE over ESP-Hosted's HCI: the Pegasus emulation for phone apps, Chessnut boards),
Improv Serial on the USB console. The firmware has been used to play chess on a physical CoreP4X.
Testing of individual drivers and board combinations is still in progress. What the firmware has no driver for yet is declared absent in its
`Capabilities` (`src/start.rs`), what did not start is declared failed (`Capabilities::failed`),
and the application does without; its screens grey what needs it, with the reason, and keep the
preferences that need it for the next start:

| Missing | Issue | The application |
|---|---|---|
| The USB host, when its start fails (bring-up step 16) | #47 | no e-board link: the board is lost from the start, as one unplugged (#136); the screen says so: "The e-board's USB port did not start" |
| E-boards over Bluetooth but Chessnut's (Square Off, the Pegasus as a board, ChessLink's Bluetooth module) | #138 | not seen: over USB, Chessnut, Certabo and ChessLink boards are read, and Chessnut boards over Bluetooth LE (their protocols from PicoChess, not yet tried on real boards) |
| The sound, when the codec's set-up fails (bring-up step 17) | #49 | silent (`Capabilities::audio_out` false); Sound and voice greyed: "The sound chip did not start" |
| Voice commands (the microphones only record, `src/recorder.rs`) | #104 | no voice commands |
| The C6 module, when its link or its Wi-Fi does not come up (bring-up step 18) | #50 | no Wi-Fi setup. Ethernet can still bring Lichess, updates and remote engines online (#223) |
| Bluetooth LE, when the module's controller does not start or NimBLE does not sync with it (bring-up step 19) | #51 | no Pegasus emulation, no Bluetooth boards (`Capabilities::ble` false) |
| Updating the C6 module's firmware (`firmware/c6-hosted.bin` on the card) | #50, #58 | the module's firmware is the one it came with ([The C6 module and the network](drivers-network.md#the-c6-module-and-the-network)) |
| The LCD, when its set-up fails (bring-up step 13) | #46 | the screen is drawn into memory, the backlight stays off; `Capabilities::screen` is `None` |
| The touch panel, when its set-up fails (step 14) | #46 | no touch reaches the screen; `Screen::touch` is false |
| The clock, until it is set (by the network's time once Ethernet or Wi-Fi has an address, step 18; or by the clock chip kept since) | #160 | the date is unknown: games are saved as `games/game-0001.pgn`… (a counter in the NVS), dated `????.??.??` |
| The SD card, when none is in the slot or it fails to mount | #48 | finds no file: the provisional engine plays, the default preferences, no books, voices nor ROMs; nothing saved (`Capabilities::card`) |

Files are read and written under `/sdcard` with `std::fs`, as the simulator does in its folder.

Every call to ESP-IDF, to our C components and to the assembly is in one module tree, `src/ffi/`:
the raw declarations, and safe functions over them. The compiler refuses `unsafe` elsewhere
(`unsafe_code` in `Cargo.toml`), but in `src/jit.rs`, which enters the code that the vintage
machines' translators emit. The drivers over that tree (`src/usb.rs`, `src/ble.rs`, `src/wifi.rs`…)
decide what to call and what to log; what needs no hardware is in `crates/board-logic`, tested on the
PC.

At boot it starts Improv Serial on the USB console, logs the free heap (internal RAM and PSRAM:
free, lowest, largest block), brings the board up (`src/board.rs`, each step logged: the
[checklist](bring-up.md); from step 3 on, the C6 module on a thread of its own), times the network's blocked matrix
product (#52), checks the drawing (`src/display.rs`: the FemtoChess startup screen, drawn the
right way up into the LCD's hidden frame buffer, its time and its checksum, which `cargo run
--release -p femtochess-ui --example start_screen` prints on the PC: they should match), shows that
screen and turns the backlight on, starts the USB host and the sound's codec, waits for the C6
module (step 18) and its Bluetooth LE (step 19), then starts the application and logs how long it
took (the card read, the first engine built) and the time the first screen took to draw.
The early reports include the heap and each task's stack high-water mark. Once the startup
screen is visible, the standard build logs only free internal RAM and PSRAM at each stage
and once a minute during play.

The optional `stack-report` feature restores detailed diagnostics while the display is active. Under esp-emu
the full report runs every 20 seconds. On the dual-core board, FreeRTOS scans all stacks
in a critical section. A full report with Gaia loaded took about 80 ms, including logging,
and coincided with a white flash. The LCD needs its DMA interrupt roughly every 16 ms.
Use the detailed report for development only.

## Pins and settings

From M5Stack's factory firmware (`m5stack/M5CoreP4X-UserDemo`, ESP-IDF v6.1) and the CoreP4X's
documentation:

| What | Pins |
|---|---|
| C6 module (ESP-Hosted, SDIO slot 1, 4 bits) | CLK 43, CMD 44, D0–D3 45–48, reset 42 |
| Ethernet (P4 EMAC, IP101GRI at address 1) | Reset 52, MDC 31, MDIO 36, RMII clock 32, TX_EN 33, TXD0 41, TXD1 35, CRS_DV 28, RXD0 29, RXD1 30 |
| microSD (SPI mode, so as not to share SDMMC with ESP-Hosted) | CS 50, MOSI LP7, MISO LP8, SCK LP10; power (the L3B rail) and card detect on the M5IOE1 expander |
| Internal I2C, port 0 (touch 0x58, ES8311 0x18, ES7210 0x40, RTC 0x32, IMU 0x6A, M5PM1 0x6E, M5IOE1 0x6F or found by the driver) | SDA LP11, SCL LP9 |
| I2S (ES8311, ES7210) | MCLK LP2, BCLK LP6, LRCK LP4, DAC data LP3, ADC data LP5 |
| Screen (ST7102, MIPI-DSI 2 lanes) | reset, power and backlight on the M5IOE1 expander; touch interrupt LP1 |
| USB host | USB-C host D−/D+ 24/25 (full speed); USB-A host on the high-speed controller and its own UTMI PHY (the factory firmware's `peripheral_map = BIT0`); 5 V outputs on the M5IOE1 expander (USB-A IO2, USB-C IO4) |

The partition table (`partitions.csv`) has one application slot of 15.9 MB (decided on
2026-12-15, #148): the screen's pre-rendered glyphs and the vintage machines do not fit two slots
of 6 MB. After the initial USB installation, the board can download signed updates
over Ethernet or Wi-Fi to the SD card. The installer saves the previous image
before rewriting the application slot (#58). Its partitions have explicit offsets: without them
espflash starts the first one at the table's own address (0x9000), over the table.

## ESP32-P4 cache arbitration during startup

On the CoreP4X (P4 rev 3.2, ESP-IDF 6.1.1), four USB reset logs from different
builds showed a core 0 `Store access fault` at `MEPC 0x4fc1a572`, followed by
an automatic restart. In the display test build the return address resolves to
`prvInitialiseNewTask` while FreeRTOS fills the main task's stack, before
`app_main` and LCD setup. Save the first boot log and the matching ELF when
investigating this. A successful second boot alone hides the original failure.
[ESP-IDF issue 19369](https://github.com/espressif/esp-idf/issues/19369)
reports the same signature. On the dual-core P4, repeated reads by one CPU
can block the other CPU's cache miss indefinitely. We have no bus trace
from the original failures to prove that each one had this cause.

[`femtochess_cache`](https://github.com/jromang/femtochess/tree/main/boards/corep4x/components/femtochess_cache) adapts Espressif's
[December 7 draft, revision 4](https://github.com/espressif/esp-idf/issues/19369#issuecomment-7470582230)
to IDF 6.1.1 and the P4 v3. It applies two of the [patches to ESP-IDF](https://github.com/jromang/femtochess/blob/main/boards/corep4x/patches/README.md)
to copies of five sources in the application's build directory. The SDK checkout
and bootloader stay intact. The build checks the upstream file hashes. Review the
workaround when upgrading IDF and remove it once the SDK provides the fix. Use a fresh Cargo target
directory when changing SDK settings or the component.

* The L1 data cache uses strategy 0 while the two cores start. L1 instruction
  and L2 stay on strategy 2. At entry to the Rust application, after FreeRTOS
  starts, the main task checks both DRAM0 monitors and switches L1 data to
  strategy 2 only if their settings match. To keep strategy 0, build with
  `CONFIG_CACHE_ARBITER_LIVELOCK_FIX=n` in the SDK defaults.
* The P4's ASSIST_DEBUG hardware interrupts a stall after 20,000 CPU cycles
  (50 µs at 400 MHz) without a completed access. The DBUS timeout stays
  enabled at 65,536 cycles. The IRAM handler clears stall events on either
  core and still forwards stack guard faults to the panic handler. When
  interrupts are masked, recovery cannot run. Two NOPs in each IPC polling
  loop reduce contention in this case.
* Light sleep temporarily uses strategy 0. Wake-up restores the monitors
  before restoring the saved strategy.

After building the monitored image, run `python3 tests/cache/run.py target`
in `boards/corep4x`, with `qemu-system-riscv32` installed. It exercises the assembly handler with
256 combinations of simulated status bits and checks register preservation,
stall acknowledgement and stack guard forwarding. QEMU does not model the
hardware contention. See also the [engine measurements](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/README.md#p4-cache-arbiter-check).

To test the early boot window, run the following from `boards/corep4x` in
the IDF Python environment with the **regular game image** installed.
Keep the raw logs private. This resets the board 100 times over USB.

```sh
python check_boot.py --port "$PORT" --count 100 --out target/boot-check
```

Each reset must reach the monitored mode 2 message with a single USB reset
and no panic. The first 99 cycles stop at that message, before mounting
the SD card. The last cycle waits for the application to confirm startup.
The test stops on a failed or incomplete capture.

On 2026-12-19 the P4 v3.2 at 400 MHz passed all 100 USB resets with the
same `vintage-jit` image (10,817,920 application bytes, SHA-256
`537fab0f4b29be1c13efb314f1f2283121f2e8abd962107fe15b6a55560ac420`).
The handover appeared at 1,961–1,970 ms on the boot log clock. The final
boot mounted exFAT, found Gaia, 415 vintage programs and the DGT board,
and confirmed the start. The test did not cycle external power or force
an actual hardware stall.
