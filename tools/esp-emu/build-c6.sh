#!/bin/bash
# Builds the C6 module's firmware for esp-emu: ESP-Hosted's slave (`network_adapter`), from the
# `esp_hosted` component the CoreP4X's firmware builds with (2.13.1, its host side: the same
# version on both sides), for the ESP32-C6 with its defaults (SDIO, Wi-Fi, Bluetooth LE's HCI over
# SDIO), with the firmware's own ESP-IDF (the version `ESP_IDF_VERSION` of
# boards/corep4x/.cargo/config.toml, the copy embuild installed in boards/corep4x/.embuild/, with
# the tools its tools.json names). Its merged image and ELF go to boards/corep4x/target/esp-emu/c6/.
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

# The firmware's ESP-IDF (`v6.1.1`); ESP_IDF_VERSION is its major and minor (`6.1`), as ESP-IDF's
# export sets it, which also names the Python environment.
idf="$(sed -n 's/^ESP_IDF_VERSION *= *"\(.*\)"/\1/p' "$board/.cargo/config.toml")"
export IDF_PATH="$espressif/esp-idf/$idf"
[ -d "$IDF_PATH/components" ] || { echo "no ESP-IDF $idf in $espressif/esp-idf: build the firmware first" >&2; exit 1; }
ESP_IDF_VERSION="$(echo "$idf" | sed -n 's/^v\([0-9]*\.[0-9]*\).*/\1/p')"
export ESP_IDF_VERSION
export IDF_TOOLS_PATH="$espressif"
IDF_PYTHON_ENV_PATH="$(ls -d "$espressif"/python_env/idf"$ESP_IDF_VERSION"_* | head -1)"
export IDF_PYTHON_ENV_PATH
# A tool's folder at the version this ESP-IDF's tools.json recommends: another ESP-IDF's tools may
# be installed beside them.
tool() {
    "$IDF_PYTHON_ENV_PATH/bin/python" -c '
import json, os, sys
spec, tools, name = sys.argv[1:]
tool = next(t for t in json.load(open(spec))["tools"] if t["name"] == name)
version = next(v["name"] for v in tool["versions"] if v.get("status") == "recommended")
print(os.path.join(tools, name, version, *tool["export_paths"][0]))
' "$IDF_PATH/tools/tools.json" "$tools" "$1"
}
ESP_ROM_ELF_DIR="$(tool esp-rom-elfs)"
export ESP_ROM_ELF_DIR
PATH="$IDF_PYTHON_ENV_PATH/bin:$(tool riscv32-esp-elf):$(tool cmake):$(tool ninja):$PATH"
export PATH
echo "ESP-IDF $idf ($IDF_PATH)"

work="$board/target/esp-emu/c6-build"
rm -rf "$work"
mkdir -p "$work" "$out"
cp -R "$hosted/slave" "$work/slave"
cd "$work/slave"
python "$IDF_PATH/tools/idf.py" set-target esp32c6
nice -n 19 python "$IDF_PATH/tools/idf.py" reconfigure
nice -n 19 ninja -C build -j 2
(cd build && python -m esptool --chip esp32c6 merge-bin -o "$out/merged_flash.bin" @flash_args)
cp build/network_adapter.elf "$out/"
echo "C6 firmware: $out"
