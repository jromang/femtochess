#!/usr/bin/env bash
# Build all six guides on the disposable Ubuntu runner for checks and releases.
set -euo pipefail

sudo apt-get update
sudo apt-get install -y libasound2-dev libdbus-1-dev libfontconfig-dev netpbm poppler-utils
archive=typst-x86_64-unknown-linux-musl
curl -fsSL --retry 3 "https://github.com/typst/typst/releases/download/v0.15.1/$archive.tar.xz" -o "$RUNNER_TEMP/typst.tar.xz"
echo "a6d077d0a95eed5a2eba715b2dae06be954f624ccbf85758a03f389ded33118c  $RUNNER_TEMP/typst.tar.xz" | sha256sum --check
tar -xf "$RUNNER_TEMP/typst.tar.xz" -C "$RUNNER_TEMP" "$archive/typst"
export PATH="$RUNNER_TEMP/$archive:$PATH"
cargo build --locked -p femtochess-sim --bin femtochess-sim
python3 tools/manuals.py --sim target/debug/femtochess-sim
