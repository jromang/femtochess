#!/usr/bin/env bash
# The merged ESP32-P4 image has no trailing padding (build-firmware.sh).
set -euo pipefail
version=$1
site=$2
usb="$site/firmware/femtochess-corep4x.bin"
name="femtochess-corep4x-$version.bin"
app="$site/updates/$name"
boot=$(mktemp)
trap 'rm -f "$boot"' EXIT
# Bootloader at 0x2000, partition table at 0x9000, factory app at 0x20000.
dd if="$usb" of="$boot" bs=4096 skip=2 count=7 status=none
dd if="$usb" of="$app" bs=4096 skip=32 status=none
# A prebuilt release can have been built just before the new tag was created.
description=$(git describe --tags --always)
if ! target/debug/release-tool check-image --bootloader "$boot" --version "$description" "$app"; then
    test "$description" = "v$version"
    target/debug/release-tool check-image --bootloader "$boot" \
        --version "$(git describe --tags --always --exclude "v$version")" "$app"
fi
target/debug/release-tool release --pack "$site/sd-pack.json" --firmware "$app" \
    --board corep4x --version "$version" --out "$site/updates/latest.json" \
    --firmware-url "https://github.com/jromang/femtochess/releases/download/v$version/$name"
