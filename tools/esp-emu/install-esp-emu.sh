#!/bin/sh
# Installs Espressif's emulator, esp-emu, at the version tools/esp-emu/ runs (1.6.0), with
# Espressif's own installer (it downloads the release's archive for this machine and checks it
# against the release's SHA256SUMS), into a folder of its own; then prints the path to give
# run.py (`--esp-emu`, or ESP_EMU).
#
#   tools/esp-emu/install-esp-emu.sh [DIR]     # default ~/.local/share/femtochess/esp-emu
set -eu
version=1.6.0
dir="${1:-$HOME/.local/share/femtochess/esp-emu}"
mkdir -p "$dir"
installer="$dir/install.sh"
curl -fsSL -o "$installer" "https://raw.githubusercontent.com/espressif/esp-emulator/v$version/install.sh"
sh "$installer" --version "$version" --bin-dir "$dir"
# The background self-update stays off (the emulator's default): run.py passes a settings file
# that says so.
echo "esp-emu $version: $dir/esp-emu (export ESP_EMU=$dir/esp-emu)"
