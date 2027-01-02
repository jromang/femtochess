# FemtoChess for the M5Stack CoreP4X

The firmware for the M5Stack CoreP4X (ESP32-P4NRW32X, chip revision v3, 16 MB flash, 32 MB
PSRAM) with the Stamp-AddOn C6 (Wi-Fi and Bluetooth LE through ESP-Hosted). Rust with ESP-IDF
(`std`), built for `riscv32imafc-esp-espidf` with the bit-manipulation extensions Zba, Zbb and
Zbs.

This crate is its own Cargo workspace: it is built for the board, while the repository's main
workspace is built for the PC. The logic crates of `crates/` are shared by path.

**FemtoChess never writes an eFuse**, and `build.rs` enforces it
([eFuses](../../docs/book/board/updates.md#efuses-never-written)).

## Building

Needs the [shared nightly](../../rust-toolchain.toml) (installed by rustup when first used, with
`rust-src`), Python 3.12, uv, CMake, Ninja, Git, and:

```sh
cargo install --locked ldproxy espflash
```

The release linker uses pyzstd and backports-zstd from the repository's
locked `firmware` dependency group. Activate it once per shell, from this
folder (also before running the emulator or the installer build):

```sh
(cd ../.. && uv sync --locked --only-group firmware --python 3.12)
. ../../.venv/bin/activate
cargo build --release
```

The Web build uses the Rust Zopfli crate on the build machine. The device
serves the resulting gzip files from flash. Neither build tool runs on the board.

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
as to every other crate ([Zba, Zbb and Zbs in the
Rust](../../docs/book/board/sizes.md#zba-zbb-and-zbs-in-the-rust-195): what it makes of them, and the
gain). A change of the rustflags rebuilds every crate.

After changing a component pin, check the regenerated `components_esp32p4.lock`
and include it with the manifest change. See [sources](../../docs/book/board/drivers.md#sources).

## Flashing

With the board's USB-C debug port connected:

```sh
espflash flash --monitor --bootloader target/riscv32imafc-esp-espidf/release/bootloader.bin \
    --partition-table partitions.csv --partition-table-offset 0x9000 \
    target/riscv32imafc-esp-espidf/release/femtochess
```

or `cargo run --release`. For everyone else, `tools/installer/` flashes it from a web page.

## Checking

| Check | Command, from this folder |
|---|---|
| The firmware's lints | `cargo xtask firmware`, from the repository root |
| The compressed resources' codec | `python3 -B -m unittest test_pack` |
| INA226 register reads and M5PM1 cut-off | `c++ -std=c++17 -Wall -Wextra -Werror tests/battery.cpp -o target/test-battery && target/test-battery` |
| The production packer with the Rust decoder | From the root, `cargo test -p femtochess-board-logic --test assets -- --ignored` |
| The touch panel's faults | `cc -std=c11 tests/touch.c -o /tmp/test-touch && /tmp/test-touch` |
| The cache monitor's handler, in QEMU | `python3 tests/cache/run.py target` |
| The whole firmware, without a board | `../../tools/esp-emu/run.py` ([In Espressif's emulator](../../docs/book/board/emulator.md)) |
| 100 resets of a real board | `python check_boot.py --port "$PORT" --count 100 --out target/boot-check` ([the boot window](../../docs/book/board/architecture.md#esp32-p4-cache-arbitration-during-startup)) |
| A real board, step by step | the [bring-up checklist](../../docs/book/board/bring-up.md), then the [engines](../../docs/book/board/bring-up-engines.md) |

## In the book

- [Architecture](../../docs/book/board/architecture.md): what the firmware does, the pins, the startup
- [Updates and security](../../docs/book/board/updates.md): the eFuses, the secrets, the flasher, how a
  release is made
- [Memory and threads](../../docs/book/board/memory.md), the
  [kernels for the PIE](../../docs/book/board/kernels.md),
  [sizes and measurements](../../docs/book/board/sizes.md)
- Drivers: [sources, bring-up, clock and card](../../docs/book/board/drivers.md),
  [screen, USB host and sound](../../docs/book/board/drivers-io.md),
  [Ethernet, Wi-Fi and Bluetooth](../../docs/book/board/drivers-network.md)
- [Credits](../../docs/book/board/credits.md): M5Stack's, Espressif's and the others' code, and its
  licences
