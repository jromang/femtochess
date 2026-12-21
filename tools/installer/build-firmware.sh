#!/bin/sh
# Builds the CoreP4X's firmware and puts it where the installer page offers it: one image from
# address 0 (ESP-IDF's bootloader at 0x2000, the partition table at 0x9000, the application in
# its first slot), and the manifest ESP Web Tools reads.
#
#   tools/installer/build-firmware.sh
set -eu
root="$(cd "$(dirname "$0")/../.." && pwd)"
board="$root/boards/corep4x"
out="$root/tools/installer/firmware"
release="$board/target/riscv32imafc-esp-espidf/release"

(cd "$board" && cargo build --release --locked)
mkdir -p "$out"
espflash save-image --chip esp32p4 --flash-size 16mb --merge --skip-padding \
    --bootloader "$release/bootloader.bin" \
    --partition-table "$board/partitions.csv" --partition-table-offset 0x9000 \
    "$release/femtochess" "$out/femtochess-corep4x.bin"

# The firmware's version (its package's), and the commit it was built from.
package="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$board/Cargo.toml" | head -n 1)"
version="$package ($(git -C "$root" rev-parse --short=12 HEAD))"
cat > "$out/manifest.json" <<JSON
{
  "name": "FemtoChess",
  "version": "$version",
  "new_install_prompt_erase": true,
  "builds": [
    {
      "chipFamily": "ESP32-P4",
      "parts": [{ "path": "femtochess-corep4x.bin", "offset": 0 }]
    }
  ]
}
JSON
(cd "$out" && sha256sum femtochess-corep4x.bin manifest.json > SHA256SUMS)
echo "$out/femtochess-corep4x.bin ($(du -h "$out/femtochess-corep4x.bin" | cut -f1)), version $version"
