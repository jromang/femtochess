# FemtoChess for the M5Stack CoreP4X

The firmware for the M5Stack CoreP4X (ESP32-P4NRW32X, chip revision v3, 16 MB flash, 32 MB
PSRAM) with the Stamp-AddOn C6 (Wi-Fi and Bluetooth LE through ESP-Hosted). Rust with ESP-IDF
(`std`), built for `riscv32imafc-esp-espidf`.

This crate is its own Cargo workspace: it is built for the board, while the repository's main
workspace is built for the PC. The logic crates of `crates/` are shared by path.

## Building

Needs the pinned nightly (`rust-toolchain.toml`, installed by rustup when first used, with
`rust-src`), Python 3, CMake, Ninja, Git, and:

```sh
cargo install --locked ldproxy espflash
```

Then, from this folder:

```sh
cargo build --release
```

The first build clones ESP-IDF (the version is `ESP_IDF_VERSION` in `.cargo/config.toml`) and
installs its tools into `.embuild/`: allow 20 to 30 minutes and a few gigabytes. A change of
`sdkconfig.defaults` is only seen once ESP-IDF's build folder is removed:
`rm -rf target/riscv32imafc-esp-espidf/release/build/esp-idf-sys/`.

## Flashing

With the board's USB-C debug port connected:

```sh
espflash flash --monitor --partition-table partitions.csv --partition-table-offset 0x9000 \
    target/riscv32imafc-esp-espidf/release/femtochess
```

or `cargo run --release`. For everyone else, `tools/installer/` flashes it from a web page.

## Pins and settings

From M5Stack's factory firmware (`m5stack/M5CoreP4X-UserDemo`, ESP-IDF v6.1) and the CoreP4X's
documentation:

| What | Pins |
|---|---|
| C6 module (ESP-Hosted, SDIO slot 1, 4 bits) | CLK 43, CMD 44, D0–D3 45–48, reset 42 |
| microSD (SPI mode, so as not to share SDMMC with ESP-Hosted) | CS 50, MOSI LP7, MISO LP8, SCK LP10; power (the L3B rail) and card detect on the M5IOE1 expander |
| Internal I2C, port 0 (touch 0x58, ES8311 0x18, ES7210 0x40, RTC 0x32, IMU 0x6A, M5PM1 0x6E, M5IOE1 0x6F or found by the driver) | SDA LP11, SCL LP9 |
| I2S (ES8311, ES7210) | MCLK LP2, BCLK LP6, LRCK LP4, DAC data LP3, ADC data LP5 |
| Screen (ST7102, MIPI-DSI 2 lanes) | reset, power and backlight on the M5IOE1 expander; touch interrupt LP1 |
| USB host | USB-C host D−/D+ 24/25 (full speed); USB-A host on the second PHY; 5 V outputs on the M5IOE1 expander |

The partition table (`partitions.csv`) has one application slot of 15.9 MB (decided on
2026-12-15, #148): the screen's pre-rendered glyphs and the vintage machines do not fit two slots
of 6 MB. Updating from the SD card or over Wi-Fi without a second slot is for #58 to design (a
small recovery application, or the application run from PSRAM while it rewrites the flash);
until then the firmware is flashed over USB. Its partitions have explicit offsets: without them
espflash starts the first one at the table's own address (0x9000), over the table.

## What it does today

The whole application, `crates/app`, the very code the simulator runs, with every engine linked
in (Maia-3, Gaia, the vintage machines' registry, the provisional engine), the books, the endgame
tables, the voices, the preferences, the games saved on the card and the game in progress kept in
the NVS; and the board's first drivers (below): the internal I2C bus, the power management chip
and the I/O expander (M5Stack's drivers), the rails, the SD card, the clock (the factory
firmware's tools), the LCD and the touch panel (M5Stack's drivers). **None of it has run on a
board yet** (the board has not arrived): it compiles, and follows M5Stack's factory firmware step
by step. What the firmware has no driver for yet is declared absent in its `Capabilities`
(`src/main.rs`) and the application does without:

| Missing | Issue | The application |
|---|---|---|
| E-board over USB host | #47 | the board is lost from the start, as one unplugged (#136): the screen says so |
| Sound (ES8311) | #49 | silent |
| Wi-Fi (C6 through ESP-Hosted) | #50 | no Lichess, no Wi-Fi set-up, no computer of the network |
| Bluetooth LE | #51 | no Pegasus emulation |
| The LCD, when its set-up fails (bring-up step 13) | #46 | the screen is drawn into memory, the backlight stays off; `Capabilities::screen` is `None` |
| The touch panel, when its set-up fails (step 14) | #46 | no touch reaches the screen; `Screen::touch` is false |
| The clock, until it is set (none yet: the network's time #50, the phone's page) | #160 | the date is unknown: games are saved as `games/game-0001.pgn`… (a counter in the NVS), dated `????.??.??` |
| The SD card, when none is in the slot or it fails to mount | #48 | finds no file: the provisional engine plays, the default preferences, no books, voices nor ROMs; nothing saved (`Capabilities::card`) |

Files are read and written under `/sdcard` with `std::fs`, as the simulator does in its folder.

At boot it logs the free heap (internal RAM and PSRAM: free, lowest, largest block), brings the
board up (`src/board.rs`, each step logged: the checklist below), times the network's blocked
matrix product (#52), checks the drawing (`src/display.rs`: the screen of a game about to start,
drawn the right way up into the LCD's hidden frame buffer, its time and its checksum, which
`cargo run --release -p femtochess-ui --example start_screen` prints on the PC: they should
match), shows that screen and turns the backlight on, then starts the application and logs how
long it took (the card read, the first engine built), the time the first screen took to draw, the
heap and the stacks' high-water marks; the heap and the stacks again every minute.

### Threads

| Thread | Core | Priority | Stack |
|---|---|---|---|
| `main` | | | ESP-IDF's main task (`CONFIG_ESP_MAIN_TASK_STACK_SIZE`, 16 KB): starts `app` and waits |
| `app`: the screen, the session, the card, the engines built | 0 | 5 | 96 KB, internal RAM |
| `engine`: each engine's searches (and the analysing Gaia's) | 1 | 1 | 64 KB, internal RAM |

`src/tasks.rs` starts them through ESP-IDF's pthread settings (`ThreadSpawnConfiguration`). The
sizes are guesses until the board reports its high-water marks. Gaia's own search threads are
started by `gaiachess` when Gaia is built, on the `app` thread, with ESP-IDF's defaults (no core
of their own). An engine at work starves the second core's idle task: the task watchdog will
complain while Gaia thinks or a vintage machine runs in real time, unless its check of that core
is turned off (`CONFIG_ESP_TASK_WDT_CHECK_IDLE_TASK_CPU1`).

### The NVS

The game in progress is kept in the NVS (namespace `femtochess`, `platform::Store`), each write
whole or not at all. The secrets (the Lichess token, the Wi-Fi passwords, the computers' tokens)
are in a namespace of their own, `secrets`, **unencrypted, by decision of 2026-12-15**: NVS
encryption needs flash encryption or an HMAC key in eFuses, which this firmware never turns on.
They never go to the SD card or to the logs. The `nvs_keys` partition stays, unused. Keys longer
than the NVS's 15 characters are hashed (`src/nvs.rs`).

### Size

The application image weighs 12.37 MB, 74.3 % of the 15.9 MB partition (`espflash save-image
--chip esp32p4 --flash-size 16mb --partition-table partitions.csv --partition-table-offset 0x9000
target/riscv32imafc-esp-espidf/release/femtochess app.bin` prints it); it was 9.25 MB before the
application came in (#152), 12.14 MB before the first drivers (ESP-IDF's FAT, SD and SPI drivers
take some 48 KB of code, M5Stack's chip drivers and our interface 19 KB, the bus tools, the
clock's driver and `i2c_bus` about 13 KB, the rest is their strings and the bring-up), 12.30 MB
before the LCD and the touch panel (77 KB more: ESP-IDF's MIPI-DSI panel driver and its DMA, the
LDO, the ST7102's and the touch panel's drivers, `esp_lcd_touch` and our interface take about
24 KB of code and data, the rest is their strings, ESP-IDF's DSI and clock layers, and the Rust of
the screen and the bring-up). From the symbols' sizes, roughly: the screen 5.8 MB as before (4.64 MB
of pre-rendered glyphs, six fonts, 378 characters each as signed distance fields of 72 px; the
code generated from the `.slint` files; Slint itself), the vintage machines 2.1 MB
(`femtochess-retro` 1.55 MB, the 68k cores 0.55 MB), Gaia 1.25 MB (built at `opt-level = 3`, only
40 KB more than at `"s"`; 1.05 MB of it precomputed tables, the rooks' magic attack table alone
800 KB), shakmaty 0.79 MB (its attack tables), the application itself 0.11 MB. The emulated
e-board's window, compiled with the UI, is left out by the linker. Static RAM is 32 KB
(`.dram0.data` and `.dram0.bss`): the `bss` that `riscv32-esp-elf-size` prints is mostly
`.flash_rodata_dummy`, an address range, not RAM. See `crates/ui`'s documentation for what would
make the glyphs smaller.

## The drivers

### Sources

M5Stack's factory firmware for this board, on the same ESP-IDF v6.1, under the MIT licence:

- **M5PM1** (power management chip) and **M5IOE1** (I/O expander): M5Stack's own drivers, C++,
  as published, in `components/m5stack_chips/` with their `LICENSE`:
  github.com/m5stack/M5PM1 at `315d2899` (1.0.7) and github.com/m5stack/M5IOE1 at `8401119b`
  (1.0.9). Our `CMakeLists.txt` builds their sources without `espressif/i2c_bus`, which theirs
  require for a mode not used here: they get ESP-IDF's I2C master bus. Their transactions wait
  for ever (`xfer_timeout_ms` -1); `i2c_timeouts.h`, included before their sources, defines in
  place of their I2C functions the same ones with a 100 ms timeout (their headers define them
  only `#ifndef` their names). `shim.cpp` is our thin C interface to their classes (one instance
  each, one function per method used), `src/chips.rs` its Rust side, every call under a lock.
- **The bus tools and the clock's driver**: `i2c_bus_tools` and `rx8130_tools`, from the factory
  firmware's `components/otool_esp_component` (`otool_i2c_bus`, `otool_ic_rx8130`), as published,
  in `components/m5stack_tools/` with their `LICENSE`; they need `espressif/i2c_bus` (Apache-2.0,
  from Espressif's registry at 1.5.2, the version the factory firmware locks). `shim.cpp` is our
  thin C interface to them, `src/i2c.rs` and `src/clock.rs` its Rust side.
- **The bring-up** (`src/board.rs`): the order, the pins and the delays of
  github.com/m5stack/M5CoreP4X-UserDemo's `components/m5_corep4_component`
  (`m5_corep4_component.cpp`'s `init()`, `p4_pm1_irq_init()` and setters, `m5_corep4_pinmap.h`)
  and `main/main.cpp`.
- **The SD card** (`src/sdcard.rs`): the settings and the order of the factory firmware's
  `sd_tools` (`otool_sd`) in SPI mode, written with ESP-IDF's calls (the class is not built in).
- **The LCD and the touch panel**: M5Stack's drivers from the factory firmware
  (github.com/m5stack/M5CoreP4X-UserDemo at `2bd4c443`,
  `components/m5_corep4_component/third_party_component/`), as published, under the Apache-2.0
  licence (each `license.txt`), in `components/m5stack_display/`:
  `esp_lcd_st7102` (1.0.0, Espressif's ST7102 driver as M5Stack adapted it to ESP-IDF v6, with
  the panel's initialisation sequence, `st7102_init_cmds` in its header) and
  `esp_lcd_touch_cst3xx` (Waveshare's CST3xx driver as M5Stack extended it to the CST3530); its
  `CMakeLists.txt` leaves out `cst3530_update/`, the chip's firmware images and their updater,
  which FemtoChess does not take (it never updates the chip's firmware). Neither is in Espressif's
  registry. `espressif/esp_lcd_touch` (Apache-2.0) comes from Espressif's registry at 1.2.1, the
  version the factory firmware locks; `espressif/cmake_utilities`, which `esp_lcd_st7102`'s
  `CMakeLists.txt` uses, too. `femtochess_display/shim.c` is our thin C interface to them: the
  factory firmware's `lcd_init()` and `touch_init()`, with its values; `src/lcd.rs`,
  `src/touch.rs` and `src/display.rs` its Rust side.

esp-idf-sys builds the C components again only when its build script runs again, which a change
of `sdkconfig.defaults` triggers: after editing a file of `components/`, `touch sdkconfig.defaults`
before `cargo build`.

### The I2C bus

`src/i2c.rs`: the factory firmware's `i2c_bus_tools` on port 0 (SDA 11, SCL 9, 400 kHz, internal
pull-ups on), over `espressif/i2c_bus`, which creates ESP-IDF's I2C master bus (glitch filter 7);
each scan registers the chips that answer at 400 kHz (the clock is used through its device). The
master bus's handle (`Bus::handle`, `Board::i2c`) is what the C drivers take: M5Stack's power
management and expander drivers now, `esp_lcd_touch_cst3xx` and `esp_codec_dev` later. Each adds
its own devices to it, each at its own clock (the M5PM1 at 100 kHz, the M5IOE1 at the clock it
answered at); ESP-IDF's driver takes the bus's lock for every transaction, so they may run from
different tasks. M5Stack's chip drivers' transactions give up after 100 ms; `i2c_bus`'s after its
`CONFIG_I2C_MS_TO_WAIT` (200) divided by the tick period, which it passes as milliseconds: 20 ms
at this firmware's 100 Hz tick (200 ms on the factory firmware's 1000 Hz).

### The bring-up, compared with the factory firmware's

| Step | The factory firmware | FemtoChess |
|---|---|---|
| 1 | `i2c_tools`: the bus at 400 kHz, internal pull-ups, scanned, the chips found registered | the same |
| 2 | `pyb.begin(bus, 0xFF, 400 kHz, polling)`: the expander found among 0x4F, 0x6F, 0x70–0x76, 0x50 | the same call, without interrupt handling (it polls for the card detect's interrupt: card hot-plug is not handled yet) |
| 3 | touch and LCD resets: open-drain outputs, released; L3B rail on, 50 ms; card detect pulled up (and its interrupt) | the same, no interrupt |
| 4 | `pm1.begin(bus, 0x6E, 100 kHz)`, watchdog off, LED off | the same |
| 5 | the bus scanned again | the same |
| 6 | single click no longer restarts (it puts the board to sleep instead, in a task), GPIO interrupts masked but the IMU's, system interrupts masked, flags cleared, GPIO 2 interrupt output, GPIO 0 input, the wake-up source read and cleared; a task polls the button | the same registers; no task: a single click of the power button does nothing (double click still switches off) |
| 7 | L3B on; USB-A 5 V off, 200 ms, on; audio power on; amplifier off; LCD power on; Grove power on; USB-C 5 V off, 200 ms, on; charging at 180 mA | the same, in the same order; the C6 module's reset is ESP-Hosted's |
| 8 | — | the supply logged: source, battery, 5 V input and port voltages, the charge status pin |
| 9 | LCD power, LCD reset (100 ms low, 120 ms), touch reset (100 ms low), then the LCD's and touch panel's set-up and the backlight at 100 % | the power and the resets; the set-up at steps 13 and 14, the backlight at 15 |
| 10 | — | the bus scanned once more, everything powered |
| 11 | the card detect read; `sd_tools` mounts the card in SPI mode at `/sdcard` when present | the same settings (below); mounted even when the expander could not be read |
| 12 | `rtc.init(bus, &device, NC)` on the bus tools' device at 0x32, `initBat()`, `clearIrqFlags()`, its time repaired if needed (`repair_rtc_time_if_needed()`, not among the sources) | the same start; the registers and the time read first, the system's time set from them when they hold a date from 2026 on with neither the lost-time flag (VLF) nor the stop bit; then `initBat()`; the interrupt flags cleared but VLF, kept until the clock is set |
| 13 | (after step 9, before the SD card) `lcd_init()`: the DSI PHY's LDO, the DSI bus, the DBI command interface, the ST7102 panel with two frame buffers, its software reset, its initialisation, display on; the copies into the frame buffer counted | the same, after the clock; the end of each frame counted instead (`on_frame_buf_complete`); skipped without the expander (no power, no reset) |
| 14 | `touch_init()`: the CST3530 on the bus at 0x58, 400 kHz, mirrored in x and y, its interrupt on GPIO 1 (registered by its LVGL port) | the same, each I2C transaction given up after 100 ms (the factory firmware's wait for ever) |
| 15 | 20 ms, the backlight at 100 %, the screen cleared to black (`lcd_clear(false)`), then LVGL turned by 180° | the first frame drawn (turned by 180°) and shown, then the backlight at 100 %; no clearing (the frame buffers start black) |

The amplifier stays off until the sound's driver (#49): the factory firmware turns it on 500 ms
after its DAC is set up (`Board::set_amplifier`). Ethernet, the IMU and the sleep paths are not
used. Power off (`Power::Off`) asks the M5PM1 to cut the power, and falls back to deep sleep if
the board is still powered a second later (as it may be on USB power).

### The clock

`src/clock.rs`: the factory firmware's `rx8130_tools`, the time in UTC. `initBat()` turns the
backup supply's switch and its charging on (control register 1, bits 4 and 5), as the factory
firmware does at every boot. **One correction**, in our shim: `rx8130_tools` writes `tm_mon`
(0–11) to the month register as it is, and the weekday in BCD, where the chip counts months 1–12
and keeps the weekday as one bit a day (Epson's RX8130CE manual; the Linux driver that
`rx8130_tools` cites converts both): its calendar would give February 31 days and December 30.
The shim keeps to the chip: the register's value is the month, and the weekday is written as its
bit. A date the factory firmware wrote therefore reads one month early; a clock FemtoChess set
is right. `Board::set_clock` (for the network's time, #50, or the phone's page) sets the clock and
the system's time, and clears the lost-time flag.

### The SD card

`src/sdcard.rs`, as the factory firmware's `sd_tools` in SPI mode: SPI3 (its default host; CS 50,
MOSI 7, MISO 8, SCK 10), transfers of 2048 bytes at most, `SDSPI_HOST_DEFAULT()` limited to
20 MHz, no internal pull-ups; the SPI bus, then `esp_vfs_fat_sdspi_mount` at `/sdcard`, the bus
freed if it fails; never formatted (its 64 KB allocation unit only serves a format). One
difference: 32 files open at most where `sd_tools` allows 5 (the books, the opening tree, a voice,
the endgame tables, which `shakmaty-syzygy` keeps open once probed, a ROM set, a game being
written). FatFS has long file names (`CONFIG_FATFS_LFN_HEAP`) and takes UTF-8 names
(`CONFIG_FATFS_API_ENCODING_UTF_8`, as Rust's paths are). **Positioned reads work**: ESP-IDF
v6.1's FatFS VFS implements `pread` (`vfs_fat_pread`: a seek, a read and a seek back under the
file system's lock), which std's `FileExt::read_at`, used by the endgame tables (#87), calls.
Not handled yet: a card inserted or removed while the board runs.

### The screen

`src/lcd.rs`, `src/display.rs` and `src/touch.rs`, over `components/m5stack_display/`, as the
factory firmware's `lcd_init()` and `touch_init()` with the values of its
`m5_corep4_component.h`:

- **The LCD**: the MIPI DSI PHY powered by the chip's LDO channel 3 at 2500 mV; the DSI bus with
  2 data lanes at 700 Mbps; the commands through the DBI interface (8-bit commands and
  parameters); the DPI panel, 480 × 480 in RGB565, its pixel clock 24 MHz from the default source
  (PLL_F240M), its timings hsync 2, back porch 40, front porch 40, vsync 4, back porch 8, front
  porch 200 (562 × 692 with the blanking: 61.7 frames a second), two frame buffers in PSRAM; the
  ST7102's driver with M5Stack's initialisation sequence in video mode (the DPI's stream started
  before the sequence), RGB order, 16 bits a pixel, its reset by command (its reset line is the
  expander's, step 9); display on. The frame buffers start black, the backlight off.
- **Feeding the panel** (#153): Slint draws straight into the DPI driver's frame buffers. The
  driver streams one to the panel without pause; Slint draws into the other with its swapped
  buffers (`RepaintBufferType::SwappedBuffers`: only what changed since that buffer was last
  drawn, this frame's changes and the previous one's), which is then shown from the end of the
  frame being sent (`esp_lcd_panel_draw_bitmap` given the driver's own buffer copies nothing: it
  writes the cache back and points the DMA at it). Drawing into a frame of our own and copying what
  changed through the 2D DMA (`esp_lcd_dpi_panel_enable_dma2d`, ESP-IDF v6.1's form of
  `use_dma2d`) would take a third frame (450 KB more), the copy's PSRAM traffic, and would tear
  unless both frame buffers were kept as well. No tearing here: a buffer is shown only once drawn,
  and drawn only once the DMA has left it (two frame ends after the switch, `Lcd::wait_frames`;
  the application's tick, 50 ms, leaves time for three). What remains: while the DMA's interrupt
  is held off by a flash write (the NVS's game in progress, after each move; the factory firmware
  is the same), the DMA restarts late and a frame may be missed, or underrun (the driver logs it).
  `CONFIG_LCD_DSI_ISR_CACHE_SAFE` would keep it running (our callback is in IRAM for it) at the
  cost of the driver's interrupt code in IRAM.
- **Orientation**: the factory firmware turns its UI by 180° (`set_lvgl_rotation(
  LV_DISPLAY_ROTATION_180)`, LVGL turning each frame in software), over the initialisation
  sequence's own `MADCTL` (0x36 = `0b11`). Slint draws each frame turned by 180°
  (`display::UPSIDE_DOWN`), at no cost; turned, a few glyphs' pixels round differently, so the
  boot's check frame is drawn the right way up, for its checksum to be the PC's. The touches are
  turned the same way: the driver mirrors x and y (`x_max − x` on 480), then they are turned as
  LVGL turns its pointer (`479 − x`): together, the chip's own coordinates less one. If the screen
  reads upside down, `UPSIDE_DOWN` turns both the frames and the touches.
- **The touch panel**: read at the application's ticks (every 50 ms) when its interrupt says it
  has a report, and at every tick while a finger is down; until its interrupt has announced a
  finger put down, at every tick, so that it works even without it (the log says which). Its first finger, as the factory
  firmware's LVGL port: pressed, moved, released (then the pointer gone, as on a touch screen),
  in the window's coordinates (the scale is 1), so that a tap, a long press and a drag reach the
  sliders and the lists. Each I2C transaction gives up after 100 ms.
- **Memory**: the two frame buffers take 900 KB of PSRAM (2 × 480 × 480 × 2 bytes, the design's
  budget); there is no frame of ours besides (without the LCD, one of 450 KB).

### Bring-up checklist

Flash (`cargo run --release` or `espflash flash --monitor …`, above) and read the log. Each step
logs `bring-up n/12 …`, `FAILED` or `skipped`; M5Stack's drivers and tools log their own lines in
between (`M5PM1`, `M5IOE1`, `i2c_bus_tools`, `i2c_bus` tags: addresses found and tried, versions,
each pin set and read back).

1. **I2C bus**: the addresses found, `0x32 0x6E 0x6F` and more (the others once their rails are
   up, step 10). `FAILED` or `nothing`: the bus itself; check SDA 11 and SCL 9, the pull-ups, a
   chip holding a line low.
2. **I/O expander M5IOE1**: its UID and firmware letter (`'A'` at 0x6F–0x76). `FAILED` with
   "rule violation"/I2C errors: its address and revision (the driver's log lists the addresses it
   tried); without it, steps 3, 7 and 9 are skipped and the card is mounted blind.
3. **Expander's first settings**: a failure names the pin; the driver reads each setting back.
4. **Power management M5PM1**: id, model, hardware, firmware; watchdog and LED off. `FAILED`: it
   answers at 0x6E only after a wake-up; the driver retries after 800 ms and at 400 kHz.
5. **I2C bus scanned again**.
6. **M5PM1 interrupts** and what woke it ("power button", "5 V input plugged", or "first
   power-on").
7. **Rails**: then the USB-A port has 5 V (the e-board's port, #47), the LCD, audio and Grove
   rails are on, the amplifier off. A failure names the rail.
8. **Supply**: on USB, "from the 5 V input" and about 5000 mV; the battery's voltage if one is
   connected. The charge status pin's meaning is to be found (the factory firmware never reads
   it).
9. **LCD and touch panel**: the reset pulses done; the screen stays dark until step 15.
10. **I2C bus, rails up**: `0x18` (ES8311), `0x40` (ES7210), `0x58` (touch), `0x6A` (IMU) should be
    there now.
11. **SD card**: "none in the slot", or its name, size, clock and free space. `FAILED` with a
    card in: `ESP_ERR_TIMEOUT` or `0x107` (no answer: its power, the L3B rail of step 3, or its
    pins), `ESP_FAIL` (no FAT file system: the card is never formatted, format it on a PC as
    FAT32). Then the application's log says what it found on the card (preferences, openings,
    books, voices, ROMs, endgame tables, the engine built).
12. **Clock RX8130CE**: the date in its registers and what was done with it: "the system's time
    set from it" (the games are then dated), "it LOST its time (VLF set)", "STOPPED", or "never
    set (before 2026)"; then its flags, control register and backup control register before and
    after `initBat()` (bits 4 and 5 set after). `FAILED` with `ESP_ERR_NOT_FOUND`: no chip at
    0x32 in the scans of steps 1 and 5. A month off by one: a date the factory firmware wrote
    (see the clock, above).
13. **LCD ST7102 (MIPI-DSI)**: 480×480 RGB565, 2 lanes at 700 Mbps, 24 MHz, 61.7 frames a
    second, LDO 3 at 2500 mV, and the two frame buffers' addresses; the driver logs `st7102:
    version: 1.0.0`. `FAILED` names the step and what to suspect: the LDO (channel 3 taken, or
    not this chip revision), the DSI bus (the PHY's PLL, the lane rate), the DPI panel (900 KB of
    DMA-capable PSRAM, the DMA channel, the pixel clock). The commands over DSI are not
    acknowledged: a dead link mostly passes here, and shows at step 15. `skipped`: no expander
    (step 2), so neither power nor reset.
14. **Touch panel CST3530**: the driver's lines (`CST3XX`: channels, resolution, 480 × 480
    expected, project, chip and firmware ids) and the interrupt line's level, "high (idle)".
    `FAILED` at "its driver" with an I2C error: the chip does not answer at 0x58 (the line says
    whether 0x58 answered step 10's scan): its power (L3B, step 3), its reset (step 9). Then, at
    the first touch, "its interrupt works (GPIO 1)", or "a finger found without the interrupt":
    GPIO 1 is not seen (its pull-up, the pin), and the panel is read at every tick, which works.
15. **Backlight**: "the first frame drawn and shown in … (N frames sent since the LCD's start);
    backlight on": the screen lights with a game about to start, the right way up, then the
    application's first screen replaces it. Before it, the check: "the start screen … drawn in …,
    checksum …", to compare with the PC's (`cargo run --release -p femtochess-ui --example
    start_screen`): a different checksum is the drawing (Slint's build, the fonts), not the LCD.
    What else to suspect:
    - "the panel did not take it … (0 frames sent …)": the DPI's DMA does not run (the panel's
      set-up, the DPI clock).
    - Dark: the backlight (the expander's PWM on IO9, step 2), or the panel not lit (its power and
      reset, step 9; its initialisation sequence; `init_in_command_mode`, which the driver's
      README suggests when the panel stays dark).
    - Black, white or noise, the backlight on: the lanes or the lane rate (700 Mbps), the
      pixel clock.
    - Stripes, the image shifted, rolling or torn: the porches and sync widths, the pixel clock.
    - Red and blue swapped: the RGB order (`LCD_COLOR_SPACE`, the sequence's `MADCTL`).
    - Upside down or mirrored: `display::UPSIDE_DOWN` (the frames and the touches together), the
      sequence's `MADCTL` (0x36, `0b11`).
    - "can't fetch data from external memory fast enough, underrun happens" (a blue screen):
      PSRAM's bandwidth, with an engine at work.
    - Touches in the wrong place (mirrored, or at the opposite corner): the touches' turn
      (`touch.rs`) against the frames'.

    ESP-IDF's `esp_lcd_dpi_panel_set_pattern` (colour bars from the DSI host, without the frame
    buffers) tells the link from the frame buffers.

Then switch off from the screen, or press the power button twice: the board should switch off.

## Credits

The bring-up (`src/board.rs`: its order, the expander's and the power management chip's pins, the
delays) and the SD card's settings (`src/sdcard.rs`) follow M5Stack's factory firmware for the
CoreP4X, github.com/m5stack/M5CoreP4X-UserDemo (`components/m5_corep4_component`,
`components/otool_esp_component/otool_sd`, `main/main.cpp`). `components/m5stack_chips/` holds
M5Stack's M5PM1 and M5IOE1 drivers, and `components/m5stack_tools/` the same firmware's
`i2c_bus_tools` and `rx8130_tools`, as published, each with its `LICENSE`. All under the MIT
licence:

> Copyright (c) 2025–2026 M5Stack Technology CO LTD; 2025 exia (`i2c_bus_tools` and the
> factory firmware's tools); 2025 ESP-IDF Community (`rx8130_tools`)
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software
> and associated documentation files (the "Software"), to deal in the Software without
> restriction, including without limitation the rights to use, copy, modify, merge, publish,
> distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
> Software is furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or
> substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
> BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
> NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
> DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

`espressif/i2c_bus` (Espressif's esp-iot-solution, Apache-2.0) comes from Espressif's component
registry at build time; it is not in this repository.

`components/m5stack_display/` holds the same firmware's LCD and touch panel drivers, as published
(but for the touch driver's `CMakeLists.txt`, which says what it leaves out), each with its
`license.txt`, under the Apache License 2.0: `esp_lcd_st7102` (Copyright 2024 Espressif Systems
(Shanghai) CO LTD, adapted by M5Stack, with M5Stack's initialisation sequence for the CoreP4X's
panel) and `esp_lcd_touch_cst3xx` (Copyright 2015–2024 Espressif Systems (Shanghai) CO LTD, 2025
Waveshare, extended by M5Stack). `femtochess_display/shim.c`, ours, follows the factory firmware's
`lcd_init()` and `touch_init()` (MIT, above). `espressif/esp_lcd_touch` (Espressif's esp-bsp,
Apache-2.0) and `espressif/cmake_utilities` (Apache-2.0) come from Espressif's component registry
at build time.
