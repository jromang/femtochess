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

The partition table (`partitions.csv`) has two 6 MB application slots, for updates from the SD
card or over Wi-Fi with rollback. Its partitions have explicit offsets: without them espflash
starts the first one at the table's own address (0x9000), over the table.

## What it does today

No driver of the board yet (issues #46–#52 need the board): it runs the logic as the device
will (a game's session and screens, the e-board protocol, Maia-3, Gaia, a voice, the opening
names, a book, Lichess's sign-in) so that the image's size is the real one, and times the
network's blocked matrix product. Files are looked for under `/sdcard`, where the card will be
mounted.

The application image weighs 3.24 MB, 51 % of a slot: 1.90 MB without Gaia, plus 1.34 MB for
Gaia built at `opt-level = 3` (only 40 KB more than at `"s"`), of which 1.05 MB of precomputed
tables (the rooks' magic attack table alone is 800 KB). The drivers and Slint are still to come.
