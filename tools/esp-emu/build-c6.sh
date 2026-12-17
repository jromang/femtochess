#!/bin/bash
# Builds the C6 module's firmware for esp-emu: ESP-Hosted's slave (`network_adapter`), from the
# `esp_hosted` component the CoreP4X's firmware builds with (2.13.1, its host side: the same
# version on both sides), for the ESP32-C6 with its defaults (SDIO, Wi-Fi, Bluetooth LE's HCI over
# SDIO), with the firmware's own ESP-IDF v6.1 (the copy embuild installed in
# boards/corep4x/.embuild/). Its merged image and ELF go to boards/corep4x/target/esp-emu/c6/.
#
#   tools/esp-emu/build-c6.sh        # after a build of the firmware (for its managed components)
#
# Nothing of Espressif's export.sh: it insists on every tool of every chip, which embuild does not
# install; the paths are set here.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
board="$root/boards/corep4x"
out="$board/target/esp-emu/c6"
if [ -f "$out/merged_flash.bin" ] && [ -f "$out/network_adapter.elf" ]; then
    echo "C6 firmware: $out (remove it to build again)"
    exit 0
fi
espressif="$board/.embuild/espressif"
tools="$espressif/tools"
hosted="$(ls -d "$board"/target/riscv32imafc-esp-espidf/release/build/esp-idf-sys/*/out/managed_components/espressif__esp_hosted 2>/dev/null | head -1)"
[ -d "$hosted/slave" ] || { echo "no esp_hosted component: build the firmware first" >&2; exit 1; }
version="$(sed -n 's/^version: *//p' "$hosted/idf_component.yml")"
echo "ESP-Hosted's slave $version for the ESP32-C6"

export IDF_PATH="$espressif/esp-idf/v6.1"
export ESP_IDF_VERSION=6.1
export IDF_TOOLS_PATH="$espressif"
export IDF_PYTHON_ENV_PATH="$(ls -d "$espressif"/python_env/idf6.1_* | head -1)"
export ESP_ROM_ELF_DIR="$(ls -d "$tools"/esp-rom-elfs/*/ | head -1)"
export PATH="$IDF_PYTHON_ENV_PATH/bin:$(ls -d "$tools"/riscv32-esp-elf/*/riscv32-esp-elf/bin | head -1):$(ls -d "$tools"/cmake/*/bin | head -1):$(ls -d "$tools"/ninja/* | head -1):$PATH"

work="$board/target/esp-emu/c6-build"
rm -rf "$work"
mkdir -p "$work" "$out"
cp -r "$hosted/slave" "$work/slave"
cd "$work/slave"
python "$IDF_PATH/tools/idf.py" set-target esp32c6
nice -n 19 python "$IDF_PATH/tools/idf.py" reconfigure
nice -n 19 ninja -C build -j 2
(cd build && python -m esptool --chip esp32c6 merge-bin -o "$out/merged_flash.bin" @flash_args)
cp build/network_adapter.elf "$out/"
echo "C6 firmware: $out"
