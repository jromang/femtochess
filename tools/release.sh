#!/usr/bin/env bash
# FemtoChess's release in one command (#58), run by hand on the developer's PC, never in CI: the
# CoreP4X's firmware built, its application image saved with our bootloader and checked as the
# boards' install mode checks it, the signed manifest made from the web installer's pack, the
# dataset's card; all in one folder. Then the commands that publish it, printed, NOT run.
#
#   tools/release.sh [--out DIR] [--key PATH] [--jobs N] [--no-build]
#   tools/release.sh --check-published DIR
#
# - The version is boards/corep4x/Cargo.toml's; the workspace's must be the same. It must not be
#   published yet, and must be newer than the release published.
# - The tree must be clean: the image is built from HEAD, which the card names, and the image's
#   own description says so (ESP-IDF's `git describe`, refreshed by touching sdkconfig.defaults).
# - The firmware's URL is on the dataset's main branch, named by its version
#   (femtochess-corep4x-X.Y.Z.bin, never replaced): it is known before anything is uploaded, so the
#   manifest is made, signed and verified, and the release proven in esp-emu
#   (tools/esp-emu/run.py --scenario release --release DIR), before it is published; the SHA-256 in
#   the signed manifest pins the image's bytes. One `hf upload` then puts the folder in one commit:
#   no board ever reads a manifest whose image is not there yet.
# - The release key's private half (~/.config/femtochess/release.key by default) is read by
#   `femtochess-pack sign` only, never printed or copied.
# - `--check-published DIR`, after the upload: what the boards will read, downloaded and compared
#   with DIR, the signature verified again.
#
# Needs: the firmware's toolchain (boards/corep4x/README.md), espflash, curl, python3, git.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
board="$root/boards/corep4x"
build="$board/target/riscv32imafc-esp-espidf/release"
template="$root/tools/release/dataset-card.md"
repo="jromanghf/femtochess-releases"
# The releases' folder the boards read (femtochess_update::BASE).
base="https://huggingface.co/datasets/$repo/resolve/main"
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
    "$root/target/debug/femtochess-pack" "$@"
}

build_pack() {
    (cd "$root" && nice -n 19 cargo build -q -j "$jobs" -p femtochess-sim --bin femtochess-pack)
}

sha256() { sha256sum "$1" | cut -d' ' -f1; }
size() { stat -c %s "$1"; }

# After the upload: the dataset's files as the boards will get them, against the folder.
if [ -n "$check" ]; then
    [ -f "$check/latest.json" ] || fail "$check: no latest.json"
    build_pack
    got="$(mktemp -d)"
    trap 'rm -rf "$got"' EXIT
    image="$(cd "$check" && ls femtochess-corep4x-*.bin)"
    for file in latest.json latest.json.sig "$image" README.md; do
        curl -fsSL -A FemtoChess -o "$got/$file" "$base/$file" || fail "$base/$file: not published"
        if [ "$(sha256 "$got/$file")" = "$(sha256 "$check/$file")" ]; then
            say "$file: published, $(size "$got/$file") bytes, the same as $check's"
        else
            fail "$file: the published file is not $check's"
        fi
    done
    pack verify "$got/latest.json"
    say "the boards will find this release (the signature checked by the release key)"
    exit 0
fi

# The version, the commit, the tree.
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$board/Cargo.toml" | head -n 1)"
workspace="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -n 1)"
[ -n "$version" ] && [ "$version" = "$workspace" ] ||
    fail "boards/corep4x/Cargo.toml says $version, Cargo.toml $workspace: bump both"
grep -q "^### $version\b" "$template" ||
    fail "tools/release/dataset-card.md has no notes for $version (a '### $version' heading)"
[ -z "$(git -C "$root" status --porcelain --untracked-files=no)" ] ||
    fail "the tree has changes: a release is built from a commit"
commit="$(git -C "$root" rev-parse HEAD)"
describe="$(git -C "$root" describe --always --tags --dirty)"
[ -f "$key" ] || fail "$key: no release key"
image_name="femtochess-corep4x-$version.bin"
firmware_url="$base/$image_name"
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
    000) say "warning: Hugging Face not reached: whether $version is published is not checked" ;;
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
        nice -n 19 cargo build --release -j "$jobs")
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
pack sign --key "$key" "$out/latest.json"
pack verify "$out/latest.json"

# 6. The dataset's card.
python3 -I - "$template" "$out" "$version" "$commit" "$image_name" "$firmware_url" \
    "$root/crates/sdpack/keys/release.pub" <<'PY'
import datetime, hashlib, pathlib, sys

template, out, version, commit, image, url, public = sys.argv[1:]
out = pathlib.Path(out)
key = next(l.strip() for l in pathlib.Path(public).read_text().splitlines()
           if l.strip() and not l.startswith("#"))
what = {
    "latest.json": "the manifest of the latest release",
    "latest.json.sig": "its Ed25519 signature, 64 raw bytes",
    image: f"FemtoChess {version}'s application image for the CoreP4X",
}
rows = ["| File | What | Size | SHA-256 |", "|---|---|---|---|"]
for name in ("latest.json", "latest.json.sig", image):
    data = (out / name).read_bytes()
    rows.append(f"| `{name}` | {what[name]} | {len(data):,} bytes | `{hashlib.sha256(data).hexdigest()}` |")
text = pathlib.Path(template).read_text()
for name, value in {
    "version": version,
    "date": datetime.date.today().isoformat(),
    "commit": commit,
    "short": commit[:7],
    "image": image,
    "firmware_url": url,
    "public_key": key,
    "files": "\n".join(rows),
}.items():
    text = text.replace("{{" + name + "}}", value)
if "{{" in text:
    sys.exit("the card's template has a placeholder left: " + text[text.index("{{"):][:40])
(out / "README.md").write_text(text)
PY

say "the release, in $out:"
for file in latest.json latest.json.sig "$image_name" README.md; do
    printf '  %-34s %10s bytes  %s\n' "$file" "$(size "$out/$file")" "$(sha256 "$out/$file")"
done

# 7. The commands that publish it: printed, never run here.
cat <<EOF

Nothing is published. With the developer's yes, the lead publishes it so:

  # Once, for the first release: the dataset, public (the boards read it without a token).
  hf repos create $repo --repo-type dataset --no-private
  # The release in one commit: the image, the manifest, its signature, the card.
  hf upload $repo $out . --repo-type dataset --commit-message "FemtoChess $version"
  # Then: what the boards will read, against this folder.
  tools/release.sh --check-published $out
EOF
