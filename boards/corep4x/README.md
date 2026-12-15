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

No driver of the board yet (issues #46–#52 need the board): it runs the logic as the device
will (a game's session and screens, the e-board protocol, Maia-3, Gaia, a voice, the opening
names, a book, Lichess's sign-in) so that the image's size is the real one, and times the
network's blocked matrix product. Files are looked for under `/sdcard`, where the card will be
mounted.

At boot it draws the screen of a game about to start (`src/display.rs`): the device's UI
(`crates/ui`, the simulator's) with Slint's software renderer into a 480 × 480 RGB565 frame in
PSRAM, and logs the time it took, the frame's checksum and the heap it took. The PC draws the
same frame with `cargo run --release -p femtochess-ui --example start_screen`: the checksums
should match. The LCD's driver (#46) goes into `Lcd::flush`, which takes the frame. Slint is
built without its `std` feature, which ESP-IDF cannot build (it memory-maps the system's fonts):
with `unsafe-single-threaded` (the screen is drawn from one task) and `libm`.

The application image weighs 9.25 MB (11.4 MB with every vintage machine linked in): 3.42 MB
without the screen, plus 5.83 MB for it, of which 4.64 MB of pre-rendered glyphs (six fonts, 378
characters each, as signed distance fields of 72 px), 0.72 MB of code generated from the `.slint`
files and 0.35 MB of Slint itself. The emulated e-board's window, compiled with the UI, is left
out by the linker. See `crates/ui`'s documentation for what would make the glyphs smaller. Gaia
takes 1.34 MB of the rest, built at `opt-level = 3` (only 40 KB more than at `"s"`), of which
1.05 MB of precomputed tables (the rooks' magic attack table alone is 800 KB).
