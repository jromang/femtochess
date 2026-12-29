#!/bin/sh
# Installs Espressif's emulator, esp-emu, at the version tools/esp-emu/ runs: the release's
# archive for this machine, checked against the hash below, into a folder of its own; then prints
# the path to give run.py (`--esp-emu`, or ESP_EMU).
#
#   tools/esp-emu/install-esp-emu.sh [DIR]     # default ~/.local/share/femtochess/esp-emu
set -eu
version=1.7.0
dir="${1:-$HOME/.local/share/femtochess/esp-emu}"
case "$(uname -s)-$(uname -m)" in
    Linux-x86_64)
        platform=x86_64-unknown-linux-gnu
        sha256=1f76d0a7857846cbbb5d2f0c2ab56bc1c3109097722e003b859b9c6b544dc95d ;;
    Linux-aarch64)
        platform=aarch64-unknown-linux-gnu
        sha256=e03f0197ac27fb785fa96de2e7f82a508d07c50f2af243aedc1c807411b0c03a ;;
    Darwin-arm64)
        platform=aarch64-apple-darwin
        sha256=355f45c052ff3422b8a2e1a9100c1823027d1b7701415aff0b7c849eb8b55ee7 ;;
    *)
        echo "esp-emu has no build for $(uname -s) on $(uname -m)" >&2
        exit 1 ;;
esac
name="esp-emu-$version-$platform"
mkdir -p "$dir"
work="$(mktemp -d "$dir/install.XXXXXX")"
trap 'rm -rf "$work"' EXIT
curl -fsSL --retry 6 --proto =https -o "$work/$name.tar.gz" \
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
