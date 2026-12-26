#!/usr/bin/env bash
# Build a signed OTA release locally. See docs/book/board/updates.md.
#   tools/release.sh [--out DIR] [--key PATH] [--jobs N] [--no-build]
#   tools/release.sh --check-published X.Y.Z
# The board reads metadata on GitHub Pages and the versioned image on GitHub Releases.
# The private key is read only by release-tool sign.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
board="$root/boards/corep4x"
build="$board/target/riscv32imafc-esp-espidf/release"
template="$root/tools/release/notes.md"
changelog="$root/CHANGELOG.md"
base="https://jromang.github.io/femtochess/updates"
downloads="https://github.com/jromang/femtochess/releases/download"
key="$HOME/.config/femtochess/release.key"
out=""
jobs=2
no_build=false
check=""

usage() {
    sed -n 's/^#   //p' "$0" | head -n 2 >&2
    exit 2
}

while [ $# -gt 0 ]; do
    case "$1" in
        --out) out="$2"; shift 2 ;;
        --key) key="$2"; shift 2 ;;
        --jobs) jobs="$2"; shift 2 ;;
        --no-build) no_build=true; shift ;;
        --check-published) check="$2"; shift 2 ;;
        *) usage ;;
    esac
done

say() { printf '[release] %s\n' "$*"; }
fail() { printf '[release] FAILED: %s\n' "$*" >&2; exit 1; }

grep -q "\"$base\"" "$root/crates/update/src/lib.rs" ||
    fail "crates/update/src/lib.rs's BASE is not $base: the boards would not read this folder"

pack() {
    "$root/target/debug/release-tool" "$@"
}

build_pack() {
    (cd "$root" && nice -n 19 cargo build -q -j "$jobs" --locked -p femtochess-release-tool)
}

sha256() { sha256sum "$1" | cut -d' ' -f1; }
size() { stat -c %s "$1"; }

# After the publication: the release as the boards find it, signed by the release key, its image the
# one that the manifest names, built by the workflow.
if [ -n "$check" ]; then
    build_pack
    got="$(mktemp -d)"
    trap 'rm -rf "$got"' EXIT
    fetch() { curl -fsSL -A FemtoChess -o "$got/$(basename "$1")" "$1" || fail "$1: not published"; }
    fetch "$base/latest.json"
    fetch "$base/latest.json.sig"
    pack verify "$got/latest.json"
    field() { python3 -Ic 'import json,sys; print(json.load(open(sys.argv[1]))["firmware"][sys.argv[2]])' "$got/latest.json" "$1"; }
    [ "$(field version)" = "$check" ] || fail "the boards find $(field version), not $check"
    fetch "$(field url)"
    image="$got/$(basename "$(field url)")"
    [ "$(sha256 "$image")" = "$(field sha256)" ] || fail "$image: not the image that latest.json names"
    gh attestation verify "$image" --repo jromang/femtochess --source-ref "refs/tags/v$check" \
        --signer-workflow jromang/femtochess/.github/workflows/installer.yml ||
        fail "$image: not built by the release's workflow from v$check"
    say "the boards will find $check, $(size "$image") bytes, signed and built by the workflow"
    exit 0
fi

# The version, the commit, the tree.
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$board/Cargo.toml" | head -n 1)"
workspace="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -n 1)"
[ -n "$version" ] && [ "$version" = "$workspace" ] ||
    fail "boards/corep4x/Cargo.toml says $version, Cargo.toml $workspace: bump both"
grep -qF "## [$version] - " "$changelog" ||
    fail "CHANGELOG.md has no section for $version (a '## [$version] - DATE' heading)"
[ -z "$(git -C "$root" status --porcelain --untracked-files=no)" ] ||
    fail "the tree has changes: a release is built from a commit"
commit="$(git -C "$root" rev-parse HEAD)"
describe="$(git -C "$root" describe --always --tags --dirty)"
[ -f "$key" ] || fail "$key: no release key"
image_name="femtochess-corep4x-$version.bin"
firmware_url="$downloads/v$version/$image_name"
out="${out:-$root/target/release-$version}"
if [ -e "$out" ] && [ -n "$(ls -A "$out")" ]; then
    fail "$out is not empty"
fi
mkdir -p "$out"
say "FemtoChess $version from $commit, into $out"

# Never a version already published, nor one older than the release the boards find.
status="$(curl -s -o /dev/null -w '%{http_code}' -I -A FemtoChess "$firmware_url" || true)"
case "$status" in
    2*|3*) fail "$firmware_url is published already: a version is never published twice" ;;
    000) say "warning: GitHub not reached: whether $version is published is not checked" ;;
    *) say "$image_name is not published ($status)" ;;
esac
published="$(curl -fsSL -A FemtoChess "$base/latest.json" 2>/dev/null |
    python3 -I -c 'import json, sys; print(json.load(sys.stdin).get("release") or "")' 2>/dev/null || true)"
if [ -n "$published" ]; then
    newest="$(printf '%s\n%s\n' "$published" "$version" | sort -V | tail -n 1)"
    [ "$newest" = "$version" ] && [ "$published" != "$version" ] ||
        fail "release $published is published: $version is not newer"
    say "the release published: $published"
else
    say "no release published yet"
fi

# 1. Build the standard firmware with the vintage JIT and no emulator version override.
if ! $no_build; then
    say "building the firmware (cargo build --release, $jobs jobs)"
    # ESP-IDF's configure step runs again, so that the image's description names this commit.
    touch "$board/sdkconfig.defaults"
    (cd "$board" && env -u FEMTOCHESS_EMU_VERSION -u FEMTOCHESS_EMU_PANIC \
        nice -n 19 cargo build --release --locked -j "$jobs")
fi
build_pack

# 2. The application image, saved with our bootloader, checked as the boards' install mode checks
# it: the chip revisions our bootloader starts, the segments, the checksum, the SHA-256; and its
# description: this commit's.
espflash save-image --chip esp32p4 --flash-size 16mb --bootloader "$build/bootloader.bin" \
    "$build/femtochess" "$out/$image_name" >/dev/null
pack check-image --bootloader "$build/bootloader.bin" --version "$describe" "$out/$image_name"

# 3. The manifest: the installer's pack and the image.
pack release --pack "$root/tools/installer/sd-pack.json" --firmware "$out/$image_name" \
    --board corep4x --version "$version" --firmware-url "$firmware_url" --out "$out/latest.json"

# 4. Signed with the release key; 5. verified as the boards verify it (the release key only).
pack sign --key "$key" --firmware "$out/$image_name" "$out/latest.json"
pack verify "$out/latest.json"

# 6. Release notes: the changelog's section in the template.
python3 -I "$root/tools/release/notes.py" "$template" "$changelog" "$out" "$version" "$commit" \
    "$image_name" "$firmware_url" "$root/crates/sdpack/keys/release.pub"

say "the release, in $out:"
for file in latest.json latest.json.sig "$image_name" README.md; do
    printf '  %-34s %10s bytes  %s\n' "$file" "$(size "$out/$file")" "$(sha256 "$out/$file")"
done

cat <<EOF
Nothing has been published. Test with tools/esp-emu/run.py --scenario release --release $out
Then publish this commit, with no firmware attached: the workflow builds what it signs from the tag.
  gh release create v$version --target $commit --title "FemtoChess $version" --notes-file "$out/README.md"
After GitHub Pages deploys:
  tools/release.sh --check-published $version
EOF
