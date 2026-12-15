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
| microSD (SPI mode, so as not to share SDMMC with ESP-Hosted) | CS 50, MOSI LP7, MISO LP8, SCK LP10; power and card detect on the M5IOE1 expander |
| Internal I2C (touch, ES8311, ES7210, RTC, IMU, M5PM1, M5IOE1) | SDA LP11, SCL LP9 |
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

The whole application but the drivers: `crates/app`, the very code the simulator runs, with
every engine linked in (Maia-3, Gaia, the vintage machines' registry, the provisional engine),
the books, the endgame tables, the voices, the preferences, the games saved on the card and the
game in progress kept in the NVS. No driver of the board is written yet (issues #46–#52 need the
board), so the firmware declares what it lacks in its `Capabilities` (`src/main.rs`) and the
application does without:

| Missing | Issue | The application |
|---|---|---|
| E-board over USB host | #47 | the board is lost from the start, as one unplugged (#136): the screen says so |
| SD card mounted at `/sdcard` | #48 | finds no file: the provisional engine plays, the default preferences, no books, voices nor ROMs; nothing saved |
| Sound (ES8311) | #49 | silent |
| Wi-Fi (C6 through ESP-Hosted) | #50 | no Lichess, no Wi-Fi set-up, no computer of the network |
| Bluetooth LE | #51 | no Pegasus emulation |
| LCD and touch | #46 | the screen is drawn into memory (`Lcd::flush` is where the LCD's driver goes); no touch |

`src/main.rs` marks where the card is mounted (#48) and where the touches go to the window (#46).
Files are read and written under `/sdcard` with `std::fs`, as the simulator does in its folder.

At boot it logs the free heap (internal RAM and PSRAM: free, lowest, largest block), times the
network's blocked matrix product (#52), checks the drawing (`src/display.rs`: the screen of a game
about to start, its time and its checksum, which `cargo run --release -p femtochess-ui --example
start_screen` prints on the PC: they should match), then starts the application and logs how long
it took (the card read, the first engine built), the time the first screen took to draw, the heap
and the stacks' high-water marks; the heap and the stacks again every minute.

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

The application image weighs 12.14 MB, 72.9 % of the 15.9 MB partition (`espflash save-image
--chip esp32p4 --flash-size 16mb --partition-table partitions.csv --partition-table-offset 0x9000
target/riscv32imafc-esp-espidf/release/femtochess app.bin` prints it); it was 9.25 MB before the
application came in (#152). From the symbols' sizes, roughly: the screen 5.8 MB as before (4.64 MB
of pre-rendered glyphs, six fonts, 378 characters each as signed distance fields of 72 px; the
code generated from the `.slint` files; Slint itself), the vintage machines 2.1 MB
(`femtochess-retro` 1.55 MB, the 68k cores 0.55 MB), Gaia 1.25 MB (built at `opt-level = 3`, only
40 KB more than at `"s"`; 1.05 MB of it precomputed tables, the rooks' magic attack table alone
800 KB), shakmaty 0.79 MB (its attack tables), the application itself 0.11 MB. The emulated
e-board's window, compiled with the UI, is left out by the linker. Static RAM is 31 KB
(`.dram0.data` and `.dram0.bss`): the `bss` that `riscv32-esp-elf-size` prints is mostly
`.flash_rodata_dummy`, an address range, not RAM. See `crates/ui`'s documentation for what would
make the glyphs smaller.
