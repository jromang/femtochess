# Drivers: sources, bring-up, clock and card

## Sources

M5Stack's factory firmware for this board, on ESP-IDF v6.1 (FemtoChess builds with its bug-fix
release, v6.1.1), under the MIT licence:

- **M5PM1** (power management chip) and **M5IOE1** (I/O expander): M5Stack's own drivers, C++,
  as published, in `components/m5stack_chips/` with their `LICENSE`:
  github.com/m5stack/M5PM1 at `315d2899` (1.0.7) and github.com/m5stack/M5IOE1 at `8401119b`
  (1.0.9). Our `CMakeLists.txt` builds their sources without `espressif/i2c_bus`, which theirs
  require for a mode not used here: they get ESP-IDF's I2C master bus. Their transactions wait
  for ever (`xfer_timeout_ms` -1); `i2c_timeouts.h`, included before their sources, defines in
  place of their I2C functions the same ones with a 100 ms timeout (their headers define them
  only `#ifndef` their names). `shim.cpp` is our thin C interface to their classes (one instance
  each, one function per method used), `src/ffi/chips.rs` its Rust side, every call under a lock.
- **The bus tools and the clock's driver**: `i2c_bus_tools` and `rx8130_tools`, from the factory
  firmware's `components/otool_esp_component` (`otool_i2c_bus`, `otool_ic_rx8130`), as published,
  in `components/m5stack_tools/` with their `LICENSE`; they need `espressif/i2c_bus` (Apache-2.0,
  from Espressif's registry at 1.5.2, the version the factory firmware locks). `shim.cpp` is our
  thin C interface to them, `src/ffi/i2c.rs` and `src/clock.rs` its Rust side.
- **The bring-up** (`src/board.rs`): the order, the pins and the delays of
  github.com/m5stack/M5CoreP4X-UserDemo's `components/m5_corep4_component`
  (`m5_corep4_component.cpp`'s `init()`, `p4_pm1_irq_init()` and setters, `m5_corep4_pinmap.h`)
  and `main/main.cpp`.
- **The SD card** (`src/sdcard.rs`): the settings and the order of the factory firmware's
  `sd_tools` (`otool_sd`) in SPI mode, written with ESP-IDF's calls (the class is not built in).
- **The LCD and the touch panel**: M5Stack's drivers from the factory firmware
  (github.com/m5stack/M5CoreP4X-UserDemo at `2bd4c443`,
  `components/m5_corep4_component/third_party_component/`), under the Apache-2.0
  licence (each `license.txt`), in `components/m5stack_display/`:
  `esp_lcd_st7102` (1.0.0, Espressif's ST7102 driver as M5Stack adapted it to ESP-IDF v6, with
  the panel's initialisation sequence, `st7102_init_cmds` in its header) and
  `esp_lcd_touch_cst3xx` (Waveshare's CST3xx driver as M5Stack extended it to the CST3530).
  FemtoChess checks the I2C transfers and retries transient failures (#228). The touch driver's
  `CMakeLists.txt` leaves out `cst3530_update/`, the chip's firmware images and their updater,
  which FemtoChess does not take (it never updates the chip's firmware). Neither is in Espressif's
  registry. `espressif/esp_lcd_touch` (Apache-2.0) comes from Espressif's registry at 1.2.1, the
  version the factory firmware locks; `espressif/cmake_utilities`, which `esp_lcd_st7102`'s
  `CMakeLists.txt` uses, too. `femtochess_display/shim.c` is our thin C interface to them: the
  factory firmware's `lcd_init()` and `touch_init()`, with its values; `src/ffi/lcd.rs`,
  `src/touch.rs` and `src/display.rs` its Rust side.
- **The USB host and the e-boards**: Espressif's USB host stack from Espressif's registry (esp-usb,
  Apache-2.0), pinned in `components/femtochess_usb/idf_component.yml`: `espressif/usb` 1.6.1 (the
  USB host library, out of ESP-IDF since v6.0), `usb_host_cdc_acm` 2.4.1, `usb_host_cp210x_vcp`
  2.2.0, `usb_host_ch34x_vcp` 2.2.1, `usb_host_ftdi_vcp` 2.1.1 and `usb_host_hid` 1.2.1; they are
  fetched at build time, not in this repository. `femtochess_usb/shim.c` is our thin C interface
  to them; it installs the library as the factory firmware does (`usb_host_lib_task()` of
  `m5_corep4_component.cpp`, `usb_host_background_task()` of `m5_corep4_usb.cpp`) and opens the
  serial devices as ESP-IDF v6.1's CDC host example does (`example_cdc_open()`); `src/usb.rs` is
  its Rust side. The e-boards' USB IDs and settings are a table of the platform's
  (`crates/platform/src/usb.rs`), each entry with its source.
- **The sound**: Espressif's `esp_codec_dev` (esp-adf, Apache-2.0) from Espressif's registry at
  1.5.10, the version the factory firmware locks, pinned in
  `components/femtochess_audio/idf_component.yml` and fetched at build time (the later versions,
  to 1.6.2, add sharing a codec between devices and fix an ADC interface that is off here and
  other chips' drivers). `femtochess_audio/shim.c` is our thin C interface to it: the factory
  firmware's audio set-up (`app_main()`, and its audio tools, `otool_audio` of
  `components/otool_esp_component`, MIT: `audio_system_init()`, `i2s_channel_init()`,
  `i2s_tx_init()`, `es8311_init()`, `set_volume()`, `enable_pa_after_delay()`), with its values;
  `src/audio.rs` is its Rust side.
- **The C6 module and the network**: Espressif's ESP-Hosted (`espressif/esp_hosted`,
  esp-hosted-mcu) and `espressif/esp_wifi_remote` (with what it brings: `wifi_remote_over_eppp`,
  `eppp_link`, `esp_serial_slave_link`), from Espressif's registry (Apache-2.0; `Cargo.toml`'s
  `extra_components`, locked at 2.13.1 and 1.6.5 in `components_esp32p4.lock`, where the factory
  firmware vendors 2.12.9 and 1.4.0), with the factory firmware's SDIO settings
  (`sdkconfig.defaults`). The `espressif/mdns` pin (Apache-2.0) is in the same list. All are fetched at build
  time. `femtochess_net/shim.c` is our thin C interface to ESP-Hosted: the factory firmware's
  `esp_hosted_manual_reset()` (`m5_corep4_component.cpp`, run at the boot by
  `start_esp_hosted_reset_task()` of `main/tools.cpp`), the link, both sides' versions.
  `src/hosted.rs`, `src/net.rs`, `src/wifi.rs`, `src/https.rs` and `src/localnet.rs` are its Rust
  side, with `esp-idf-svc`'s Wi-Fi driver, network interfaces, HTTP client and SNTP; the
  approach (`esp-idf-svc`'s Wi-Fi on top of `esp_wifi_remote`) is the one of
  github.com/lilidm-lab/ESP32-P4-JC4880P443C, from which no code is taken (it has no licence).
- **Bluetooth LE**: ESP-IDF's own NimBLE (its `bt` component, Apache Mynewt NimBLE as Espressif
  maintains it, Apache-2.0; built from ESP-IDF v6.1.1, the host alone,
  `CONFIG_BT_CONTROLLER_DISABLED`) over ESP-Hosted's HCI transport
  (`CONFIG_ESP_HOSTED_ENABLE_BT_NIMBLE`, its VHCI driver). `femtochess_ble/shim.c` is our thin C
  interface to them: the module's controller started and NimBLE set up in the order of
  ESP-Hosted's example for this case (`examples/host_nimble_bleprph_host_only_vhci`, Apache-2.0),
  the Pegasus's GATT service and its advertising, and a Chessnut board as a central, found,
  connected and subscribed to as PicoChess's Bluetooth transport does it
  (`eboard/ble_transport.py`, GPL-3.0). `femtochess_ble/bindgen/esp_bt.h` is an empty header for
  esp-idf-sys's bindings (see [Bluetooth LE](drivers-network.md#bluetooth-le)). `src/ble.rs` is its Rust side. No Rust crate
  for it: `esp32-nimble` does not fit a host-only stack (the same section).

esp-idf-sys tracks the manifest and the local directories in `extra_components`.
Run `cargo build` after editing a component. For a version change, check the
resolved graph in `components_esp32p4.lock`, including transitive dependencies.

## The I2C bus

`src/ffi/i2c.rs`: the factory firmware's `i2c_bus_tools` on port 0 (SDA 11, SCL 9, 400 kHz, internal
pull-ups on), over `espressif/i2c_bus`. Our shim creates ESP-IDF's master bus first with
the same glitch filter (7). The tools find it on their first lookup, avoiding a misleading
uninitialised-port error from ESP-IDF. Each scan registers the chips that answer at 400 kHz
(the clock is used through its device). The master bus's handle (`Bus::handle`, `Board::i2c`)
is shared by M5Stack's power management and expander drivers, `esp_lcd_touch_cst3xx` and
`esp_codec_dev`. Each adds its own devices at their own clock rates (the M5PM1 at 100 kHz,
the M5IOE1 at the clock it answered at). ESP-IDF's driver locks the bus for each transaction
across tasks. M5Stack's chip drivers' transactions give up after 100 ms; `i2c_bus`'s after its
`CONFIG_I2C_MS_TO_WAIT` (200) divided by the tick period, which it passes as milliseconds: 20 ms
at this firmware's 100 Hz tick (200 ms on the factory firmware's 1000 Hz).

The battery worker reads the M5PM1 supply flags at 100 kHz under the power
driver's lock. The 400 kHz scan can find the chip even when reading its
registers at that speed fails. The shim reads the byte directly because
the driver's enum cannot represent simultaneous inputs.

The optional Base Dual 16340 uses the scan handle for address `0x45`.
Check both INA226 identity words before interpreting the measurements.
With Espressif's reserved `0xff` address, the die ID needs a separate
pointer write. Two consecutive `0x5449` values mean the second read
still points at the manufacturer ID. The worker reads the bus and shunt
voltages directly, so it leaves the calibration register untouched.

After identification the worker reads the M5PM1
[`BATT_LVP` register](https://docs.m5stack.com/en/protocol/S021/I2C)
under the power driver's lock. It raises a lower setting to `0x80` (about
3.0 V), verifies the write and preserves a higher setting. This leaves
room for the software countdown at 3.25 V under a slowly falling load.
A sudden voltage drop can still cut power before the countdown ends.

## The bring-up, compared with the factory firmware's

| Step | The factory firmware | FemtoChess |
|---|---|---|
| 1 | `i2c_tools`: the bus at 400 kHz, internal pull-ups, scanned, the chips found registered | the same |
| 2 | `pyb.begin(bus, 0xFF, 400 kHz, polling)`: the expander found among 0x4F, 0x6F, 0x70–0x76, 0x50 | the same call, without interrupt handling (it polls for the card detect's interrupt: card hot-plug is not handled yet) |
| 3 | touch and LCD resets: open-drain outputs, released; L3B rail on, 50 ms; card detect pulled up (and its interrupt) | L3B off for 200 ms before turning it on to reset the SD card on a warm boot, no interrupt |
| 4 | `pm1.begin(bus, 0x6E, 100 kHz)`, watchdog off, LED off | watchdog off, green power LED on |
| 5 | the bus scanned again | the same |
| 6 | single click no longer restarts (it puts the board to sleep instead, in a task), GPIO interrupts masked but the IMU's, system interrupts masked, flags cleared, GPIO 2 interrupt output, GPIO 0 input, the wake-up source read and cleared; a task polls the button | the same registers; no task: a single click of the power button does nothing (double click still switches off) |
| 7 | L3B on (then the C6 module's reset in a task of its own, `start_esp_hosted_reset_task()`); USB-A 5 V off, 200 ms, on; audio power on; amplifier off; LCD power on; Grove power on; USB-C 5 V off, 200 ms, on; charging at 180 mA | the same, in the same order; the C6 module's reset on a thread of its own from step 3 (step 18) |
| 8 | — | the supply logged: source, battery, 5 V input and port voltages, the charge status pin |
| 9 | LCD power, LCD reset (100 ms low, 120 ms), touch reset (100 ms low), then the LCD's and touch panel's set-up and the backlight at 100 % | the power and the resets; the set-up at steps 13 and 14, the backlight at 15 |
| 10 | — | the bus scanned once more, everything powered |
| 11 | the card detect read; `sd_tools` mounts the card in SPI mode at `/sdcard` when present | the same settings (below); mounted even when the expander could not be read |
| 12 | `rtc.init(bus, &device, NC)` on the bus tools' device at 0x32, `initBat()`, `clearIrqFlags()`, its time repaired if needed (`repair_rtc_time_if_needed()`, not among the sources) | the same start; the registers and the time read first, the system's time set from them when they hold a date from 2026 on with neither the lost-time flag (VLF) nor the stop bit; then `initBat()`; the interrupt flags cleared but VLF, kept until the clock is set |
| 13 | (after step 9, before the SD card) `lcd_init()`: the DSI PHY's LDO, the DSI bus, the DBI command interface, the ST7102 panel with two frame buffers, its software reset, its initialisation, display on; the copies into the frame buffer counted | the same, after the clock; the end of each frame counted instead (`on_frame_buf_complete`); skipped without the expander (no power, no reset) |
| 14 | `touch_init()`: the CST3530 on the bus at 0x58, 400 kHz, mirrored in x and y, its interrupt on GPIO 1 (registered by its LVGL port) | the same, each I2C transaction given up after 100 ms (the factory firmware's wait for ever) |
| 15 | 20 ms, the backlight at 100 %, the screen cleared to black (`lcd_clear(false)`), then LVGL turned by 180° | the first frame drawn (turned by 180°) and shown, then the backlight at 100 %; no clearing (the frame buffers start black) |
| 16 | (on demand, for its USB stick, mouse or camera) the USB host library on the high-speed controller (`peripheral_map = BIT0`, level 1 interrupt) and its task, then the class driver | the same library and task, then the CDC-ACM, CP210x, CH34x, FTDI and HID drivers, then the e-board's reader on its own thread (below) |
| 17 | (after step 7, before the LCD) the audio tools' pins; `audio_system_init(bus, I2S_NUM_0, 16 kHz, 32 bits)`: the I2S channels (transmit and receive); `es8311_init(stereo, DAC)`: the transmit channel and the ES8311 through `esp_codec_dev`; `es7210_init(stereo, all microphones, TDM)`; volume 80, record gain 30; the amplifier on 500 ms later (`enable_pa_after_delay(500)`, a task); the microphones' gains | the same for the ES8311, at 24 kHz, the transmit channel alone, after the USB host; no ES7210; the amplifier switched by the sound's thread, before each sound and off after a silence (below) |
| 18 | (before `app_main()`) ESP-Hosted's constructor: the SDMMC host on slot 1 and its tasks; (after L3B on, in a task) `esp_hosted_manual_reset()`: GPIO 42 low 100 ms, high, 1200 ms; (when its Wi-Fi window opens, `wifi_module_init()`) `esp_netif_init()`, the default event loop, the station's interface, `esp_hosted_init()`, `esp_wifi_init()` with more buffers (48 dynamic receive and send, 16 static receive), station mode, its MAC read; (on demand) a scan of up to 32 access points, the country set to `CN` (channels 1–13) | the same constructor and reset (from step 3, on the `radio` thread); then the default event loop, `esp_hosted_connect_to_slave()` and both sides' versions, `esp_wifi_init()` with ESP-IDF's buffers and without the NVS, the station's and the access point's interfaces, station mode, its MAC, mDNS, SNTP (a scan, with ESP-IDF's default country, only when the application asks); waited for after step 17 (below) |
| 19 | — (it does not use Bluetooth) | on the `radio` thread after Wi-Fi's start: the module's Bluetooth controller initialised and enabled (`esp_hosted_bt_controller_init()`, `_enable()`), NimBLE's port, the Pegasus's service, NimBLE's host task and its sync with the controller; waited for and logged after step 18, the advertising started then (below) |

The amplifier is off from step 7 until the first sound (the factory firmware turns it on 500 ms
after its DAC is set up and leaves it on); the sound's thread switches it ([The sound](drivers-io.md#the-sound)), and it is
switched off before the board switches off or restarts. The IMU and the sleep paths are
not used. Power off (`Power::Off`) asks the M5PM1 to cut the power, and falls back to deep sleep
if the board is still powered a second later (as it may be on USB power).

## The clock

`src/clock.rs`: the factory firmware's `rx8130_tools`, the time in UTC. `initBat()` turns the
backup supply's switch and its charging on (control register 1, bits 4 and 5), as the factory
firmware does at every boot. **One correction**, in our shim: `rx8130_tools` writes `tm_mon`
(0–11) to the month register as it is, and the weekday in BCD, where the chip counts months 1–12
and keeps the weekday as one bit a day (Epson's RX8130CE manual; the Linux driver that
`rx8130_tools` cites converts both): its calendar would give February 31 days and December 30.
The shim keeps to the chip: the register's value is the month, and the weekday is written as its
bit. A date the factory firmware wrote therefore reads one month early; a clock FemtoChess set
is right. The application's wall clock, `clock::BoardClock` (`femtochess_platform::WallClock`),
sets the clock and the system's time, and clears the lost-time flag: from the network's time
(SNTP: [The C6 module and the network](drivers-network.md#the-c6-module-and-the-network)), at its first synchronisation and every hour after,
and by hand (Settings › Date and time). The clock keeps UTC; the time zone is the application's
(`[device] time_zone`, read in Rust: no `TZ` is set). Whether the time was set by hand is kept in
the NVS (`clock.hand` in the `femtochess` namespace) until the network's time replaces it.

## The SD card

Use a FAT32 or exFAT volume, either directly on the card or in an MBR partition.
This includes SDXC cards with 128 KiB exFAT clusters. The firmware never formats
the card. Insert it before power-on. Step 11 reports the mounted file system,
capacity and free space.

ESP-IDF 6.1.1 ships FatFs R0.16 with exFAT disabled in `ffconf.h`.
[`femtochess_fatfs`](https://github.com/jromang/femtochess/blob/main/boards/corep4x/components/femtochess_fatfs/CMakeLists.txt) enables it in
the build directory, with one of the [patches to ESP-IDF](https://github.com/jromang/femtochess/blob/main/boards/corep4x/patches/README.md). The driver, VFS and Rust bindings share the same headers
because exFAT changes the layout of FatFs structures. The build checks that
FatFs file sizes are 64 bits. Sector addresses remain 32 bits for the SD driver.
If an incremental build still has the old bindings, touch `sdkconfig.defaults`
and rebuild to rerun ESP-IDF configuration.

After a game run in esp-emu, run `python3 tools/esp-emu/test-cards.py target/esp-emu/run/p4.bin`
from the repository root with `ESP_EMU` set or `esp-emu` on PATH. The test boots
three temporary cards, checks FAT32 and exFAT with dosfstools and exfatprogs,
and verifies that a blank card stays byte-for-byte unchanged.

`src/sdcard.rs`, as the factory firmware's `sd_tools` in SPI mode: SPI3 (its default host; CS 50,
MOSI 7, MISO 8, SCK 10), transfers of 2048 bytes at most, no
internal pull-ups; the SPI bus, then `esp_vfs_fat_sdspi_mount` at `/sdcard`, the bus
freed if it fails; never formatted (its 64 KB allocation unit only serves a format). One
difference: 32 files open at most where `sd_tools` allows 5 (the books, the opening tree, a voice,
the endgame tables, which `shakmaty-syzygy` keeps open once probed, a ROM set, a game being
written). FatFS has long file names (`CONFIG_FATFS_LFN_HEAP`) and takes UTF-8 names
(`CONFIG_FATFS_API_ENCODING_UTF_8`, as Rust's paths are). **Positioned reads work**: ESP-IDF's
FatFS VFS (v6.1, v6.1.1) implements `pread` (`vfs_fat_pread`: a seek, a read and a seek back
under the file system's lock), which std's `FileExt::read_at`, used by the endgame tables (#87),
calls.

**The card's clock is 40 MHz** where `sd_tools` limits it to 20 MHz (#48). Nothing is run beyond its
rating: 40 MHz is within the SD standard's High Speed mode (50 MHz), which ESP-IDF turns on only
when the card says it has it, and is what the P4 allows on pins that go through its GPIO matrix.
The board's traces are the unknown: the card's answer has half the time to come back. So
`sdcard::mount` reads the card's first 512 KB, each block's CRC checked by the driver, and mounts
the card again at 20 MHz after any error, with a warning in the log. The boot log gives the clock
and the speed measured ("at 40000 kHz, read at … KB/s"). From the driver's own figures (some 95 µs
between two blocks of 512 bytes, on another chip), about 1.7 MB/s at 20 MHz and 2.6 MB/s at 40 MHz
are to be expected, **not yet measured on the board**.
Not handled yet: a card inserted or removed while the board runs.
