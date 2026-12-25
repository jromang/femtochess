# FemtoChess for the M5Stack CoreP4X

The firmware for the M5Stack CoreP4X (ESP32-P4NRW32X, chip revision v3, 16 MB flash, 32 MB
PSRAM) with the Stamp-AddOn C6 (Wi-Fi and Bluetooth LE through ESP-Hosted). Rust with ESP-IDF
(`std`), built for `riscv32imafc-esp-espidf` with the bit-manipulation extensions Zba, Zbb and
Zbs.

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

The standard CoreP4X firmware includes the JIT for 68k, H8, H8S, AVR8,
SPARClite and [ARM2/ARM60](../../tools/vintage/rv32/arm.md). Releases and esp-emu use the same [protected memory layout](../../tools/vintage/rv32/sram.md).
If you previously set `ESP_IDF_SDKCONFIG_DEFAULTS` to include
`sdkconfig.jit-sram`, unset it before building.

Cargo appends `sdkconfig.l2-256` to `sdkconfig.defaults` for the
[Fidelity V11 and Tasc R40 speedup](../../tools/vintage/rv32/corep4x/v11-r40.md).
The 256 KiB L2 cache takes an additional 128 KiB of internal RAM.
The 64 KiB engine stack and the 16 KiB V5 worker stack run in PSRAM
to leave room for Ethernet DMA. To use the previous 128 KiB cache
and internal stacks, build with
`ESP_IDF_SDKCONFIG_DEFAULTS=sdkconfig.defaults cargo build --release --locked`.
Start with a fresh ESP-IDF build folder when switching either way.

The first build clones ESP-IDF and installs its tools into `.embuild/`: allow 20 to 30 minutes
and a few gigabytes. The version is `ESP_IDF_VERSION` in `.cargo/config.toml`: **v6.1.1** (#193),
the bug-fix release of v6.1, which is the version of M5Stack's factory firmware. A change of
`sdkconfig.defaults` or of the version is only seen once ESP-IDF's build folder is removed:
`rm -rf target/riscv32imafc-esp-espidf/release/build/esp-idf-sys/`. The component manager's lock,
`components_esp32p4.lock`, records the version and the registry's components.

Since v6.1.1, ESP-IDF builds its C for the ESP32-P4 from revision v3 (`CONFIG_ESP32P4_REV_MIN_300`)
with the bit-manipulation extensions, Zba, Zbb and Zbs (`-march=rv32imafcb_…`, where v6.1 had
`rv32imafc_…`: ESP-IDF's commit 9b554b76ae, "enable zb* extensions for esp32p4 greater v3"); our
components with it. The Rust is built with them too (#195): `-C target-feature=+zba,+zbb,+zbs` in
the rustflags of `.cargo/config.toml`, which `build-std` applies to std, core and compiler_builtins
as to every other crate (below, "Zba, Zbb and Zbs in the Rust": what it makes of them, and the
gain). A change of the rustflags rebuilds every crate.

## Flashing

With the board's USB-C debug port connected:

```sh
espflash flash --monitor --partition-table partitions.csv --partition-table-offset 0x9000 \
    target/riscv32imafc-esp-espidf/release/femtochess
```

or `cargo run --release`. For everyone else, `tools/installer/` flashes it from a web page.
