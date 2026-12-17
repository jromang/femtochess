#!/usr/bin/env python3
"""Makes the SD card image the firmware reads under esp-emu: a FAT32 volume (sparse, 128 MiB) with
a small useful part of the SD pack.

  tools/esp-emu/make-card.py OUT.img [--cache DIR] [--gaia FILE]

What goes on it:
- engines/maia3/maia3-5m-int8.safetensors (Maia in int8, #155) and engines/maia3/maia3-5m.safetensors
  (in f32): from Hugging Face, `jromanghf/femtochess-maia3`, pinned and checked;
- engines/gaia/gaianet-p4b-n800.bin, Gaia's network, when there is one (`--gaia`, else the
  simulator's card): it is not published;
- voices/en-al.opus and .json (the English voice the preferences' "en-m" stands for),
  books/engine/h-varied.bin (the default book) and books.ini, books/openings.tsv: the installer's
  pinned files (`tools/installer/sd-pack.json`), checked by their SHA-256;
- config/settings.toml: the defaults, but Maia answering at once (`human_time = false`), so that a
  scripted game does not wait for its human-like delays.

A file already on the simulator's card (~/.local/share/femtochess/sd) or in the cache with the
expected SHA-256 is taken from there; the others are downloaded into the cache (by default
~/.cache/femtochess/esp-emu). Needs mkfs.vfat and mtools (mmd, mcopy).
"""

import argparse
import hashlib
import json
import os
import pathlib
import subprocess
import sys
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[2]
SIM_CARD = pathlib.Path.home() / ".local/share/femtochess/sd"
SIZE_MIB = 128

# Maia in int8: Hugging Face jromanghf/femtochess-maia3, commit 28690621 ("Add Maia-3 5M in int8").
MAIA_INT8 = {
    "path": "engines/maia3/maia3-5m-int8.safetensors",
    "url": "https://huggingface.co/jromanghf/femtochess-maia3/resolve/"
    "2869062166fbd4ecc3ea455fa52f8011ef6016d5/maia3-5m-int8.safetensors",
    "sha256": "1d14759e37694b76578b5a6bad534b44732abc96b5319a8402a6f587f04fd11f",
}
# From the installer's pack, by path.
FROM_PACK = [
    "engines/maia3/maia3-5m.safetensors",
    "voices/en-al.opus",
    "voices/en-al.json",
    "books/engine/h-varied.bin",
    "books/engine/books.ini",
]
GAIA = "engines/gaia/gaianet-p4b-n800.bin"
OPENINGS = "books/openings.tsv"

SETTINGS = """\
# FemtoChess settings for esp-emu's runs (tools/esp-emu/make-card.py): the defaults, but Maia
# answering at once.
[game]
human_time = false
"""


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def fetch(entry, cache):
    """The file of `entry` (path, url, sha256): the simulator's card's or the cache's when its
    SHA-256 is right, else downloaded into the cache and checked."""
    for candidate in (SIM_CARD / entry["path"], cache / entry["path"]):
        if candidate.is_file() and sha256(candidate) == entry["sha256"]:
            return candidate
    target = cache / entry["path"]
    target.parent.mkdir(parents=True, exist_ok=True)
    print(f"downloading {entry['url']}", file=sys.stderr)
    part = target.with_suffix(target.suffix + ".part")
    with urllib.request.urlopen(entry["url"]) as response, open(part, "wb") as out:
        while block := response.read(1 << 20):
            out.write(block)
    got = sha256(part)
    if got != entry["sha256"]:
        part.unlink()
        sys.exit(f"{entry['url']}: SHA-256 {got}, expected {entry['sha256']}")
    part.rename(target)
    return target


def openings(pack, cache):
    """books/openings.tsv: the simulator's card's, else joined from the pack's parts (each a
    header line and its rows), as the installer joins them."""
    local = SIM_CARD / OPENINGS
    if local.is_file():
        return local
    target = cache / OPENINGS
    if target.is_file():
        return target
    entry = next(f for item in pack["items"] for f in item["files"] if f["path"] == OPENINGS)
    lines = []
    for i, url in enumerate(entry["parts"]):
        print(f"downloading {url}", file=sys.stderr)
        with urllib.request.urlopen(url) as response:
            part = response.read().decode().splitlines()
        lines.extend(part if i == 0 else part[1:])
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text("\n".join(lines) + "\n")
    return target


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("out", type=pathlib.Path, help="the card image to write")
    ap.add_argument("--cache", type=pathlib.Path, default=pathlib.Path.home() / ".cache/femtochess/esp-emu")
    ap.add_argument("--gaia", type=pathlib.Path, default=SIM_CARD / GAIA, help="Gaia's network")
    args = ap.parse_args()

    pack = json.loads((ROOT / "tools/installer/sd-pack.json").read_text())
    by_path = {f["path"]: f for item in pack["items"] for f in item["files"] if "sha256" in f}
    files = {MAIA_INT8["path"]: fetch(MAIA_INT8, args.cache)}
    for path in FROM_PACK:
        files[path] = fetch(by_path[path], args.cache)
    files[OPENINGS] = openings(pack, args.cache)
    if args.gaia.is_file():
        files[GAIA] = args.gaia
    else:
        print(f"no Gaia network at {args.gaia}: the card has none", file=sys.stderr)
    settings = args.cache / "settings.toml"
    settings.parent.mkdir(parents=True, exist_ok=True)
    settings.write_text(SETTINGS)
    files["config/settings.toml"] = settings

    args.out.unlink(missing_ok=True)
    with open(args.out, "wb") as f:
        f.truncate(SIZE_MIB << 20)
    subprocess.run(["mkfs.vfat", "-F", "32", "-n", "FEMTOCHESS", str(args.out)], check=True,
                   stdout=subprocess.DEVNULL)
    image = ["-i", str(args.out)]
    env = dict(os.environ, MTOOLS_SKIP_CHECK="1")
    folders = sorted({str(pathlib.PurePosixPath(p).parent) for p in files} - {"."})
    for folder in folders:
        parts = pathlib.PurePosixPath(folder).parts
        for depth in range(1, len(parts) + 1):
            sub = "/".join(parts[:depth])
            subprocess.run(["mmd", *image, f"::/{sub}"], env=env, stderr=subprocess.DEVNULL)
    for path, source in sorted(files.items()):
        subprocess.run(["mcopy", *image, "-o", str(source), f"::/{path}"], env=env, check=True)
        print(f"{path} ({os.path.getsize(source)} bytes) from {source}")
    print(f"{args.out}: {SIZE_MIB} MiB")


if __name__ == "__main__":
    main()
