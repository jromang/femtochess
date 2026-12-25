#!/bin/sh
# Installs Espressif's emulator, esp-emu, at the version tools/esp-emu/ runs (1.6.0): the release's
# archive for this machine, checked against the hash below, into a folder of its own; then prints
# the path to give run.py (`--esp-emu`, or ESP_EMU).
#
#   tools/esp-emu/install-esp-emu.sh [DIR]     # default ~/.local/share/femtochess/esp-emu
set -eu
version=1.6.0
dir="${1:-$HOME/.local/share/femtochess/esp-emu}"
case "$(uname -s)-$(uname -m)" in
    Linux-x86_64)
        platform=x86_64-unknown-linux-gnu
        sha256=702c6b3e10eeca2634c4a760cb7f03997a47cbf30c58fc155c95f7b610402dec ;;
    Linux-aarch64)
        platform=aarch64-unknown-linux-gnu
        sha256=c13ae18cf8733aa95242a3c232b281b597ab5bc36b80d0fdf0bdf66149217f3f ;;
    Darwin-arm64)
        platform=aarch64-apple-darwin
        sha256=9d5e3af3ce4b54642f6a4a45957fcae6d0e5628513eaeb01bb72ffd9062169dc ;;
    *)
        echo "esp-emu has no build for $(uname -s) on $(uname -m)" >&2
        exit 1 ;;
esac
name="esp-emu-$version-$platform"
mkdir -p "$dir"
work="$(mktemp -d "$dir/install.XXXXXX")"
trap 'rm -rf "$work"' EXIT
curl -fsSL --retry 3 --proto =https -o "$work/$name.tar.gz" \
    "https://github.com/espressif/esp-emulator/releases/download/v$version/$name.tar.gz"
# macOS has shasum rather than sha256sum.
if command -v sha256sum >/dev/null; then check=sha256sum; else check="shasum -a 256"; fi
echo "$sha256  $work/$name.tar.gz" | $check -c - >/dev/null
tar -xzf "$work/$name.tar.gz" -C "$work"
# Renamed over the old one, which may be running.
mv "$work/$name/esp-emu" "$dir/esp-emu"
# The background self-update stays off (the emulator's default): run.py passes a settings file
# that says so.
echo "esp-emu $version: $dir/esp-emu (export ESP_EMU=$dir/esp-emu)"
